//! Sticky notes: each one is a small window of its own, labelled `note-<id>`.

use crate::{Db, notes};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

/// Tells the main window to reload its lists.
const NOTES_CHANGED: &str = "notes-changed";
/// Asks a sticky to save its text and then call `close_sticky`.
const CLOSE_REQUESTED: &str = "sticky-close";

fn label(id: i64) -> String {
    format!("note-{id}")
}

fn note_id(label: &str) -> Option<i64> {
    label.strip_prefix("note-")?.parse().ok()
}

/// Runs one database step. The lock is released before any window work, because
/// window events also use the database and would otherwise wait forever.
fn with_db<T>(
    app: &AppHandle,
    step: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    let db = app.state::<Db>();
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    step(&conn).map_err(|e| e.to_string())
}

/// True when the top bar of a window placed here could be reached with the mouse.
fn is_on_screen(app: &AppHandle, place: &notes::Place) -> bool {
    let x = place.x + place.width as i32 / 2;
    let y = place.y + 10;
    app.available_monitors().unwrap_or_default().iter().any(|m| {
        let (p, s) = (m.position(), m.size());
        x >= p.x && x < p.x + s.width as i32 && y >= p.y && y < p.y + s.height as i32
    })
}

fn create_window(app: &AppHandle, id: i64, sticky: &notes::Sticky) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, label(id), WebviewUrl::App("index.html".into()))
        .title("Sticky note")
        .inner_size(300.0, 300.0)
        .min_inner_size(240.0, 180.0)
        .decorations(false)
        .skip_taskbar(true)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(sticky.on_top)
        .visible(false)
        .build()?;
    if let Some(place) = sticky.place.as_ref().filter(|p| is_on_screen(app, p)) {
        // Position first: moving to a screen with another scale changes the size.
        window.set_position(PhysicalPosition::new(place.x, place.y))?;
        window.set_size(PhysicalSize::new(place.width, place.height))?;
    }
    window.show()?;
    Ok(window)
}

/// Opens the note as a sticky, or brings its window forward if it is already open.
pub fn open(app: &AppHandle, id: i64) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label(id)) {
        return window.show().and_then(|_| window.set_focus()).map_err(|e| e.to_string());
    }
    let sticky = with_db(app, |conn| notes::sticky(conn, id))?.ok_or("It no longer exists.")?;
    let window = create_window(app, id, &sticky).map_err(|e| e.to_string())?;
    with_db(app, |conn| notes::set_sticky(conn, id, true))?;
    let _ = window.set_focus();
    app.emit(NOTES_CHANGED, ()).map_err(|e| e.to_string())
}

/// Puts the note back in the main app. The sticky saves its text before this.
pub fn close(app: &AppHandle, id: i64) -> Result<(), String> {
    let window = app.get_webview_window(&label(id));
    if let Some(window) = &window {
        save_place(&window.as_ref().window(), id);
    }
    with_db(app, |conn| notes::set_sticky(conn, id, false))?;
    app.emit(NOTES_CHANGED, ()).map_err(|e| e.to_string())?;
    match window {
        Some(window) => window.destroy().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

pub fn set_on_top(app: &AppHandle, id: i64, on_top: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&label(id)) {
        window.set_always_on_top(on_top).map_err(|e| e.to_string())?;
    }
    with_db(app, |conn| notes::set_on_top(conn, id, on_top)).map(|_| ())
}

/// Reopens the stickies that were open when the app last quit.
pub fn restore(app: &AppHandle) {
    let ids = with_db(app, notes::open_stickies).unwrap_or_default();
    for id in ids {
        let opened = with_db(app, |conn| notes::sticky(conn, id)).and_then(|sticky| match sticky {
            Some(sticky) => create_window(app, id, &sticky).map(|_| ()).map_err(|e| e.to_string()),
            None => Ok(()),
        });
        if let Err(e) = opened {
            eprintln!("could not reopen sticky note {id}: {e}");
            // Keeps the note reachable in the main app.
            let _ = with_db(app, |conn| notes::set_sticky(conn, id, false));
        }
    }
}

fn save_place(window: &Window, id: i64) {
    if let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) {
        let place =
            notes::Place { x: position.x, y: position.y, width: size.width, height: size.height };
        let _ = with_db(window.app_handle(), |conn| notes::set_place(conn, id, &place));
    }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let Some(id) = note_id(window.label()) else { return };
    match event {
        // Dragging and resizing need focus, so this catches every move.
        WindowEvent::Focused(false) => save_place(window, id),
        WindowEvent::CloseRequested { api, .. } => {
            if window.emit_to(window.label(), CLOSE_REQUESTED, ()).is_ok() {
                api.prevent_close();
            }
        }
        _ => {}
    }
}
