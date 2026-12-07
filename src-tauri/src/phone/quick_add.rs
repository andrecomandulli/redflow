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

// Templates and the quick add tabs are only in Redflow for PC.

#[tauri::command]
pub fn quick_add_place(_app: AppHandle, _near: bool) {}

#[tauri::command]
pub fn quick_add_opens(_app: AppHandle) -> String {
    "task".into()
}

#[tauri::command]
pub fn set_quick_add_opens(_app: AppHandle, _tab: String) -> Result<(), String> {
    Err(super::PC_ONLY.into())
}

#[tauri::command]
pub fn picker_templates() -> Vec<()> {
    Vec::new()
}

#[tauri::command]
pub fn use_template(_app: AppHandle, _id: i64) -> Result<(), String> {
    Err(super::PC_ONLY.into())
}

#[tauri::command]
pub fn template_question() -> Option<(u64, String)> {
    None
}

#[tauri::command]
pub fn answer_template_question(_app: AppHandle, _id: u64, _answer: Option<String>) {}
