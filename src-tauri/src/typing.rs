//! Typing templates in other apps (Windows only). A keyboard watcher keeps the last few
//! characters typed; when they end with a keyword (expander::find), a second thread erases
//! the keyword, pastes the template (with its formatting, through the clipboard), presses
//! any keys it asks for, and puts back what was on the clipboard.
//!
//! Keys Redflow sends itself are marked (MARK) so the watcher ignores them. Nothing happens
//! in Redflow's own windows, so a keyword typed on the Templates page stays a keyword.

use crate::expander::{self, Entry, Machine, Step, Time};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock, RwLock};
use tauri::AppHandle;
use std::time::{Duration, Instant};
use std::{ptr, thread};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, ToUnicodeEx, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DispatchMessageW, GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo,
    GetMessageW, GetWindowThreadProcessId,
    HWND_MESSAGE, KBDLLHOOKSTRUCT, MSG, SetForegroundWindow, SetWindowsHookExW, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
    WM_XBUTTONDOWN,
};
use windows::core::{PCWSTR, w};

/// Marks the keys Redflow presses, so the watcher skips them ("RDFL").
const MARK: usize = 0x5244_464C;
/// How many characters typed are kept; longer than any keyword.
const KEEP: usize = 64;
/// Time for the app to take a paste before the clipboard is put back.
const PASTE_SETTLE: Duration = Duration::from_millis(450);

/// The templates the watcher knows, set by templates.rs whenever they load.
static ENTRIES: RwLock<Vec<Entry>> = RwLock::new(Vec::new());
/// True while a template goes in; typing then is not watched.
static BUSY: AtomicBool = AtomicBool::new(false);
static JOBS: OnceLock<Sender<Job>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
/// The window the picker was opened from, and where its text cursor was.
static TARGET: Mutex<(isize, Option<Caret>)> = Mutex::new((0, None));

/// Where a text cursor is on the screen: its left edge, top and bottom, in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Caret {
    pub x: i32,
    pub top: i32,
    pub bottom: i32,
}

pub fn set_entries(entries: Vec<Entry>) {
    if let Ok(mut known) = ENTRIES.write() {
        *known = entries;
    }
}

/// When templates and emoji work, set from the Templates page's settings.
#[derive(Debug, Clone)]
pub struct Rules {
    /// Templates (and emoji) work at all.
    pub on: bool,
    pub emoji: bool,
    /// What goes before and after an emoji's name, like `:` and `:`.
    pub left: String,
    pub right: String,
    /// Apps (file names, `*` and `?` allowed) where nothing is swapped in.
    pub off_in: Vec<String>,
    /// Apps where emoji aren't swapped in.
    pub emoji_off_in: Vec<String>,
    /// The key that puts a typed keyword's template in (key code, Ctrl, Shift), or None
    /// to put it in as soon as the keyword is typed.
    pub trigger: Option<(u16, bool, bool)>,
}

static RULES: RwLock<Rules> = RwLock::new(Rules {
    on: true,
    emoji: false,
    left: String::new(),
    right: String::new(),
    off_in: Vec::new(),
    emoji_off_in: Vec::new(),
    trigger: None,
});

pub fn set_rules(rules: Rules) {
    if let Ok(mut kept) = RULES.write() {
        *kept = rules;
    }
}

/// The file name of the app that owns a window, like `notepad.exe`.
fn app_name(window: isize) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    unsafe {
        let mut process = 0u32;
        GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut process));
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let done = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, windows::core::PWSTR(buffer.as_mut_ptr()), &mut size);
        let _ = CloseHandle(handle);
        done.ok()?;
        let path = String::from_utf16_lossy(&buffer[..size as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_string)
    }
}

fn listed(list: &[String], app: &str) -> bool {
    list.iter().any(|pattern| expander::app_matches(pattern, app))
}

struct Job {
    entry: Entry,
    /// The window the keyword was typed in, or the picker opened from.
    window: isize,
    /// Whether a typed keyword is to be erased first (not when picked from the list).
    erase: bool,
}

/// Starts watching the keyboard. Runs for as long as Redflow does.
pub fn start(app: AppHandle) {
    if JOBS.get().is_some() {
        return;
    }
    let _ = APP.set(app);
    let (send, receive) = channel::<Job>();
    let _ = JOBS.set(send);
    thread::spawn(move || {
        let owner = clipboard_owner();
        for job in receive {
            put_in(owner, job);
            let_go_of_held();
            BUSY.store(false, Ordering::SeqCst);
        }
    });
    thread::spawn(|| unsafe {
        let module = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
        if SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0).is_err()
            || SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0).is_err()
        {
            eprintln!("Templates: could not watch the keyboard.");
            return;
        }
        // The watchers only run while this thread waits for messages.
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    });
}

