//! A small "Quick add" window that a key combination opens from any program.

use std::sync::Mutex;
use tauri::{App, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub const LABEL: &str = "quick-add";
/// Shown to the user. CommandOrControl is Ctrl on Windows and Cmd on a Mac.
const SHORTCUT: &str = "CommandOrControl+Shift+Space";
/// Tells the window to clear itself and take the keyboard.
const OPENED: &str = "quick-add-open";

/// Why the key combination could not be used, if it couldn't.
pub struct Status(pub Mutex<Option<String>>);

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.center();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit_to(LABEL, OPENED, ());
    }
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

/// Makes the hidden window and claims the key combination. Another program may already own it:
/// then the app still starts, and Settings says so.
pub fn create(app: &App) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Quick add")
        .inner_size(560.0, 132.0)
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
                        show(app);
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
