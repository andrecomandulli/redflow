//! The kinds of work hours are logged under, which can be added, renamed, reordered and removed.
//! Entries and payments keep the type's name as text, so a rename updates them too. A type
//! that still has hours or pay under it is hidden instead of deleted, so nothing is lost.

use crate::{account, cloud, hours, shift_timer, with_db};
use serde_json::json;
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// The table, added in layout version 13 (see db::migrate), and its first rows.
pub fn create(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE task_types (
            id        INTEGER PRIMARY KEY,
            name      TEXT NOT NULL UNIQUE COLLATE NOCASE,
            position  INTEGER NOT NULL,
            hidden    INTEGER NOT NULL DEFAULT 0
        );",
    )?;
    let mut insert = conn.prepare("INSERT INTO task_types (name, position) VALUES (?1, ?2)")?;
    for (position, name) in hours::DEFAULT_TASK_TYPES.iter().enumerate() {
        insert.execute(params![name, position as i64])?;
    }
    Ok(())
}

/// The types to pick from, in order.
pub fn active(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM task_types WHERE hidden = 0 ORDER BY position, id")?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

/// The stored spelling of a type, hidden ones included, so old entries can still be edited.
pub fn stored_name(conn: &Connection, name: &str) -> Result<Option<String>> {
    conn.query_row("SELECT name FROM task_types WHERE name = ?1", [name.trim()], |row| row.get(0)).optional()
}

/// The stored spelling of a type, or the message to show.
pub fn check(conn: &Connection, name: &str) -> Result<std::result::Result<String, String>> {
    Ok(stored_name(conn, name)?.ok_or_else(|| "That task type isn't valid.".to_string()))
}

#[derive(Debug, Serialize, PartialEq)]
pub struct TaskType {
    pub id: i64,
    pub name: String,
    pub hidden: bool,
    /// How many entries and payments are under it.
    pub uses: i64,
}

pub fn list(conn: &Connection) -> Result<Vec<TaskType>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.hidden,
                (SELECT COUNT(*) FROM time_entries e WHERE e.task_type = t.name)
              + (SELECT COUNT(*) FROM invoice_lines l WHERE l.task_type = t.name)
         FROM task_types t ORDER BY t.hidden, t.position, t.id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(TaskType { id: row.get(0)?, name: row.get(1)?, hidden: row.get(2)?, uses: row.get(3)? })
    })?;
    rows.collect()
}

/// A name: trimmed, 1 to 40 characters, no "|" (the shift timer keeps its type after one).
pub fn check_name(name: &str) -> std::result::Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        Err("Give the task type a name.".into())
    } else if name.chars().count() > 40 {
        Err("Keep the name to 40 characters or fewer.".into())
    } else if name.contains('|') {
        Err("The name can't have a | in it.".into())
    } else {
        Ok(name)
    }
}

/// What a change did, or the message to show.
pub type Outcome = std::result::Result<String, String>;

