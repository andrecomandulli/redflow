//! The local copy of Google calendars and events, so they also show offline.

use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Calendar {
    pub id: String,
    pub name: String,
    pub color: String,
    pub can_edit: bool,
    pub is_primary: bool,
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub calendar_id: String,
    pub id: String,
    pub title: String,
    /// A day (YYYY-MM-DD) for all-day events, otherwise a moment with its UTC offset.
    pub starts: String,
    /// Not included in the event: an all-day event on the 5th ends on the 6th.
    pub ends: String,
    pub all_day: bool,
    pub location: String,
    pub link: String,
    /// Google's version mark, used to avoid overwriting newer changes.
    pub etag: String,
    pub repeats: bool,
    pub has_guests: bool,
    pub can_edit: bool,
    /// The user's answer to an invitation: "needsAction", "tentative" or "accepted". None when not invited.
    pub response: Option<String>,
    /// The event's own color, or empty to use its calendar's.
    pub color: String,
}

pub fn list_calendars(conn: &Connection) -> Result<Vec<Calendar>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, color, can_edit, is_primary, shown FROM calendars
         ORDER BY is_primary DESC, name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Calendar {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            can_edit: row.get(3)?,
            is_primary: row.get(4)?,
            shown: row.get(5)?,
        })
    })?;
    rows.collect()
}

/// The events of every calendar the user chose to show.
pub fn list_events(conn: &Connection) -> Result<Vec<Event>> {
    let mut stmt = conn.prepare(
        "SELECT e.calendar_id, e.id, e.title, e.starts, e.ends, e.all_day, e.location,
                e.link, e.etag, e.repeats, e.has_guests, e.can_edit, e.response, e.color
         FROM events e JOIN calendars c ON c.id = e.calendar_id
         WHERE c.shown ORDER BY e.starts",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Event {
            calendar_id: row.get(0)?,
            id: row.get(1)?,
            title: row.get(2)?,
            starts: row.get(3)?,
            ends: row.get(4)?,
            all_day: row.get(5)?,
            location: row.get(6)?,
            link: row.get(7)?,
            etag: row.get(8)?,
            repeats: row.get(9)?,
            has_guests: row.get(10)?,
            can_edit: row.get(11)?,
            response: row.get(12)?,
            color: row.get(13)?,
        })
    })?;
    rows.collect()
}

/// Updates the calendar list and removes calendars that are gone from Google.
/// `shown` is only used for new calendars, so the user's own choice is kept.
pub fn save_calendars(conn: &Connection, calendars: &[Calendar]) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    for old in list_calendars(&tx)? {
        if !calendars.iter().any(|c| c.id == old.id) {
            tx.execute("DELETE FROM calendars WHERE id = ?1", params![old.id])?;
        }
    }
    for c in calendars {
        tx.execute(
            "INSERT INTO calendars (id, name, color, can_edit, is_primary, shown)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, color = excluded.color,
                 can_edit = excluded.can_edit, is_primary = excluded.is_primary",
            params![c.id, c.name, c.color, c.can_edit, c.is_primary, c.shown],
        )?;
    }
    tx.commit()
}

/// Replaces one calendar's events with a fresh copy from Google.
pub fn replace_events(conn: &Connection, calendar_id: &str, events: &[Event]) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM events WHERE calendar_id = ?1", params![calendar_id])?;
    for event in events {
        save_event(&tx, event)?;
    }
    tx.commit()
}

pub fn save_event(conn: &Connection, e: &Event) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO events (calendar_id, id, title, starts, ends, all_day, location,
             link, etag, repeats, has_guests, can_edit, response, color)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            e.calendar_id,
            e.id,
            e.title,
            e.starts,
            e.ends,
            e.all_day,
            e.location,
            e.link,
            e.etag,
            e.repeats,
            e.has_guests,
            e.can_edit,
            e.response,
            e.color
        ],
    )?;
    Ok(())
}

pub fn remove_event(conn: &Connection, calendar_id: &str, id: &str) -> Result<()> {
    conn.execute("DELETE FROM events WHERE calendar_id = ?1 AND id = ?2", params![calendar_id, id])?;
    Ok(())
}

