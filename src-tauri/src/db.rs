//! Reads and writes tasks in the local SQLite file.

use rusqlite::{Connection, Result, params};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub done: bool,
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
    Ok(())
}

/// Every unfinished task, plus the ones finished today (local time).
pub fn list_today(conn: &Connection) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, completed_at IS NOT NULL FROM tasks
         WHERE completed_at IS NULL
            OR date(completed_at, 'localtime') = date('now', 'localtime')
         ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Task { id: row.get(0)?, title: row.get(1)?, done: row.get(2)? })
    })?;
    rows.collect()
}

pub fn add(conn: &Connection, title: &str) -> Result<()> {
    conn.execute("INSERT INTO tasks (title) VALUES (?1)", params![title])?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn
    }

    #[test]
    fn add_complete_and_reopen() {
        let conn = test_db();
        add(&conn, "Write plan").unwrap();
        let id = list_today(&conn).unwrap()[0].id;

        assert!(set_done(&conn, id, true).unwrap());
        assert!(list_today(&conn).unwrap()[0].done);

        assert!(set_done(&conn, id, false).unwrap());
        assert!(!list_today(&conn).unwrap()[0].done);
        assert!(!set_done(&conn, 999, true).unwrap());
    }

    #[test]
    fn old_open_tasks_stay_and_old_finished_tasks_drop_off() {
        let conn = test_db();
        conn.execute_batch(
            "INSERT INTO tasks (title, created_at) VALUES ('old open', '2020-01-01 12:00:00');
             INSERT INTO tasks (title, completed_at) VALUES ('old done', '2020-01-01 12:00:00');",
        )
        .unwrap();
        let titles: Vec<_> = list_today(&conn).unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(titles, ["old open"]);
    }

    #[test]
    fn migrating_again_keeps_data() {
        let conn = test_db();
        add(&conn, "Keep me").unwrap();
        migrate(&conn).unwrap();
        assert_eq!(list_today(&conn).unwrap().len(), 1);
    }
}
