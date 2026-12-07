//! The Google Calendar commands the screen can call. They wait for the network,
//! so each one runs on a background thread.

use crate::calendar::{self, Calendar, Event};
use crate::google::{Client, EventDetails, Google};
use crate::with_db;
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
pub struct Status {
    /// Whether the client ID and secret are saved, so signing in again is one click.
    has_client: bool,
    signed_in: bool,
    synced_at: Option<String>,
    calendars: Vec<Calendar>,
    events: Vec<Event>,
}

async fn in_background<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &Google) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || work(&app, &app.state::<Google>()))
        .await
        .map_err(|e| e.to_string())?
}

fn find_calendar(app: &AppHandle, id: &str) -> Result<Calendar, String> {
    let calendars = with_db(app, calendar::list_calendars)?;
    calendars.into_iter().find(|c| c.id == id).ok_or("That calendar no longer exists.".into())
}

/// The local copy of everything, which also works offline.
#[tauri::command]
pub async fn google_status(app: AppHandle) -> Result<Status, String> {
    in_background(app, |app, google| {
        Ok(Status {
            has_client: google.client()?.is_some(),
            signed_in: google.is_signed_in()?,
            synced_at: with_db(app, calendar::synced_at)?,
            calendars: with_db(app, calendar::list_calendars)?,
            events: with_db(app, calendar::list_events)?,
        })
    })
    .await
}

/// Returns the Google page to open. Without a client, the saved one is used.
#[tauri::command]
pub async fn google_start_sign_in(app: AppHandle, client: Option<Client>) -> Result<String, String> {
    in_background(app, |_, google| {
        let client = match client {
            Some(c) => Client { id: c.id.trim().into(), secret: c.secret.trim().into() },
            None => google.client()?.ok_or("Enter the client ID and secret first.")?,
        };
        if client.id.is_empty() || client.secret.is_empty() {
            return Err("Enter both the client ID and the client secret.".into());
        }
        google.start_sign_in(client)
    })
    .await
}

#[tauri::command]
pub async fn google_finish_sign_in(app: AppHandle) -> Result<(), String> {
    in_background(app, |_, google| google.finish_sign_in()).await
}

#[tauri::command]
pub fn google_cancel_sign_in(app: AppHandle) {
    app.state::<Google>().cancel_sign_in();
}

#[tauri::command]
pub async fn google_disconnect(app: AppHandle) -> Result<(), String> {
    in_background(app, |app, google| {
        let _work = google.work.lock().map_err(|e| e.to_string())?;
        google.disconnect()?;
        with_db(app, calendar::clear)
    })
    .await
}

#[tauri::command]
pub async fn google_sync(app: AppHandle) -> Result<(), String> {
    in_background(app, |app, google| {
        let _work = google.work.lock().map_err(|e| e.to_string())?;
        let calendars = google.calendars().map_err(|e| e.message)?;
        with_db(app, |conn| calendar::save_calendars(conn, &calendars))?;
        let range = with_db(app, calendar::sync_range)?;
        for found in with_db(app, calendar::list_calendars)?.iter().filter(|c| c.shown) {
            match google.events(found, &range) {
                Ok(events) => {
                    with_db(app, |conn| calendar::replace_events(conn, &found.id, &events))?
                }
                // One calendar that is gone must not block the others.
                Err(e) if e.status == 404 => eprintln!("skipped a calendar: {}", e.message),
                Err(e) => return Err(e.message),
            }
        }
        with_db(app, calendar::mark_synced)
    })
    .await
}

#[tauri::command]
pub async fn set_calendar_shown(app: AppHandle, id: String, shown: bool) -> Result<(), String> {
    in_background(app, move |app, _| with_db(app, |conn| calendar::set_shown(conn, &id, shown))).await
}

#[tauri::command]
pub async fn add_event(
    app: AppHandle,
    calendar_id: String,
    details: EventDetails,
) -> Result<(), String> {
    in_background(app, move |app, google| {
        let _work = google.work.lock().map_err(|e| e.to_string())?;
        let calendar = find_calendar(app, &calendar_id)?;
        let event = google.save_event(&calendar, None, &details).map_err(|e| e.message)?;
        with_db(app, |conn| calendar::save_event(conn, &event))
    })
    .await
}

#[tauri::command]
pub async fn update_event(
    app: AppHandle,
    calendar_id: String,
    id: String,
    etag: String,
    details: EventDetails,
) -> Result<(), String> {
    in_background(app, move |app, google| {
        let _work = google.work.lock().map_err(|e| e.to_string())?;
        let calendar = find_calendar(app, &calendar_id)?;
        let existing = Some((id.as_str(), etag.as_str()));
        let event = google.save_event(&calendar, existing, &details).map_err(|e| e.message)?;
        with_db(app, |conn| calendar::save_event(conn, &event))
    })
    .await
}

/// Answers an invitation in Google, then updates the local copy.
#[tauri::command]
pub async fn respond_to_event(app: AppHandle, calendar_id: String, id: String, answer: String) -> Result<(), String> {
    if !crate::google::ANSWERS.contains(&answer.as_str()) {
        return Err("That answer isn't valid.".into());
    }
    in_background(app, move |app, google| {
        let _work = google.work.lock().map_err(|e| e.to_string())?;
        let calendar = find_calendar(app, &calendar_id)?;
        match google.respond(&calendar, &id, &answer).map_err(|e| e.message)? {
            Some(event) => with_db(app, |conn| calendar::save_event(conn, &event)),
            None => with_db(app, |conn| calendar::remove_event(conn, &calendar_id, &id)),
        }
    })
    .await
}

#[tauri::command]
pub async fn delete_event(
    app: AppHandle,
    calendar_id: String,
    id: String,
    etag: String,
) -> Result<(), String> {
    in_background(app, move |app, google| {
        let _work = google.work.lock().map_err(|e| e.to_string())?;
        google.delete_event(&calendar_id, &id, &etag).map_err(|e| e.message)?;
        with_db(app, |conn| calendar::remove_event(conn, &calendar_id, &id))
    })
    .await
}

/// Phones: connects the calendar through Google's own account and "Allow" screens, read only.
#[tauri::command]
pub async fn google_phone_connect(app: AppHandle) -> Result<(), String> {
    #[cfg(mobile)]
    return in_background(app, |_, google| google.phone_connect()).await;
    #[cfg(desktop)]
    {
        let _ = app;
        Err("On a PC, sign in with the client ID and secret.".into())
    }
}
