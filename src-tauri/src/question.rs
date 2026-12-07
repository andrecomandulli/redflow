//! The small window that asks for a word when a template has #{input:Question?}. The
//! template waits (on the typing thread) until it's answered or cancelled; it opens near
//! the text cursor and goes away when answered, cancelled or clicked away from.
//!
//! Each question has a number. The window asks for the current one whenever it's shown or
//! focused (a hidden window can miss the "asked" event), and an answer only counts for the
//! question it was given to, so a late cancel can't cancel the next question.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "template-question";
const ASKED: &str = "template-question-open";
const SIZE: (f64, f64) = (420.0, 150.0);
/// How long a question waits before the template is given up.
const LONGEST: Duration = Duration::from_secs(10 * 60);

/// The number of the last question asked.
static ASKED_SO_FAR: AtomicU64 = AtomicU64::new(0);
/// The question shown, its number, and where its answer goes.
static WAITING: Mutex<Option<(u64, String, Sender<Option<String>>)>> = Mutex::new(None);

pub fn current() -> Option<(u64, String)> {
    WAITING.lock().ok()?.as_ref().map(|(id, question, _)| (*id, question.clone()))
}

/// Shows the question and waits for the answer. None if cancelled.
pub fn ask(app: &AppHandle, question: &str) -> Option<String> {
    let id = ASKED_SO_FAR.fetch_add(1, Ordering::SeqCst) + 1;
    let (send, receive) = channel();
    *WAITING.lock().ok()? = Some((id, question.to_string(), send));
    let window = match app.get_webview_window(LABEL) {
        Some(window) => window,
        None => WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
            .title("Template question")
            .inner_size(SIZE.0, SIZE.1)
            .resizable(false)
            .decorations(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .build()
            .ok()?,
    };
    if !crate::quick_add::put_near_cursor(&window, SIZE.0, SIZE.1) {
        let _ = window.center();
    }
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.emit_to(LABEL, ASKED, (id, question));
    let answer = receive.recv_timeout(LONGEST).ok().flatten();
    if let Ok(mut waiting) = WAITING.lock() {
        // Only clear it if it's still this question (it is, unless it timed out oddly).
        if waiting.as_ref().is_some_and(|(waiting_id, _, _)| *waiting_id == id) {
            *waiting = None;
        }
    }
    let _ = window.hide();
    answer
}

/// The answer to question `id`. Ignored if that question is no longer waiting.
pub fn answer(app: &AppHandle, id: u64, answer: Option<String>) {
    let mut waiting = match WAITING.lock() {
        Ok(waiting) => waiting,
        Err(_) => return,
    };
    if !waiting.as_ref().is_some_and(|(waiting_id, _, _)| *waiting_id == id) {
        return;
    }
    if let Some((_, _, send)) = waiting.take() {
        let _ = send.send(answer);
    }
    drop(waiting);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}
