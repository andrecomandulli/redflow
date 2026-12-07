//! On a phone there is no tray: the app is opened from the home screen.

use tauri::{App, AppHandle, Window, WindowEvent};

pub fn show_window(_app: &AppHandle) {}

pub fn hide_on_close(_window: &Window, _event: &WindowEvent) {}

pub fn create(_app: &App) -> tauri::Result<()> {
    Ok(())
}
