//! A small "Quick add" window that a key combination opens from any program. It has three
//! tabs: Templates (pick one to paste where you were typing), Task and Hours. "Shortcut opens"
//! in Settings picks the tab the keys open, kept on each PC. The Templates tab opens near the
//! text cursor; Task and Hours in the middle of the screen. Redflow for PC runs on Windows.

use crate::settings;
use std::sync::Mutex;
use tauri::{
    App, AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub const LABEL: &str = "quick-add";
/// Shown to the user. CommandOrControl is Ctrl on Windows and Cmd on a Mac.
const SHORTCUT: &str = "CommandOrControl+Shift+Space";
/// Tells the window to clear itself, show a tab and take the keyboard.
const OPENED: &str = "quick-add-open";
/// The saved choice of tab the keys open.
const OPENS: &str = "quick_add_opens";
const TABS: [&str; 3] = ["templates", "task", "hours"];
/// Window sizes: Task and Hours, and the Templates list.
const SMALL: (f64, f64) = (560.0, 132.0);
const PICKER: (f64, f64) = (480.0, 380.0);

/// Why the key combination could not be used, if it couldn't.
pub struct Status(pub Mutex<Option<String>>);

/// The tab the keys open: Templates unless another was chosen.
fn opens(app: &AppHandle) -> String {
    crate::local(app, |conn| settings::get(conn, OPENS).map_err(|e| e.to_string()))
        .ok()
        .flatten()
        .filter(|tab| TABS.contains(&tab.as_str()))
        .unwrap_or_else(|| "templates".into())
}

/// Opens the window on a tab, or on the chosen one.
pub fn show(app: &AppHandle, tab: Option<&str>) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    // Already open: keep the window the picker was opened from.
    if !window.is_visible().unwrap_or(false) {
        crate::typing::remember_target();
    }
    let tab = tab.map(String::from).unwrap_or_else(|| opens(app));
    place(&window, tab == "templates");
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit_to(LABEL, OPENED, tab);
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

/// Sizes the window for its tab, and puts it near the text cursor or in the middle.
fn place(window: &WebviewWindow, near: bool) {
    let (width, height) = if near { PICKER } else { SMALL };
    if !(near && put_near_cursor(window, width, height)) {
        let _ = window.set_size(LogicalSize::new(width, height));
        let _ = window.center();
    }
}

/// Puts a window just below the text cursor (above it if there's no room), on the same
/// screen. False if where the cursor is isn't known.
pub fn put_near_cursor(window: &WebviewWindow, width: f64, height: f64) -> bool {
    let Some(caret) = crate::typing::caret() else { return false };
    let monitors = window.available_monitors().unwrap_or_default();
    let inside = |m: &&tauri::Monitor| {
        let (p, s) = (m.position(), m.size());
        caret.x >= p.x && caret.x < p.x + s.width as i32 && caret.top >= p.y && caret.top < p.y + s.height as i32
    };
    let Some(monitor) = monitors.iter().find(inside).cloned().or_else(|| window.primary_monitor().ok().flatten()) else {
        return false;
    };
    let scale = monitor.scale_factor();
    let (w, h) = ((width * scale) as i32, (height * scale) as i32);
    let (p, s) = (monitor.position(), monitor.size());
    let (right, bottom) = (p.x + s.width as i32, p.y + s.height as i32);
    let gap = (6.0 * scale) as i32;
    let x = caret.x.clamp(p.x, (right - w).max(p.x));
    let y = if caret.bottom + gap + h <= bottom { caret.bottom + gap } else { (caret.top - gap - h).max(p.y) };
    let _ = window.set_size(PhysicalSize::new(w as u32, h as u32));
    let _ = window.set_position(PhysicalPosition::new(x, y));
    true
}

/// Makes the hidden window and claims the key combination. Another program may already own it:
/// then the app still starts, and Settings says so.
pub fn create(app: &App) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Quick add")
        .inner_size(SMALL.0, SMALL.1)
        .resizable(false)
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .center()
        .build()?;

    let problem = app
        .handle()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        show(app, None);
                    }
                })
                .build(),
        )
        .map_err(|e| e.to_string())
        .and_then(|_| app.global_shortcut().register(SHORTCUT).map_err(|e| e.to_string()))
        .err();
    if let Some(problem) = &problem {
        eprintln!("Could not use the quick add keys: {problem}");
    }
    app.manage(Status(Mutex::new(problem)));
    Ok(())
}

/// Clicking anywhere else puts the window away.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::Focused(false) => {
            let _ = window.hide();
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = window.hide();
        }
        _ => {}
    }
}

#[derive(serde::Serialize)]
pub struct Shortcut {
    keys: String,
    problem: Option<String>,
}

pub fn status(app: &AppHandle) -> Shortcut {
    let keys = if cfg!(target_os = "macos") { "Cmd+Shift+Space" } else { "Ctrl+Shift+Space" };
    let problem = app.state::<Status>().0.lock().ok().and_then(|p| p.clone());
    Shortcut { keys: keys.into(), problem }
}

// --- Commands ------------------------------------------------------------------------------

/// Moves the window for the tab picked in it: near the cursor for Templates.
#[tauri::command]
pub fn quick_add_place(app: AppHandle, near: bool) {
    if let Some(window) = app.get_webview_window(LABEL) {
        place(&window, near);
    }
}

#[tauri::command]
pub fn quick_add_opens(app: AppHandle) -> String {
    opens(&app)
}

#[tauri::command]
pub fn set_quick_add_opens(app: AppHandle, tab: String) -> Result<(), String> {
    if !TABS.contains(&tab.as_str()) {
        return Err("Pick Templates, Task or Hours.".into());
    }
    crate::local(&app, |conn| settings::set(conn, OPENS, Some(&tab)).map_err(|e| e.to_string()))
}

/// The templates for the picker, from this PC's copy, so the list shows at once.
#[tauri::command]
pub fn picker_templates() -> Vec<crate::templates::ready::Pick> {
    crate::templates::ready::picks()
}

/// Closes the picker and pastes the template where the person was typing.
#[tauri::command]
pub fn use_template(app: AppHandle, id: i64) -> Result<(), String> {
    let entry = crate::templates::ready::entry(id).ok_or("That template is no longer there.")?;
    // The paste waits a moment for this window to close, so it can still say what went wrong.
    crate::typing::put_in_picked(entry)?;
    hide(&app);
    Ok(())
}

/// The question the question window shows (#{input:…}), with its number.
#[tauri::command]
pub fn template_question() -> Option<(u64, String)> {
    crate::question::current()
}

/// The answer to question number `id`; None when cancelled.
#[tauri::command]
pub fn answer_template_question(app: AppHandle, id: u64, answer: Option<String>) {
    crate::question::answer(&app, id, answer);
}