// --- Watching ----------------------------------------------------------------------------

thread_local! {
    /// What was typed lately, and in which window.
    static TYPED: RefCell<(String, isize)> = const { RefCell::new((String::new(), 0)) };
}

fn forget_typed() {
    TYPED.with(|t| t.borrow_mut().0.clear());
}

fn pressed(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

/// The window in front, and whether it belongs to Redflow itself.
fn front_window() -> (HWND, bool) {
    unsafe {
        let window = GetForegroundWindow();
        let mut process = 0u32;
        GetWindowThreadProcessId(window, Some(&mut process));
        (window, process == std::process::id())
    }
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wparam.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
        // A click may move the cursor anywhere.
        forget_typed();
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if key.dwExtraInfo != MARK {
            if hold(key.vkCode as u16, key.scanCode) {
                // Typed again later, after the keyword is swapped.
                return LRESULT(1);
            }
            if !BUSY.load(Ordering::SeqCst) {
                if triggered(key.vkCode as u16) {
                    // The trigger key puts the template in instead of reaching the app.
                    return LRESULT(1);
                }
                key_down(key.vkCode as u16, key.scanCode);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

// --- Keys typed while a keyword is swapped -------------------------------------------------
//
// A fast typist's next letters would reach the app while the keyword is still being erased,
// and get erased instead of it. So from the moment a keyword is found until it's swapped,
// new key presses are held back and typed right after. Not in Redflow's own windows (the
// question window), not shortcuts, and never for longer than HOLD_LONGEST.

const HOLD_LONGEST: Duration = Duration::from_secs(3);
/// When holding keys back started, while it lasts.
static HOLDING: Mutex<Option<Instant>> = Mutex::new(None);
static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());

enum Held {
    Text(String),
    Key(u16),
}

fn start_holding() {
    if let Ok(mut holding) = HOLDING.lock() {
        *holding = Some(Instant::now());
    }
}

/// Holds a key press back, if keys are being held. True if it was.
fn hold(vk: u16, scan: u32) -> bool {
    let holding = HOLDING.lock().ok().and_then(|h| *h).is_some_and(|since| since.elapsed() < HOLD_LONGEST);
    if !holding {
        return false;
    }
    let (window, own) = front_window();
    let modifier = matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C | 0x14);
    let shortcut = (pressed(0x11) != pressed(0x12)) || pressed(0x5B) || pressed(0x5C);
    if own || modifier || shortcut {
        return false;
    }
    let held = match vk {
        0x08 | 0x09 | 0x0D | 0x1B | 0x21..=0x28 | 0x2E => Held::Key(vk),
        _ => {
            let text = text_of(vk, scan, window);
            if text.is_empty() {
                return false;
            }
            Held::Text(text)
        }
    };
    HELD.lock().map(|mut keys| keys.push(held)).is_ok()
}

/// Stops holding keys back and types the ones held, in order.
fn let_go_of_held() {
    if let Ok(mut holding) = HOLDING.lock() {
        *holding = None;
    }
    let held: Vec<Held> = HELD.lock().map(|mut keys| std::mem::take(&mut *keys)).unwrap_or_default();
    for key in held {
        match key {
            Held::Key(vk) => tap(vk, 1),
            Held::Text(text) => type_text(&text),
        }
    }
}

/// Types text as characters, whatever the keyboard layout.
fn type_text(text: &str) {
    use windows::Win32::UI::Input::KeyboardAndMouse::KEYEVENTF_UNICODE;
    let unit = |c: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: c,
                dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE },
                time: 0,
                dwExtraInfo: MARK,
            },
        },
    };
    let inputs: Vec<INPUT> = text.encode_utf16().flat_map(|c| [unit(c, false), unit(c, true)]).collect();
    if !inputs.is_empty() {
        send(&inputs);
    }
}

