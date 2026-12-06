//! Reads and writes notes. A note can be linked to one project or one task.

use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    /// The text without formatting.
    pub body: String,
    /// The formatted text as editor JSON. Missing in notes from before formatting.
    pub content: Option<String>,
    pub color: String,
    /// These two belong to this computer, so notes kept online don't carry them.
    #[serde(default)]
    pub is_sticky: bool,
    #[serde(default)]
    pub on_top: bool,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    /// The name of the linked project or task.
    pub link_name: Option<String>,
    /// The local day of the last change.
    pub updated_on: String,
}

/// The parts of a note that the user fills in.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteDetails {
    pub title: String,
    pub body: String,
    pub content: Option<String>,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
}

/// Where a sticky's window is, in screen pixels.
#[derive(Debug, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
pub struct Sticky {
    pub on_top: bool,
    pub place: Option<Place>,
}

/// Sticky windows belong to one computer. For notes kept online (account::ENABLED) they are
/// remembered here, by note id, in this computer's own file; otherwise in the notes table.
pub const WINDOWS_TABLE: &str = "CREATE TABLE IF NOT EXISTS note_windows (
        id            INTEGER PRIMARY KEY,
        is_sticky     INTEGER NOT NULL DEFAULT 0,
        on_top        INTEGER NOT NULL DEFAULT 1,
        sticky_x      INTEGER,
        sticky_y      INTEGER,
        sticky_width  INTEGER,
        sticky_height INTEGER
    )";

fn windows(conn: &Connection, id: Option<i64>) -> Result<&'static str> {
    if !crate::account::ENABLED {
        return Ok("notes");
    }
    if let Some(id) = id {
        conn.execute("INSERT OR IGNORE INTO note_windows (id) VALUES (?1)", [id])?;
    }
    Ok("note_windows")
}

/// Fills in the sticky settings of notes read online, from this computer.
pub fn add_windows(conn: &Connection, notes: &mut [Note]) -> Result<()> {
    let mut stmt = conn.prepare_cached("SELECT is_sticky, on_top FROM note_windows WHERE id = ?1")?;
    for note in notes {
        let saved: Option<(bool, bool)> = stmt.query_row([note.id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        (note.is_sticky, note.on_top) = saved.unwrap_or((false, true));
    }
    Ok(())
}

/// Forgets a deleted online note's window.
pub fn forget_window(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM note_windows WHERE id = ?1", [id]).map(|_| ())
}

pub const COLORS: [&str; 7] = ["yellow", "orange", "pink", "purple", "blue", "green", "gray"];

const SELECT: &str = "SELECT n.id, n.title, n.body, n.project_id, n.task_id,
            coalesce(p.name, t.title), date(n.updated_at, 'localtime'),
            n.content, n.color, n.is_sticky, n.on_top
     FROM notes n
     LEFT JOIN projects p ON p.id = n.project_id
     LEFT JOIN tasks t ON t.id = n.task_id";

fn read(row: &Row) -> Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        project_id: row.get(3)?,
        task_id: row.get(4)?,
        link_name: row.get(5)?,
        updated_on: row.get(6)?,
        content: row.get(7)?,
        color: row.get(8)?,
        is_sticky: row.get(9)?,
        on_top: row.get(10)?,
    })
}

/// Every note, latest change first.
pub fn list(conn: &Connection) -> Result<Vec<Note>> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY n.updated_at DESC, n.id DESC"))?;
    let rows = stmt.query_map([], read)?;
    rows.collect()
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<Note>> {
    conn.query_row(&format!("{SELECT} WHERE n.id = ?1"), params![id], read).optional()
}

/// Returns the new note's id.
pub fn add(conn: &Connection, note: &NoteDetails) -> Result<i64> {
    conn.execute(
        "INSERT INTO notes (title, body, content, project_id, task_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![note.title, note.body, note.content, note.project_id, note.task_id],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Returns false when no note has that id.
pub fn update(conn: &Connection, id: i64, note: &NoteDetails) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE notes SET title = ?2, body = ?3, content = ?4, project_id = ?5,
                task_id = ?6, updated_at = CURRENT_TIMESTAMP
         WHERE id = ?1",
        params![id, note.title, note.body, note.content, note.project_id, note.task_id],
    )?;
    Ok(changed == 1)
}

/// Saves only the text, for stickies. Their link may have changed in the main app.
/// Returns false when no note has that id.
pub fn update_text(conn: &Connection, id: i64, note: &NoteDetails) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE notes SET title = ?2, body = ?3, content = ?4, updated_at = CURRENT_TIMESTAMP
         WHERE id = ?1",
        params![id, note.title, note.body, note.content],
    )?;
    Ok(changed == 1)
}

pub fn set_color(conn: &Connection, id: i64, color: &str) -> Result<bool> {
    let changed = conn.execute("UPDATE notes SET color = ?2 WHERE id = ?1", params![id, color])?;
    Ok(changed == 1)
}

pub fn set_sticky(conn: &Connection, id: i64, is_sticky: bool) -> Result<bool> {
    let table = windows(conn, Some(id))?;
    let changed =
        conn.execute(&format!("UPDATE {table} SET is_sticky = ?2 WHERE id = ?1"), params![id, is_sticky])?;
    Ok(changed == 1)
}

pub fn set_on_top(conn: &Connection, id: i64, on_top: bool) -> Result<bool> {
    let table = windows(conn, Some(id))?;
    let changed = conn.execute(&format!("UPDATE {table} SET on_top = ?2 WHERE id = ?1"), params![id, on_top])?;
    Ok(changed == 1)
}