pub fn add(conn: &Connection, name: &str) -> Result<Outcome> {
    let name = match check_name(name) {
        Ok(n) => n,
        Err(e) => return Ok(Err(e)),
    };
    let existing: Option<(i64, bool)> =
        conn.query_row("SELECT id, hidden FROM task_types WHERE name = ?1", [&name], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
    match existing {
        Some((id, true)) => {
            show(conn, id)?;
            Ok(Ok("shown".into()))
        }
        Some(_) => Ok(Err("That task type is already in the list.".into())),
        None => {
            conn.execute(
                "INSERT INTO task_types (name, position) VALUES (?1, (SELECT COALESCE(MAX(position), -1) + 1 FROM task_types))",
                [&name],
            )?;
            Ok(Ok("added".into()))
        }
    }
}

/// Renames a type everywhere it is used: entries, payments and the shift timer.
pub fn rename(conn: &Connection, id: i64, name: &str) -> Result<Outcome> {
    let name = match check_name(name) {
        Ok(n) => n,
        Err(e) => return Ok(Err(e)),
    };
    let Some(old) = conn.query_row("SELECT name FROM task_types WHERE id = ?1", [id], |row| row.get::<_, String>(0)).optional()?
    else {
        return Ok(Err("That task type no longer exists.".into()));
    };
    let taken: bool = conn.query_row("SELECT COUNT(*) > 0 FROM task_types WHERE name = ?1 AND id <> ?2", params![name, id], |row| row.get(0))?;
    if taken {
        return Ok(Err("Another task type already has that name.".into()));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute("UPDATE task_types SET name = ?2 WHERE id = ?1", params![id, name])?;
    tx.execute("UPDATE time_entries SET task_type = ?2 WHERE task_type = ?1", params![old, name])?;
    tx.execute("UPDATE invoice_lines SET task_type = ?2 WHERE task_type = ?1", params![old, name])?;
    shift_timer::rename_type(&tx, &old, &name)?;
    tx.commit()?;
    Ok(Ok("renamed".into()))
}

/// Moves a type one place up or down among the ones in use.
pub fn move_by(conn: &Connection, id: i64, up: bool) -> Result<()> {
    let mut stmt = conn.prepare("SELECT id FROM task_types WHERE hidden = 0 ORDER BY position, id")?;
    let mut order: Vec<i64> = stmt.query_map([], |row| row.get(0))?.collect::<Result<_>>()?;
    let Some(at) = order.iter().position(|&t| t == id) else { return Ok(()) };
    let other = if up { at.checked_sub(1) } else { Some(at + 1).filter(|&o| o < order.len()) };
    let Some(other) = other else { return Ok(()) };
    order.swap(at, other);
    let tx = conn.unchecked_transaction()?;
    for (position, id) in order.iter().enumerate() {
        tx.execute("UPDATE task_types SET position = ?2 WHERE id = ?1", params![id, position as i64])?;
    }
    tx.commit()
}

/// Deletes a type nothing is logged under, or hides one that has history.
pub fn remove(conn: &Connection, id: i64) -> Result<Outcome> {
    let Some(found) = list(conn)?.into_iter().find(|t| t.id == id) else {
        return Ok(Err("That task type no longer exists.".into()));
    };
    if !found.hidden && active(conn)?.len() <= 1 {
        return Ok(Err("Keep at least one task type.".into()));
    }
    if found.uses > 0 {
        conn.execute("UPDATE task_types SET hidden = 1 WHERE id = ?1", [id])?;
        Ok(Ok("hidden".into()))
    } else {
        conn.execute("DELETE FROM task_types WHERE id = ?1", [id])?;
        Ok(Ok("deleted".into()))
    }
}

/// Puts a hidden type back at the end of the list.
pub fn show(conn: &Connection, id: i64) -> Result<()> {
    conn.execute(
        "UPDATE task_types SET hidden = 0, position = (SELECT COALESCE(MAX(position), -1) + 1 FROM task_types) WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

// --- Commands -----------------------------------------------------------------------

/// Tells every window, so the pickers and the Hours page load the list again.
fn changed(app: &AppHandle) {
    let _ = app.emit("hours-changed", ());
    shift_timer::changed(app, false);
}

fn finish(app: &AppHandle, outcome: std::result::Result<Outcome, String>) -> std::result::Result<String, String> {
    let done = outcome??;
    changed(app);
    Ok(done)
}

/// Runs one task type step online (see supabase/migrations) and tells every window.
async fn online<T: serde::de::DeserializeOwned + Send + 'static>(
    app: &AppHandle,
    step: &'static str,
    args: serde_json::Value,
) -> std::result::Result<T, String> {
    let done = cloud::run(app, move |online| cloud::call(online, step, args)).await?;
    changed(app);
    Ok(done)
}

#[tauri::command]
pub async fn list_task_types(app: AppHandle) -> std::result::Result<Vec<TaskType>, String> {
    if account::ENABLED {
        return cloud::run(&app, |online| {
            list(&cloud::snapshot(online, &["task_types", "time_entries", "invoice_lines"])?).map_err(|e| e.to_string())
        })
        .await;
    }
    with_db(&app, list)
}

#[tauri::command]
pub async fn add_task_type(app: AppHandle, name: String) -> std::result::Result<String, String> {
    if account::ENABLED {
        return online(&app, "task_type_add", json!({ "p_name": check_name(&name)? })).await;
    }
    finish(&app, with_db(&app, |conn| add(conn, &name)))
}

#[tauri::command]
pub async fn rename_task_type(app: AppHandle, id: i64, name: String) -> std::result::Result<String, String> {
    if account::ENABLED {
        return online(&app, "task_type_rename", json!({ "p_id": id, "p_name": check_name(&name)? })).await;
    }
    finish(&app, with_db(&app, |conn| rename(conn, id, &name)))
}

#[tauri::command]
pub async fn move_task_type(app: AppHandle, id: i64, up: bool) -> std::result::Result<(), String> {
    if account::ENABLED {
        return online(&app, "task_type_move", json!({ "p_id": id, "p_up": up })).await;
    }
    with_db(&app, |conn| move_by(conn, id, up))?;
    changed(&app);
    Ok(())
}

/// Returns "deleted" or "hidden".
#[tauri::command]
pub async fn remove_task_type(app: AppHandle, id: i64) -> std::result::Result<String, String> {
    if account::ENABLED {
        return online(&app, "task_type_remove", json!({ "p_id": id })).await;
    }
    finish(&app, with_db(&app, |conn| remove(conn, id)))
}

#[tauri::command]
pub async fn show_task_type(app: AppHandle, id: i64) -> std::result::Result<(), String> {
    if account::ENABLED {
        return online(&app, "task_type_show", json!({ "p_id": id })).await;
    }
    with_db(&app, |conn| show(conn, id))?;
    changed(&app);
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

    fn id_of(conn: &Connection, name: &str) -> i64 {
        list(conn).unwrap().into_iter().find(|t| t.name == name).unwrap().id
    }

    #[test]
    fn starts_with_the_six_defaults() {
        let conn = test_db();
        assert_eq!(active(&conn).unwrap(), hours::DEFAULT_TASK_TYPES);
        assert_eq!(stored_name(&conn, "meetings").unwrap().as_deref(), Some("Meetings"));
        assert!(check(&conn, "Nope").unwrap().is_err());
    }

    #[test]
    fn add_rename_move_and_remove() {
        let conn = test_db();
        assert_eq!(add(&conn, "  Training   calls ").unwrap(), Ok("added".into()));
        assert!(add(&conn, "training calls").unwrap().is_err(), "names are unique, whatever the case");
        assert!(add(&conn, "").unwrap().is_err());
        assert!(add(&conn, "a|b").unwrap().is_err());
        assert_eq!(active(&conn).unwrap().last().unwrap(), "Training calls");

        // A rename reaches entries, payments and the shift timer.
        conn.execute("INSERT INTO pay_cycles (id, start_date, end_date) VALUES (1, '2026-07-09', '2026-07-23')", []).unwrap();
        conn.execute("INSERT INTO time_entries (cycle_id, date, task_type, minutes) VALUES (1, '2026-07-10', 'Meetings', 60)", []).unwrap();
        conn.execute("INSERT INTO invoice_lines (cycle_id, task_type, received_cents) VALUES (1, 'Meetings', 1000)", []).unwrap();
        shift_timer::start_at(&conn, "Meetings", 5).unwrap();
        let meetings = id_of(&conn, "Meetings");
        assert!(rename(&conn, meetings, "Orientation").unwrap().is_err(), "can't take another type's name");
        assert_eq!(rename(&conn, meetings, "Team meetings").unwrap(), Ok("renamed".into()));
        let in_entries: String = conn.query_row("SELECT task_type FROM time_entries", [], |r| r.get(0)).unwrap();
        let in_payments: String = conn.query_row("SELECT task_type FROM invoice_lines", [], |r| r.get(0)).unwrap();
        assert_eq!((in_entries.as_str(), in_payments.as_str()), ("Team meetings", "Team meetings"));
        let status = shift_timer::status_at(&conn, 10).unwrap();
        assert_eq!((status.timer.unwrap().task_type.as_str(), status.last_task_type.as_str()), ("Team meetings", "Team meetings"));

        // Moving.
        move_by(&conn, id_of(&conn, "Shadowing"), true).unwrap();
        assert_eq!(&active(&conn).unwrap()[..3], ["Orientation", "Shadowing", "Messaging Shift"]);
        move_by(&conn, id_of(&conn, "Orientation"), true).unwrap(); // already first
        assert_eq!(active(&conn).unwrap()[0], "Orientation");

        // A used type is hidden, an unused one deleted.
        assert_eq!(remove(&conn, id_of(&conn, "Team meetings")).unwrap(), Ok("hidden".into()));
        assert_eq!(remove(&conn, id_of(&conn, "Elearning")).unwrap(), Ok("deleted".into()));
        assert!(!active(&conn).unwrap().iter().any(|t| t == "Team meetings" || t == "Elearning"));
        assert_eq!(check(&conn, "team meetings").unwrap(), Ok("Team meetings".into()), "old entries stay editable");
        assert_eq!(list(&conn).unwrap().last().map(|t| (t.hidden, t.uses)), Some((true, 2)));
        // Adding a hidden type's name brings it back.
        assert_eq!(add(&conn, "Team Meetings").unwrap(), Ok("shown".into()));
        assert_eq!(active(&conn).unwrap().last().unwrap(), "Team meetings");
    }

    #[test]
    fn keeps_at_least_one() {
        let conn = test_db();
        for name in hours::DEFAULT_TASK_TYPES.iter().skip(1) {
            remove(&conn, id_of(&conn, name)).unwrap().unwrap();
        }
        assert!(remove(&conn, id_of(&conn, "Orientation")).unwrap().is_err());
    }
}
