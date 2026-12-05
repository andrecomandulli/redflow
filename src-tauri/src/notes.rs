//! Reads and writes notes. A note can be linked to one project or one task.

use rusqlite::{Connection, OptionalExtension, Result, Row, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub body: String,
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
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
}

const SELECT: &str = "SELECT n.id, n.title, n.body, n.project_id, n.task_id,
            coalesce(p.name, t.title), date(n.updated_at, 'localtime')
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
        "INSERT INTO notes (title, body, project_id, task_id) VALUES (?1, ?2, ?3, ?4)",
        params![note.title, note.body, note.project_id, note.task_id],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Returns false when no note has that id.
pub fn update(conn: &Connection, id: i64, note: &NoteDetails) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE notes SET title = ?2, body = ?3, project_id = ?4, task_id = ?5,
                updated_at = CURRENT_TIMESTAMP
         WHERE id = ?1",
        params![id, note.title, note.body, note.project_id, note.task_id],
    )?;
    Ok(changed == 1)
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
