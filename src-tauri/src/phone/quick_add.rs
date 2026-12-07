//! On a phone there are no quick-add keys; tasks are added in the app.

use tauri::{App, AppHandle, Window, WindowEvent};

pub const LABEL: &str = "quick-add";

#[derive(serde::Serialize)]
pub struct Shortcut {
    keys: String,
    problem: Option<String>,
}

pub fn hide(_app: &AppHandle) {}

pub fn create(_app: &App) -> tauri::Result<()> {
    Ok(())
}

pub fn on_window_event(_window: &Window, _event: &WindowEvent) {}

pub fn status(_app: &AppHandle) -> Shortcut {
    Shortcut { keys: String::new(), problem: Some(super::PC_ONLY.into()) }
}