fn key_down(vk: u16, scan: u32) {
    let (window, own) = front_window();
    TYPED.with(|t| {
        let mut t = t.borrow_mut();
        if t.1 != window.0 as isize {
            *t = (String::new(), window.0 as isize);
        }
    });
    if own {
        return forget_typed();
    }
    match vk {
        // Shift, Ctrl, Alt and the Windows keys alone change nothing yet.
        0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C | 0x14 => return,
        0x08 => {
            TYPED.with(|t| t.borrow_mut().0.pop());
            return;
        }
        0x0D => return push("\n"),
        0x09 => return push("\t"),
        // Arrows, Home, End, Page Up and Down, Delete, Escape: the cursor moved or the text changed.
        0x1B | 0x21..=0x28 | 0x2E => return forget_typed(),
        _ => {}
    }
    let ctrl = pressed(0x11);
    let alt = pressed(0x12);
    if (ctrl != alt) || pressed(0x5B) || pressed(0x5C) {
        // A shortcut, not typing (Ctrl and Alt together are AltGr, which types).
        return forget_typed();
    }
    push(&text_of(vk, scan, window));
}

/// The characters a key types in a window, with the keys held now and its keyboard layout.
fn text_of(vk: u16, scan: u32, window: HWND) -> String {
    let mut state = [0u8; 256];
    for vk in [0x10, 0x11, 0x12, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5] {
        if pressed(vk) {
            state[vk as usize] = 0x80;
        }
    }
    unsafe {
        if GetKeyState(0x14) & 1 != 0 {
            state[0x14] = 1;
        }
        let thread = GetWindowThreadProcessId(window, None);
        let layout = GetKeyboardLayout(thread);
        let mut buffer = [0u16; 8];
        // Flag 4 leaves the keyboard's state alone, so accents still work in the app.
        let n = ToUnicodeEx(u32::from(vk), scan, &state, &mut buffer, 4, Some(layout));
        if n <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..n as usize]).chars().filter(|c| !c.is_control()).collect()
    }
}

fn push(text: &str) {
    if text.is_empty() {
        return;
    }
    let found = TYPED.with(|t| {
        let mut t = t.borrow_mut();
        t.0.push_str(text);
        let extra = t.0.chars().count().saturating_sub(KEEP);
        if extra > 0 {
            t.0 = t.0.chars().skip(extra).collect();
        }
        let rules = RULES.read().ok()?;
        if !rules.on {
            return None;
        }
        // With a trigger key, templates wait for it (see triggered); emoji never do.
        let template = if rules.trigger.is_some() {
            None
        } else {
            ENTRIES.read().ok().and_then(|entries| expander::find(&t.0, &entries).cloned())
        };
        let emoji = || {
            let (keyword, emoji) = crate::emoji::find(&t.0, &rules.left, &rules.right, crate::emoji::lookup)?;
            Some(Entry { keyword, body: emoji.to_string(), html: None, loose: true, enabled: true })
        };
        let (entry, is_emoji) = match template {
            Some(entry) => (entry, false),
            None if rules.emoji => (emoji()?, true),
            None => return None,
        };
        // Only now, when something would go in, look at which app this is.
        let app = app_name(t.1).unwrap_or_default();
        if listed(&rules.off_in, &app) || (is_emoji && listed(&rules.emoji_off_in, &app)) {
            return None;
        }
        Some((entry, t.1))
    });
    if let Some((entry, window)) = found {
        swap_typed(entry, window);
    }
}

/// Starts erasing a typed keyword and putting its template in.
fn swap_typed(entry: Entry, window: isize) {
    forget_typed();
    BUSY.store(true, Ordering::SeqCst);
    start_holding();
    if JOBS.get().is_none_or(|jobs| jobs.send(Job { entry, window, erase: true }).is_err()) {
        let_go_of_held();
        BUSY.store(false, Ordering::SeqCst);
    }
}

/// When the trigger key (like Ctrl+Space) is pressed right after a keyword, puts that
/// keyword's template in and returns true, so the key itself goes no further. Otherwise
/// the key works as usual.
fn triggered(vk: u16) -> bool {
    let Some((key, ctrl, shift)) = RULES.read().ok().filter(|r| r.on).and_then(|r| r.trigger) else { return false };
    if vk != key || pressed(0x11) != ctrl || pressed(0x10) != shift || pressed(0x12) || pressed(0x5B) || pressed(0x5C) {
        return false;
    }
    let (window, own) = front_window();
    if own {
        return false;
    }
    let found = TYPED.with(|t| {
        let t = t.borrow();
        if t.1 != window.0 as isize {
            return None;
        }
        let entry = ENTRIES.read().ok().and_then(|entries| expander::find(&t.0, &entries).cloned())?;
        let off_in = RULES.read().ok()?.off_in.clone();
        if listed(&off_in, &app_name(t.1).unwrap_or_default()) {
            return None;
        }
        Some((entry, t.1))
    });
    match found {
        Some((entry, window)) => {
            swap_typed(entry, window);
            // A plain Space or Tab still goes in, right after the template.
            if !ctrl && !shift {
                let after = if vk == 0x20 { Held::Text(" ".into()) } else { Held::Key(vk) };
                let _ = HELD.lock().map(|mut keys| keys.push(after));
            }
            true
        }
        None => false,
    }
}

