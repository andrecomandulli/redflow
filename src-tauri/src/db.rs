//! Reads and writes tasks and projects in the local SQLite file.

use rusqlite::{Connection, Result, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    /// 1 is high, 2 is medium, 3 is low.
    pub priority: i64,
    /// A local day, written as YYYY-MM-DD.
    pub due_date: Option<String>,
    pub done: bool,
    pub project_id: Option<i64>,
    /// The local day the task was finished.
    pub completed_on: Option<String>,
}

/// The parts of a task that the user fills in.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetails {
    pub title: String,
    pub priority: i64,
    pub due_date: Option<String>,
    pub project_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub total: i64,
    pub done: i64,
}

/// Creates the tables on first run. `user_version` records the layout version,
/// so later changes can upgrade existing files instead of replacing them.
pub fn migrate(conn: &Connection) -> Result<()> {
    // Lets SQLite clear links to a project or task when that one is deleted.
    conn.pragma_update(None, "foreign_keys", true)?;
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
    if version < 3 {
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE projects (
                 id         INTEGER PRIMARY KEY,
                 name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
                 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );
             ALTER TABLE tasks ADD COLUMN project_id INTEGER
                 REFERENCES projects (id) ON DELETE SET NULL;
             PRAGMA user_version = 3;
             COMMIT;",
        )?;
    }
    if version < 4 {
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE notes (
                 id         INTEGER PRIMARY KEY,
                 title      TEXT NOT NULL,
                 body       TEXT NOT NULL,
                 project_id INTEGER REFERENCES projects (id) ON DELETE SET NULL,
                 task_id    INTEGER REFERENCES tasks (id) ON DELETE SET NULL,
                 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 CHECK (project_id IS NULL OR task_id IS NULL)
             );
             PRAGMA user_version = 4;
             COMMIT;",
        )?;
    }
    if version < 5 {
        // `content` is the formatted text. `body` stays as the same text without
        // formatting, for searching and for notes written before formatting existed.
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE notes ADD COLUMN content TEXT;
             ALTER TABLE notes ADD COLUMN color TEXT NOT NULL DEFAULT 'yellow';
             ALTER TABLE notes ADD COLUMN is_sticky INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE notes ADD COLUMN on_top INTEGER NOT NULL DEFAULT 1;
             ALTER TABLE notes ADD COLUMN sticky_x INTEGER;
             ALTER TABLE notes ADD COLUMN sticky_y INTEGER;
             ALTER TABLE notes ADD COLUMN sticky_width INTEGER;
             ALTER TABLE notes ADD COLUMN sticky_height INTEGER;
             PRAGMA user_version = 5;
             COMMIT;",
        )?;
    }
    if version < 6 {
        // A copy of Google Calendar. Google stays the original.
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE calendars (
                 id         TEXT PRIMARY KEY,
                 name       TEXT NOT NULL,
                 color      TEXT NOT NULL,
                 can_edit   INTEGER NOT NULL,
                 is_primary INTEGER NOT NULL,
                 shown      INTEGER NOT NULL
             );
             CREATE TABLE events (
                 calendar_id TEXT NOT NULL REFERENCES calendars (id) ON DELETE CASCADE,
                 id          TEXT NOT NULL,
                 title       TEXT NOT NULL,
                 starts      TEXT NOT NULL,
                 ends        TEXT NOT NULL,
                 all_day     INTEGER NOT NULL,
                 location    TEXT NOT NULL,
                 link        TEXT NOT NULL,
                 etag        TEXT NOT NULL,
                 repeats     INTEGER NOT NULL,
                 has_guests  INTEGER NOT NULL,
                 can_edit    INTEGER NOT NULL,
                 PRIMARY KEY (calendar_id, id)
             );
             PRAGMA user_version = 6;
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
                date(completed_at, 'localtime'), project_id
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
            project_id: row.get(6)?,
        })
    })?;
    rows.collect()
}

/// True for a real calendar day written as YYYY-MM-DD.
pub fn is_valid_day(conn: &Connection, day: &str) -> Result<bool> {
    conn.query_row("SELECT date(?1) IS ?1", params![day], |row| row.get(0))
}

pub fn add(conn: &Connection, task: &TaskDetails) -> Result<()> {
    conn.execute(
        "INSERT INTO tasks (title, priority, due_date, project_id) VALUES (?1, ?2, ?3, ?4)",
        params![task.title, task.priority, task.due_date, task.project_id],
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
pub fn update(conn: &Connection, id: i64, task: &TaskDetails) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE tasks SET title = ?2, priority = ?3, due_date = ?4, project_id = ?5 WHERE id = ?1",
        params![id, task.title, task.priority, task.due_date, task.project_id],
    )?;
    Ok(changed == 1)
}

/// Permanently removes one task. Returns false when no task has that id.
pub fn delete(conn: &Connection, id: i64) -> Result<bool> {
    let changed = conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
    Ok(changed == 1)
}

