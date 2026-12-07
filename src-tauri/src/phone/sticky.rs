//! On a phone, notes open in the app; sticky note windows are a PC feature.

use tauri::{AppHandle, Window, WindowEvent};

pub fn open(_app: &AppHandle, _id: i64) -> Result<(), String> {
    Err(super::PC_ONLY.into())
}

pub fn close(_app: &AppHandle, _id: i64) -> Result<(), String> {
    Ok(())
}

pub fn set_on_top(_app: &AppHandle, _id: i64, _on_top: bool) -> Result<(), String> {
    Err(super::PC_ONLY.into())
}

pub fn restore(_app: &AppHandle) {}

pub fn on_window_event(_window: &Window, _event: &WindowEvent) {}