// --- The picker ----------------------------------------------------------------------------

/// Remembers the window in front, and where its text cursor is (or else the mouse pointer),
/// as the quick add window opens.
pub fn remember_target() {
    let (window, _) = front_window();
    let caret = unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let found = GetGUIThreadInfo(thread, &mut info).is_ok()
            && !info.hwndCaret.is_invalid()
            && (info.rcCaret.bottom > info.rcCaret.top || info.rcCaret.left > 0);
        if found {
            let mut top = POINT { x: info.rcCaret.left, y: info.rcCaret.top };
            let mut bottom = POINT { x: info.rcCaret.left, y: info.rcCaret.bottom };
            let _ = ClientToScreen(info.hwndCaret, &mut top);
            let _ = ClientToScreen(info.hwndCaret, &mut bottom);
            Some(Caret { x: top.x, top: top.y, bottom: bottom.y.max(top.y) })
        } else {
            let mut pointer = POINT::default();
            GetCursorPos(&mut pointer).ok().map(|_| Caret { x: pointer.x, top: pointer.y, bottom: pointer.y + 18 })
        }
    };
    if let Ok(mut target) = TARGET.lock() {
        *target = (window.0 as isize, caret);
    }
}

/// Where the text cursor was when the picker opened.
pub fn caret() -> Option<Caret> {
    TARGET.lock().ok().and_then(|t| t.1)
}

/// Puts a template picked from the list into the window the picker was opened from.
pub fn put_in_picked(entry: Entry) -> Result<(), String> {
    let window = TARGET.lock().map(|t| t.0).unwrap_or(0);
    if window == 0 {
        return Err("Open the picker from the app you're typing in.".into());
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Another template is still going in.".into());
    }
    let sent = JOBS.get().is_some_and(|jobs| jobs.send(Job { entry, window, erase: false }).is_ok());
    if !sent {
        BUSY.store(false, Ordering::SeqCst);
        return Err("Templates aren't ready yet.".into());
    }
    Ok(())
}

// --- Putting a template in ---------------------------------------------------------------

fn put_in(owner: HWND, job: Job) {
    // Lets the keyword's last key reach the app first, or the picker close.
    thread::sleep(Duration::from_millis(if job.erase { 40 } else { 150 }));
    let mut entries = ENTRIES.read().map(|e| e.clone()).unwrap_or_default();
    let mut entry = job.entry.clone();
    // Emoji names written in templates go in as real emoji, where emoji are on.
    let rules = RULES.read().map(|r| r.clone()).ok();
    if let Some(rules) = rules.filter(|r| r.emoji && !listed(&r.emoji_off_in, &app_name(job.window).unwrap_or_default())) {
        let swap = |e: &mut Entry| {
            e.body = crate::emoji::replace_all(&e.body, &rules.left, &rules.right, crate::emoji::lookup);
            e.html = e.html.as_deref().map(|h| crate::emoji::replace_all(h, &rules.left, &rules.right, crate::emoji::lookup));
        };
        swap(&mut entry);
        entries.iter_mut().for_each(swap);
    }
    let machine = Computer { owner };
    let Some(steps) = expander::steps(&entry, &entries, &machine) else { return };
    unsafe {
        let window = HWND(job.window as *mut _);
        if GetForegroundWindow() != window {
            let _ = SetForegroundWindow(window);
            thread::sleep(Duration::from_millis(80));
        }
    }
    let_go_of_modifiers();
    if job.erase {
        tap(0x08, job.entry.keyword.encode_utf16().count() as u32);
    }
    let pastes = steps.iter().any(|s| matches!(s, Step::Paste { .. }));
    let saved = if pastes { save_clipboard(owner) } else { None };
    for step in steps {
        match step {
            Step::Paste { text, html } => {
                if set_clipboard(owner, &text.replace('\n', "\r\n"), html.as_deref()) {
                    press(&[0x11, 0x56], 1);
                    thread::sleep(Duration::from_millis(120));
                }
            }
            Step::Keys { keys, times } => press(&keys, times),
            Step::Wait(ms) => thread::sleep(Duration::from_millis(ms)),
            Step::Back(n) => tap(0x25, n as u32),
        }
    }
    // What was typed meanwhile goes in after the template (before the clipboard is put back).
    let_go_of_held();
    if let Some(saved) = saved {
        thread::sleep(PASTE_SETTLE);
        restore_clipboard(owner, &saved);
    }
}

