//! Reads and writes tasks in the local SQLite file.

use rusqlite::{Connection, Result, params};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    /// 1 is high, 2 is medium, 3 is low.
    pub priority: i64,
    /// A local day, written as YYYY-MM-DD.
    pub due_date: Option<String>,
    pub done: bool,
    /// The local day the task was finished.
    pub completed_on: Option<String>,
}

/// Creates the tables on first run. `user_version` records the layout version,
/// so later changes can upgrade existing files instead of replacing them.
pub fn migrate(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < 1 {
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE tasks (
                 id           INTEGER PRIMARY KEY,
                 title        TEXT NOT NULL,
                 created_at   TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 completed_at TEXT
             );
             PRAGMA user_version = 1;
             COMMIT;",
        )?;
    }
    if version < 2 {
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE tasks ADD COLUMN priority INTEGER NOT NULL DEFAULT 2;
             ALTER TABLE tasks ADD COLUMN due_date TEXT;
             PRAGMA user_version = 2;
             COMMIT;",
        )?;
    }
    Ok(())
}

/// Every unfinished task, plus the finished ones from today and the latest 100.
/// Most urgent first; finished tasks last, newest first.
pub fn list(conn: &Connection) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, priority, due_date, completed_at IS NOT NULL,
                date(completed_at, 'localtime')
         FROM tasks
         WHERE completed_at IS NULL
            OR date(completed_at, 'localtime') = date('now', 'localtime')
            OR id IN (SELECT id FROM tasks WHERE completed_at IS NOT NULL
                      ORDER BY completed_at DESC LIMIT 100)
         ORDER BY completed_at IS NOT NULL, completed_at DESC,
                  due_date IS NULL, due_date, priority, id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Task {
            id: row.get(0)?,
            title: row.get(1)?,
            priority: row.get(2)?,
            due_date: row.get(3)?,
            done: row.get(4)?,
            completed_on: row.get(5)?,
        })
    })?;
    rows.collect()
}

/// True for a real calendar day written as YYYY-MM-DD.
pub fn is_valid_day(conn: &Connection, day: &str) -> Result<bool> {
    conn.query_row("SELECT date(?1) IS ?1", params![day], |row| row.get(0))
}

pub fn add(conn: &Connection, title: &str, priority: i64, due_date: Option<&str>) -> Result<()> {
    conn.execute(
        "INSERT INTO tasks (title, priority, due_date) VALUES (?1, ?2, ?3)",
        params![title, priority, due_date],
    )?;
    Ok(())
}

/// Returns false when no task has that id.
pub fn set_done(conn: &Connection, id: i64, done: bool) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE tasks SET completed_at = CASE WHEN ?2 THEN CURRENT_TIMESTAMP END WHERE id = ?1",
        params![id, done],
    )?;
    Ok(changed == 1)
}

/// Returns false when no task has that id.
pub fn update(
    conn: &Connection,
    id: i64,
    title: &str,
    priority: i64,
    due_date: Option<&str>,
) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE tasks SET title = ?2, priority = ?3, due_date = ?4 WHERE id = ?1",
        params![id, title, priority, due_date],
    )?;
    Ok(changed == 1)
}

/// Permanently removes one task. Returns false when no task has that id.
pub fn delete(conn: &Connection, id: i64) -> Result<bool> {
    let changed = conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
    Ok(changed == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn
    }

    fn titles(conn: &Connection) -> Vec<String> {
        list(conn).unwrap().into_iter().map(|t| t.title).collect()
    }

    #[test]
    fn add_complete_and_reopen() {
        let conn = test_db();
        add(&conn, "Write plan", 1, Some("2026-12-09")).unwrap();
        let task = list(&conn).unwrap().remove(0);
        assert_eq!((task.priority, task.due_date.as_deref()), (1, Some("2026-12-09")));

        assert!(set_done(&conn, task.id, true).unwrap());
        let finished = list(&conn).unwrap().remove(0);
        assert!(finished.done && finished.completed_on.is_some());

        assert!(set_done(&conn, task.id, false).unwrap());
        let reopened = list(&conn).unwrap().remove(0);
        assert!(!reopened.done && reopened.completed_on.is_none());
        assert!(!set_done(&conn, 999, true).unwrap());
    }

    #[test]
    fn urgent_first_and_finished_last() {
        let conn = test_db();
        add(&conn, "finished", 1, Some("2020-01-01")).unwrap();
        set_done(&conn, 1, true).unwrap();
        add(&conn, "undated", 2, None).unwrap();
        add(&conn, "undated high", 1, None).unwrap();
        add(&conn, "later", 1, Some("2026-12-10")).unwrap();
        add(&conn, "sooner low", 3, Some("2026-12-09")).unwrap();
        add(&conn, "sooner high", 1, Some("2026-12-09")).unwrap();
        assert_eq!(
            titles(&conn),
            ["sooner high", "sooner low", "later", "undated high", "undated", "finished"]
        );
    }

    #[test]
    fn update_and_delete_touch_only_one_task() {
        let conn = test_db();
        add(&conn, "Frist", 2, Some("2026-12-09")).unwrap();
        add(&conn, "Second", 2, None).unwrap();

        assert!(update(&conn, 1, "First", 3, None).unwrap());
        let tasks = list(&conn).unwrap();
        assert_eq!((tasks[0].title.as_str(), tasks[0].priority), ("Second", 2));
        assert_eq!((tasks[1].title.as_str(), tasks[1].priority), ("First", 3));
        assert_eq!(tasks[1].due_date, None);

        assert!(delete(&conn, 1).unwrap());
        assert_eq!(titles(&conn), ["Second"]);
        assert!(!update(&conn, 1, "Gone", 2, None).unwrap());
        assert!(!delete(&conn, 1).unwrap());
    }

    #[test]
    fn only_real_days_are_valid() {
        let conn = test_db();
        assert!(is_valid_day(&conn, "2028-02-29").unwrap());
        for bad in ["2026-02-30", "tomorrow", "now", "", "12/09/2026"] {
            assert!(!is_valid_day(&conn, bad).unwrap(), "{bad}");
        }
    }

    #[test]
    fn upgrading_a_version_1_file_keeps_its_tasks() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks (
                 id           INTEGER PRIMARY KEY,
                 title        TEXT NOT NULL,
                 created_at   TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 completed_at TEXT
             );
             INSERT INTO tasks (title) VALUES ('Keep me');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let tasks = list(&conn).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!((tasks[0].title.as_str(), tasks[0].priority), ("Keep me", 2));
    }
}