pub fn set_place(conn: &Connection, id: i64, place: &Place) -> Result<bool> {
    let table = windows(conn, Some(id))?;
    let changed = conn.execute(
        &format!("UPDATE {table} SET sticky_x = ?2, sticky_y = ?3, sticky_width = ?4, sticky_height = ?5
         WHERE id = ?1"),
        params![id, place.x, place.y, place.width, place.height],
    )?;
    Ok(changed == 1)
}

pub fn sticky(conn: &Connection, id: i64) -> Result<Option<Sticky>> {
    let table = windows(conn, Some(id))?;
    conn.query_row(
        &format!("SELECT on_top, sticky_x, sticky_y, sticky_width, sticky_height FROM {table} WHERE id = ?1"),
        params![id],
        |row| {
            let place = match row.get(1)? {
                Some(x) => Some(Place {
                    x,
                    y: row.get(2)?,
                    width: row.get(3)?,
                    height: row.get(4)?,
                }),
                None => None,
            };
            Ok(Sticky { on_top: row.get(0)?, place })
        },
    )
    .optional()
}

/// The ids of notes that are out as stickies.
pub fn open_stickies(conn: &Connection) -> Result<Vec<i64>> {
    let table = windows(conn, None)?;
    let mut stmt = conn.prepare(&format!("SELECT id FROM {table} WHERE is_sticky ORDER BY id"))?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

/// Permanently removes one note. Returns false when no note has that id.
pub fn delete(conn: &Connection, id: i64) -> Result<bool> {
    let changed = conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
    Ok(changed == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        db::add_project(&conn, "Website").unwrap();
        conn.execute("INSERT INTO tasks (title) VALUES ('Call Sam')", []).unwrap();
        conn
    }

    fn note(title: &str, project_id: Option<i64>, task_id: Option<i64>) -> NoteDetails {
        NoteDetails { title: title.into(), project_id, task_id, ..Default::default() }
    }

    #[test]
    fn add_change_and_delete() {
        let conn = test_db();
        let id = add(&conn, &note("Ideas", None, None)).unwrap();
        let other = add(&conn, &note("Other", None, None)).unwrap();

        let body = "Line one\nLine two: \"quotes\" and caf\u{e9}";
        let changed = NoteDetails { body: body.into(), ..note("Plans", Some(1), None) };
        assert!(update(&conn, id, &changed).unwrap());
        let saved = get(&conn, id).unwrap().unwrap();
        assert_eq!((saved.title.as_str(), saved.body.as_str()), ("Plans", body));
        assert_eq!(saved.link_name.as_deref(), Some("Website"));
        assert_eq!(get(&conn, other).unwrap().unwrap().title, "Other");

        assert!(delete(&conn, id).unwrap());
        assert!(get(&conn, id).unwrap().is_none());
        assert!(!update(&conn, id, &changed).unwrap());
        assert!(!delete(&conn, id).unwrap());
        assert_eq!(list(&conn).unwrap().len(), 1);
    }

    #[test]
    fn deleting_a_linked_project_or_task_keeps_the_note() {
        let conn = test_db();
        add(&conn, &note("About the site", Some(1), None)).unwrap();
        add(&conn, &note("About the call", None, Some(1))).unwrap();
        db::delete_project(&conn, 1).unwrap();
        db::delete(&conn, 1).unwrap();

        let notes = list(&conn).unwrap();
        assert_eq!(notes.len(), 2);
        assert!(notes.iter().all(|n| n.project_id.is_none() && n.task_id.is_none()));
        assert!(notes.iter().all(|n| n.link_name.is_none()));
    }

    #[test]
    fn stickies_remember_their_settings_and_keep_links() {
        let conn = test_db();
        let id = add(&conn, &note("Sticky", Some(1), None)).unwrap();
        let fresh = sticky(&conn, id).unwrap().unwrap();
        assert!(fresh.on_top && fresh.place.is_none());
        assert!(open_stickies(&conn).unwrap().is_empty());

        // Screens to the left of the main one have negative positions.
        let place = Place { x: -900, y: 40, width: 320, height: 280 };
        set_sticky(&conn, id, true).unwrap();
        set_on_top(&conn, id, false).unwrap();
        set_place(&conn, id, &place).unwrap();
        set_color(&conn, id, "blue").unwrap();
        let saved = sticky(&conn, id).unwrap().unwrap();
        assert_eq!((saved.on_top, saved.place), (false, Some(place)));
        assert_eq!(open_stickies(&conn).unwrap(), [id]);

        let text = NoteDetails { content: Some("{}".into()), ..note("Renamed", None, None) };
        assert!(update_text(&conn, id, &text).unwrap());
        let saved = get(&conn, id).unwrap().unwrap();
        assert_eq!((saved.title.as_str(), saved.project_id), ("Renamed", Some(1)));
        assert_eq!((saved.color.as_str(), saved.content.as_deref()), ("blue", Some("{}")));
        assert!(saved.is_sticky && !saved.on_top);
    }

    #[test]
    fn latest_change_comes_first() {
        let conn = test_db();
        for title in ["first", "second"] {
            add(&conn, &note(title, None, None)).unwrap();
        }
        conn.execute("UPDATE notes SET updated_at = '2020-01-01 12:00:00'", []).unwrap();
        update(&conn, 1, &note("first", None, None)).unwrap();
        let titles: Vec<_> = list(&conn).unwrap().into_iter().map(|n| n.title).collect();
        assert_eq!(titles, ["first", "second"]);
    }

    #[test]
    fn a_note_has_one_link_at_most() {
        assert!(add(&test_db(), &note("Both", Some(1), Some(1))).is_err());
    }
}