fn key_input(vk: u16, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if matches!(vk, 0x21..=0x2E | 0x5B | 0x5C | 0x5D | 0xA3 | 0xA5) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MARK,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, size_of::<INPUT>() as i32);
    }
}

/// Presses keys together (in order, let go in reverse), `times` times.
fn press(keys: &[u16], times: u32) {
    for _ in 0..times {
        let mut inputs: Vec<INPUT> = keys.iter().map(|&k| key_input(k, false)).collect();
        inputs.extend(keys.iter().rev().map(|&k| key_input(k, true)));
        send(&inputs);
        thread::sleep(Duration::from_millis(15));
    }
}

fn tap(vk: u16, times: u32) {
    if times > 0 {
        press(&[vk], times);
    }
}

/// Lets go of Shift, Ctrl, Alt or Windows still held from typing the keyword, so the paste
/// isn't Ctrl+Shift+V.
fn let_go_of_modifiers() {
    let held: Vec<INPUT> =
        [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C].into_iter().filter(|&vk| pressed(vk)).map(|vk| key_input(vk, true)).collect();
    if !held.is_empty() {
        send(&held);
    }
}

// --- The clipboard -----------------------------------------------------------------------

/// A hidden window that owns what Redflow puts on the clipboard.
fn clipboard_owner() -> HWND {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("Redflow templates"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .unwrap_or_default()
    }
}

/// Opens the clipboard, trying for a moment if another app has it open.
fn open_clipboard(owner: HWND) -> bool {
    let until = Instant::now() + Duration::from_millis(500);
    loop {
        if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
            return true;
        }
        if Instant::now() > until {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn format_id(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

/// Puts bytes on the open clipboard.
fn put(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return false };
        let target = GlobalLock(memory) as *mut u8;
        if target.is_null() {
            return false;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
        let _ = GlobalUnlock(memory);
        SetClipboardData(format, Some(HANDLE(memory.0))).is_ok()
    }
}

/// Bytes from the open clipboard.
fn take(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format).ok()?;
        let memory = HGLOBAL(handle.0);
        let size = GlobalSize(memory);
        let source = GlobalLock(memory) as *const u8;
        if source.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(source, size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

const UNICODE_TEXT: u32 = 13;

/// Keeps what Redflow puts on the clipboard out of Windows' clipboard history.
fn keep_out_of_history() {
    put(format_id(w!("ExcludeClipboardContentFromMonitorProcessing")), &[0]);
}

fn set_clipboard(owner: HWND, text: &str, html: Option<&str>) -> bool {
    if !open_clipboard(owner) {
        return false;
    }
    let done = unsafe { EmptyClipboard() }.is_ok() && {
        let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let mut done = put(UNICODE_TEXT, &wide);
        if let Some(html) = html {
            let mut bytes = cf_html(html).into_bytes();
            bytes.push(0);
            done &= put(format_id(w!("HTML Format")), &bytes);
        }
        keep_out_of_history();
        done
    };
    let _ = unsafe { CloseClipboard() };
    done
}

/// Formats kept by handles that aren't plain memory, which can't be copied this way.
fn copyable(format: u32) -> bool {
    !matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8E | 0x0300..=0x03FF)
}

/// Everything on the clipboard, to put back after pasting. None if it couldn't be read.
fn save_clipboard(owner: HWND) -> Option<Vec<(u32, Vec<u8>)>> {
    if !open_clipboard(owner) {
        return None;
    }
    let mut saved = Vec::new();
    let mut format = 0;
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        if copyable(format) {
            if let Some(bytes) = take(format) {
                saved.push((format, bytes));
            }
        }
    }
    let _ = unsafe { CloseClipboard() };
    Some(saved)
}

fn restore_clipboard(owner: HWND, saved: &[(u32, Vec<u8>)]) {
    if !open_clipboard(owner) {
        return;
    }
    unsafe {
        let _ = EmptyClipboard();
    }
    for (format, bytes) in saved {
        put(*format, bytes);
    }
    keep_out_of_history();
    let _ = unsafe { CloseClipboard() };
}

fn clipboard_text(owner: HWND) -> String {
    if !open_clipboard(owner) {
        return String::new();
    }
    let text = take(UNICODE_TEXT)
        .map(|bytes| {
            let wide: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
            String::from_utf16_lossy(&wide[..end]).replace("\r\n", "\n")
        })
        .unwrap_or_default();
    let _ = unsafe { CloseClipboard() };
    text
}

/// Wraps formatted text in the clipboard's "HTML Format": a header giving where the HTML
/// and the pasted part start and end, counted in bytes.
pub fn cf_html(fragment: &str) -> String {
    const BEFORE: &str = "<html><head><meta charset=\"utf-8\"></head><body><!--StartFragment-->";
    const AFTER: &str = "<!--EndFragment--></body></html>";
    let header = |a: usize, b: usize, c: usize, d: usize| {
        format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n")
    };
    let start = header(0, 0, 0, 0).len();
    let fragment_start = start + BEFORE.len();
    let fragment_end = fragment_start + fragment.len();
    let end = fragment_end + AFTER.len();
    format!("{}{BEFORE}{fragment}{AFTER}", header(start, end, fragment_start, fragment_end))
}

// --- What the computer gives the variables -------------------------------------------------

struct Computer {
    owner: HWND,
}

fn system_time(t: &Time) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: t.year as u16,
        wMonth: t.month as u16,
        wDayOfWeek: 0,
        wDay: t.day as u16,
        wHour: t.hour as u16,
        wMinute: t.minute as u16,
        wSecond: t.second as u16,
        wMilliseconds: t.millis as u16,
    }
}

