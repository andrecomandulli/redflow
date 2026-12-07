//! Keeps the app running in the system tray when its window is closed.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Window, WindowEvent};

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Closing the window only hides it. Quit in the tray menu ends the app.
pub fn hide_on_close(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        // If hiding fails, let the window close instead of trapping the user.
        if window.hide().is_ok() {
            api.prevent_close();
        }
    }
}

/// The tray item that turns templates on and off.
pub struct TemplatesItem(MenuItem<tauri::Wry>);

/// Shows whether templates are on in the tray menu.
pub fn templates_on(app: &AppHandle, on: bool) {
    if let Some(item) = app.try_state::<TemplatesItem>() {
        let _ = item.0.set_text(if on { "Turn templates off" } else { "Turn templates on" });
    }
}

pub fn create(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Redflow", true, None::<&str>)?;
    let quick = MenuItem::with_id(app, "quick-add", "Quick add a task", true, None::<&str>)?;
    let shift = MenuItem::with_id(app, "shift", "Start shift", true, None::<&str>)?;
    let templates = MenuItem::with_id(app, "templates", "Turn templates off", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    // Templates type into other apps on Windows only.
    let menu = if cfg!(windows) {
        Menu::with_items(app, &[&open, &quick, &shift, &templates, &quit])?
    } else {
        Menu::with_items(app, &[&open, &quick, &shift, &quit])?
    };
    app.manage(crate::shift_timer::TrayItem(shift));
    app.manage(TemplatesItem(templates));

    let mut tray = TrayIconBuilder::new()
        .tooltip("Redflow")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "quick-add" => crate::quick_add::show(app, Some("task")),
            "shift" => crate::shift_timer::toggle_from_tray(app),
            "templates" => crate::templates::switch(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    // A shift still running from before shows "Stop shift".
    crate::shift_timer::changed(app.handle(), false);
    Ok(())
}
