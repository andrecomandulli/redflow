//! The shift timer: Start, then Stop, then a review before the time goes into the daily log.
//! It is saved in the settings table, so it keeps running when Redflow is closed or restarted.

use crate::{settings, task_types, with_db};
use rusqlite::{Connection, Result};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager, Wry};

const KEY: &str = "hours_timer";
const LAST_TYPE_KEY: &str = "hours_timer_last_type";

/// What is saved: when it started, when it stopped (if it has), and the task type.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub started_ms: i64,
    pub stopped_ms: Option<i64>,
    pub task_type: String,
}

impl Saved {
    fn to_text(&self) -> String {
        format!("{}|{}|{}", self.started_ms, self.stopped_ms.map(|s| s.to_string()).unwrap_or_default(), self.task_type)
    }

    fn from_text(text: &str) -> Option<Saved> {
        let mut parts = text.splitn(3, '|');
        let started_ms = parts.next()?.parse().ok()?;
        let stopped = parts.next()?;
        let stopped_ms = if stopped.is_empty() { None } else { Some(stopped.parse().ok()?) };
        let task_type = parts.next()?.to_string();
        Some(Saved { started_ms, stopped_ms, task_type })
    }
}

/// Whole minutes between two times, rounded, and at least one.
pub fn minutes_between(started_ms: i64, stopped_ms: i64) -> i64 {
    ((stopped_ms - started_ms + 30_000) / 60_000).max(1)
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Timer {
    pub running: bool,
    pub started_ms: i64,
    pub stopped_ms: Option<i64>,
    pub task_type: String,
    /// The local day it started, which the entry is logged on.
    pub date: String,
    /// So far, or in all once stopped.
    pub minutes: i64,
}

#[derive(Debug, Serialize)]
pub struct Status {
    pub timer: Option<Timer>,
    /// The task type picked last time, for the next Start.
    pub last_task_type: String,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn local_day(conn: &Connection, ms: i64) -> Result<String> {
    conn.query_row("SELECT date(?1 / 1000, 'unixepoch', 'localtime')", [ms], |row| row.get(0))
}

fn saved(conn: &Connection) -> Result<Option<Saved>> {
    Ok(settings::get(conn, KEY)?.as_deref().and_then(Saved::from_text))
}

pub fn status_at(conn: &Connection, now: i64) -> Result<Status> {
    let timer = match saved(conn)? {
        Some(s) => Some(Timer {
            running: s.stopped_ms.is_none(),
            date: local_day(conn, s.started_ms)?,
            minutes: minutes_between(s.started_ms, s.stopped_ms.unwrap_or(now)),
            started_ms: s.started_ms,
            stopped_ms: s.stopped_ms,
            task_type: s.task_type,
        }),
        None => None,
    };
    // The type picked last time, if it is still in the list; else the second one (Messaging Shift
    // at first), or the only one.
    let active = task_types::active(conn)?;
    let last = settings::get(conn, LAST_TYPE_KEY)?.filter(|t| active.contains(t));
    let last_task_type = last.or_else(|| active.get(1).or(active.first()).cloned()).unwrap_or_default();
    Ok(Status { timer, last_task_type })
}

/// Starts a shift, unless one is already running or waiting for review.
pub fn start_at(conn: &Connection, task_type: &str, now: i64) -> Result<bool> {
    if saved(conn)?.is_some() {
        return Ok(false);
    }
    settings::set(conn, KEY, Some(&Saved { started_ms: now, stopped_ms: None, task_type: task_type.into() }.to_text()))?;
    settings::set(conn, LAST_TYPE_KEY, Some(task_type))?;
    Ok(true)
}

pub fn stop_at(conn: &Connection, now: i64) -> Result<bool> {
    match saved(conn)? {
        Some(s) if s.stopped_ms.is_none() => {
            settings::set(conn, KEY, Some(&Saved { stopped_ms: Some(now), ..s }.to_text()))?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Picks up a stopped shift again. The time while it was stopped counts too.
pub fn resume(conn: &Connection) -> Result<bool> {
    match saved(conn)? {
        Some(s) if s.stopped_ms.is_some() => {
            settings::set(conn, KEY, Some(&Saved { stopped_ms: None, ..s }.to_text()))?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

pub fn clear(conn: &Connection) -> Result<()> {
    settings::set(conn, KEY, None)
}

/// Follows a task type's new name, in the saved shift and the last one picked.
pub fn rename_type(conn: &Connection, old: &str, new: &str) -> Result<()> {
    if let Some(s) = saved(conn)?.filter(|s| s.task_type == old) {
        settings::set(conn, KEY, Some(&Saved { task_type: new.into(), ..s }.to_text()))?;
    }
    if settings::get(conn, LAST_TYPE_KEY)?.as_deref() == Some(old) {
        settings::set(conn, LAST_TYPE_KEY, Some(new))?;
    }
    Ok(())
}

// --- Telling the windows and the tray -----------------------------------------------

/// The tray's Start / Stop shift item.
pub struct TrayItem(pub MenuItem<Wry>);

/// Refreshes the tray label and tells every window.
pub fn changed(app: &AppHandle, review: bool) {
    let running = with_db(app, |conn| Ok(saved(conn)?.is_some_and(|s| s.stopped_ms.is_none()))).unwrap_or(false);
    if let Some(item) = app.try_state::<TrayItem>() {
        let _ = item.0.set_text(if running { "Stop shift" } else { "Start shift" });
    }
    let _ = app.emit("timer-changed", review);
}

/// The tray item: starts a shift with the last task type, or stops it and opens the review.
pub fn toggle_from_tray(app: &AppHandle) {
    let stopped = with_db(app, |conn| {
        if stop_at(conn, now_ms())? {
            return Ok(true);
        }
        let task_type = status_at(conn, now_ms())?.last_task_type;
        start_at(conn, &task_type, now_ms())?;
        Ok(false)
    })
    .unwrap_or(false);
    if stopped {
        crate::tray::show_window(app);
    }
    changed(app, stopped);
}

// --- Commands -----------------------------------------------------------------------

#[tauri::command]
pub fn timer_status(app: AppHandle) -> std::result::Result<Status, String> {
    with_db(&app, |conn| status_at(conn, now_ms()))
}

#[tauri::command]
pub fn start_timer(app: AppHandle, task_type: String) -> std::result::Result<(), String> {
    let task_type = with_db(&app, |conn| task_types::check(conn, &task_type))??;
    if !with_db(&app, |conn| start_at(conn, &task_type, now_ms()))? {
        return Err("A shift is already going.".into());
    }
    changed(&app, false);
    Ok(())
}

#[tauri::command]
pub fn stop_timer(app: AppHandle) -> std::result::Result<(), String> {
    with_db(&app, |conn| stop_at(conn, now_ms()))?;
    changed(&app, true);
    Ok(())
}

#[tauri::command]
pub fn resume_timer(app: AppHandle) -> std::result::Result<(), String> {
    with_db(&app, resume)?;
    changed(&app, false);
    Ok(())
}

/// Throws the shift away, or ends it once its entry is saved.
#[tauri::command]
pub fn clear_timer(app: AppHandle) -> std::result::Result<(), String> {
    with_db(&app, clear)?;
    changed(&app, false);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn
    }

    #[test]
    fn a_shift_runs_stops_and_rounds_to_the_minute() {
        let conn = test_db();
        assert!(status_at(&conn, 0).unwrap().timer.is_none());
        assert_eq!(status_at(&conn, 0).unwrap().last_task_type, "Messaging Shift");
        let start = 1_780_000_000_000; // a moment in 2026
        assert!(start_at(&conn, "Meetings", start).unwrap());
        assert!(!start_at(&conn, "Meetings", start + 5).unwrap(), "only one shift at a time");
        let running = status_at(&conn, start + 90 * 60_000 + 29_000).unwrap().timer.unwrap();
        assert!(running.running);
        assert_eq!((running.minutes, running.task_type.as_str()), (90, "Meetings"));
        assert!(stop_at(&conn, start + 125 * 60_000 + 31_000).unwrap());
        // Later "now" doesn't change a stopped shift.
        let stopped = status_at(&conn, start + 999 * 60_000).unwrap().timer.unwrap();
        assert!(!stopped.running);
        assert_eq!(stopped.minutes, 126);
        assert!(resume(&conn).unwrap());
        assert!(status_at(&conn, start).unwrap().timer.unwrap().running);
        clear(&conn).unwrap();
        assert!(status_at(&conn, 0).unwrap().timer.is_none());
        assert_eq!(status_at(&conn, 0).unwrap().last_task_type, "Meetings");
        assert_eq!(minutes_between(0, 10_000), 1);
        assert_eq!(Saved::from_text("5||Other"), Some(Saved { started_ms: 5, stopped_ms: None, task_type: "Other".into() }));
        assert_eq!(Saved::from_text("x||Other"), None);
    }
}