fn wide_text(buffer: &[u16], written: i32) -> String {
    let end = (written.max(1) as usize - 1).min(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

impl Machine for Computer {
    fn now(&self) -> Time {
        let t = unsafe { GetLocalTime() };
        Time {
            year: i32::from(t.wYear),
            month: u32::from(t.wMonth),
            day: u32::from(t.wDay),
            hour: u32::from(t.wHour),
            minute: u32::from(t.wMinute),
            second: u32::from(t.wSecond),
            millis: u32::from(t.wMilliseconds),
        }
    }

    fn system_date(&self, time: &Time) -> String {
        let mut buffer = [0u16; 128];
        let st = system_time(time);
        let n = unsafe { GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&st), PCWSTR::null(), Some(&mut buffer), PCWSTR::null()) };
        wide_text(&buffer, n)
    }

    fn system_time(&self, time: &Time) -> String {
        let mut buffer = [0u16; 128];
        let st = system_time(time);
        let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut buffer)) };
        wide_text(&buffer, n)
    }

    fn clipboard(&self) -> String {
        clipboard_text(self.owner)
    }

    fn env(&self, name: &str) -> String {
        std::env::var(name).unwrap_or_default()
    }

    /// Runs a PowerShell file the person chose and uses what it prints (up to 20 seconds).
    fn powershell(&self, path: &str) -> String {
        use std::io::Read;
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        const NO_WINDOW: u32 = 0x0800_0000;
        let Ok(mut child) = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", path])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
        else {
            return String::new();
        };
        let until = Instant::now() + Duration::from_secs(20);
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() > until {
                let _ = child.kill();
                return String::new();
            }
            thread::sleep(Duration::from_millis(50));
        }
        let mut out = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            let _ = stdout.read_to_string(&mut out);
        }
        out.trim_end_matches(['\r', '\n']).replace("\r\n", "\n")
    }

    fn ask(&self, question: &str) -> Option<String> {
        crate::question::ask(APP.get()?, question)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_format_header_points_at_the_right_bytes() {
        let wrapped = cf_html("<b>Café</b>");
        let number = |name: &str| -> usize {
            let at = wrapped.find(name).unwrap() + name.len();
            wrapped[at..at + 10].parse().unwrap()
        };
        let bytes = wrapped.as_bytes();
        assert_eq!(&bytes[number("StartFragment:")..number("EndFragment:")], "<b>Café</b>".as_bytes());
        assert!(wrapped[number("StartHTML:")..].starts_with("<html>"));
        assert_eq!(number("EndHTML:"), bytes.len());
    }
}