pub fn set_shown(conn: &Connection, id: &str, shown: bool) -> Result<()> {
    conn.execute("UPDATE calendars SET shown = ?2 WHERE id = ?1", params![id, shown])?;
    Ok(())
}

pub fn mark_synced(conn: &Connection) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value)
         VALUES ('google_synced_at', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
        [],
    )?;
    Ok(())
}

pub fn synced_at(conn: &Connection) -> Result<Option<String>> {
    conn.query_row("SELECT value FROM settings WHERE key = 'google_synced_at'", [], |row| row.get(0))
        .optional()
}

/// The period that is copied from Google: a month back and a year ahead.
pub fn sync_range(conn: &Connection) -> Result<(String, String)> {
    conn.query_row(
        "SELECT strftime('%Y-%m-%dT00:00:00Z', 'now', '-31 days'),
                strftime('%Y-%m-%dT00:00:00Z', 'now', '+366 days')",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

/// Removes the whole local copy. Nothing changes in Google.
pub fn clear(conn: &Connection) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM calendars", [])?;
    tx.execute("DELETE FROM settings WHERE key = 'google_synced_at'", [])?;
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn calendar(id: &str, name: &str) -> Calendar {
        Calendar {
            id: id.into(),
            name: name.into(),
            color: "#123456".into(),
            can_edit: true,
            is_primary: false,
            shown: true,
        }
    }

    fn event(calendar_id: &str, id: &str) -> Event {
        Event {
            calendar_id: calendar_id.into(),
            id: id.into(),
            title: "Lunch".into(),
            starts: "2026-12-05".into(),
            ends: "2026-12-06".into(),
            all_day: true,
            location: String::new(),
            link: String::new(),
            etag: "1".into(),
            repeats: false,
            has_guests: false,
            can_edit: true,
            response: None,
            color: String::new(),
        }
    }

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        save_calendars(&conn, &[calendar("a", "Home"), calendar("b", "Work")]).unwrap();
        conn
    }

    #[test]
    fn syncing_keeps_hidden_calendars_hidden_and_drops_removed_ones() {
        let conn = test_db();
        replace_events(&conn, "a", &[event("a", "1")]).unwrap();
        replace_events(&conn, "b", &[event("b", "1")]).unwrap();
        set_shown(&conn, "a", false).unwrap();
        assert_eq!(list_events(&conn).unwrap(), [event("b", "1")]);

        save_calendars(&conn, &[calendar("a", "Renamed")]).unwrap();
        let calendars = list_calendars(&conn).unwrap();
        assert_eq!(calendars.len(), 1);
        assert_eq!((calendars[0].name.as_str(), calendars[0].shown), ("Renamed", false));
        assert!(list_events(&conn).unwrap().is_empty());
    }

    #[test]
    fn replacing_events_only_touches_one_calendar() {
        let conn = test_db();
        replace_events(&conn, "a", &[event("a", "1"), event("a", "2")]).unwrap();
        replace_events(&conn, "b", &[event("b", "1")]).unwrap();
        replace_events(&conn, "a", &[event("a", "3")]).unwrap();
        assert_eq!(list_events(&conn).unwrap().len(), 2);

        remove_event(&conn, "a", "3").unwrap();
        assert_eq!(list_events(&conn).unwrap(), [event("b", "1")]);
    }

    #[test]
    fn disconnecting_clears_the_copy_but_not_tasks() {
        let conn = test_db();
        conn.execute("INSERT INTO tasks (title) VALUES ('Keep me')", []).unwrap();
        replace_events(&conn, "a", &[event("a", "1")]).unwrap();
        mark_synced(&conn).unwrap();
        assert!(synced_at(&conn).unwrap().is_some());

        clear(&conn).unwrap();
        assert!(synced_at(&conn).unwrap().is_none());
        let events: i64 = conn.query_row("SELECT count(*) FROM events", [], |r| r.get(0)).unwrap();
        assert_eq!((events, db::list(&conn).unwrap().len()), (0, 1));
    }
}