/// Every project by name, with counts that include all of its tasks.
pub fn list_projects(conn: &Connection) -> Result<Vec<Project>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, count(t.id), count(t.completed_at)
         FROM projects p LEFT JOIN tasks t ON t.project_id = p.id
         GROUP BY p.id ORDER BY p.name",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Project { id: row.get(0)?, name: row.get(1)?, total: row.get(2)?, done: row.get(3)? })
    })?;
    rows.collect()
}

pub fn add_project(conn: &Connection, name: &str) -> Result<()> {
    conn.execute("INSERT INTO projects (name) VALUES (?1)", params![name])?;
    Ok(())
}

/// Returns false when no project has that id.
pub fn rename_project(conn: &Connection, id: i64, name: &str) -> Result<bool> {
    let changed = conn.execute("UPDATE projects SET name = ?2 WHERE id = ?1", params![id, name])?;
    Ok(changed == 1)
}

/// Removes the project and keeps its tasks, which then have no project.
/// Returns false when no project has that id.
pub fn delete_project(conn: &Connection, id: i64) -> Result<bool> {
    let changed = conn.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
    Ok(changed == 1)
}

/// True when saving failed because another project already has that name.
pub fn is_duplicate(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(e, _)
        if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(title: &str, priority: i64, due: Option<&str>, project: Option<i64>) -> TaskDetails {
        TaskDetails {
            title: title.into(),
            priority,
            due_date: due.map(Into::into),
            project_id: project,
        }
    }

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
        add(&conn, &details("Write plan", 1, Some("2026-12-09"), None)).unwrap();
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
        add(&conn, &details("finished", 1, Some("2020-01-01"), None)).unwrap();
        set_done(&conn, 1, true).unwrap();
        add(&conn, &details("undated", 2, None, None)).unwrap();
        add(&conn, &details("undated high", 1, None, None)).unwrap();
        add(&conn, &details("later", 1, Some("2026-12-10"), None)).unwrap();
        add(&conn, &details("sooner low", 3, Some("2026-12-09"), None)).unwrap();
        add(&conn, &details("sooner high", 1, Some("2026-12-09"), None)).unwrap();
        assert_eq!(
            titles(&conn),
            ["sooner high", "sooner low", "later", "undated high", "undated", "finished"]
        );
    }

    #[test]
    fn update_and_delete_touch_only_one_task() {
        let conn = test_db();
        add(&conn, &details("Frist", 2, Some("2026-12-09"), None)).unwrap();
        add(&conn, &details("Second", 2, None, None)).unwrap();

        assert!(update(&conn, 1, &details("First", 3, None, None)).unwrap());
        let tasks = list(&conn).unwrap();
        assert_eq!((tasks[0].title.as_str(), tasks[0].priority), ("Second", 2));
        assert_eq!((tasks[1].title.as_str(), tasks[1].priority), ("First", 3));
        assert_eq!(tasks[1].due_date, None);

        assert!(delete(&conn, 1).unwrap());
        assert_eq!(titles(&conn), ["Second"]);
        assert!(!update(&conn, 1, &details("Gone", 2, None, None)).unwrap());
        assert!(!delete(&conn, 1).unwrap());
    }

    #[test]
    fn projects_count_their_tasks_and_deleting_keeps_them() {
        let conn = test_db();
        add_project(&conn, "Website").unwrap();
        add_project(&conn, "Empty").unwrap();
        add(&conn, &details("one", 2, None, Some(1))).unwrap();
        add(&conn, &details("two", 2, None, Some(1))).unwrap();
        add(&conn, &details("other", 2, None, None)).unwrap();
        set_done(&conn, 1, true).unwrap();

        let counts: Vec<_> =
            list_projects(&conn).unwrap().into_iter().map(|p| (p.name, p.total, p.done)).collect();
        assert_eq!(counts, [("Empty".into(), 0, 0), ("Website".into(), 2, 1)]);

        assert!(delete_project(&conn, 1).unwrap());
        assert!(!delete_project(&conn, 1).unwrap());
        let tasks = list(&conn).unwrap();
        assert_eq!(tasks.len(), 3);
        assert!(tasks.iter().all(|t| t.project_id.is_none()));
        assert!(add(&conn, &details("lost", 2, None, Some(1))).is_err());
    }

    #[test]
    fn project_names_are_unique_ignoring_case() {
        let conn = test_db();
        add_project(&conn, "Website").unwrap();
        add_project(&conn, "Book").unwrap();
        assert!(is_duplicate(&add_project(&conn, "website").unwrap_err()));
        assert!(is_duplicate(&rename_project(&conn, 2, "WEBSITE").unwrap_err()));
        assert!(rename_project(&conn, 1, "WebSite").unwrap());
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
    fn upgrading_an_old_file_keeps_its_tasks() {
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
