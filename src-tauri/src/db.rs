//! Reads and writes tasks and projects in the local SQLite file.

use crate::settings;
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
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
    /// One of REPEATS, or nothing.
    pub repeat: Option<String>,
    /// The day of the month a monthly task returns to.
    pub repeat_day: Option<i64>,
    /// The last day a repeating task comes back, or nothing to repeat for good.
    pub repeat_until: Option<String>,
    /// A daily or weekday task that rests while off season is on.
    pub seasonal: bool,
    /// Seasonal, and off season is on: shown greyed out, never overdue, no reminder.
    pub paused: bool,
}

/// The setting that is "1" while off season is on.
pub const OFF_SEASON_KEY: &str = "off_season";
/// The name the Dashboard greets you by.
pub const NAME_KEY: &str = "your_name";
pub const NAME_MAX: usize = 40;

/// SQL that is true for a task of `tasks` that off season pauses right now.
pub const PAUSED: &str = "(tasks.seasonal = 1 AND EXISTS (SELECT 1 FROM settings WHERE key = 'off_season' AND value = '1'))";

/// "weekdays" is Monday to Friday.
pub const REPEATS: [&str; 4] = ["daily", "weekdays", "weekly", "monthly"];

/// The parts of a task that the user fills in.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetails {
    pub title: String,
    pub priority: i64,
    pub due_date: Option<String>,
    pub project_id: Option<i64>,
    /// One of REPEATS, or nothing. Weekly and monthly tasks always have a due date.
    pub repeat: Option<String>,
    /// The last day it repeats. Only for a repeating task.
    #[serde(default)]
    pub repeat_until: Option<String>,
    /// Rests in off season. Only for a daily or weekday task.
    #[serde(default)]
    pub seasonal: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub total: i64,
    pub done: i64,
    /// Archived projects keep their tasks but leave the sidebar and the project pickers.
    pub archived: bool,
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
    if version < 7 {
        // `repeat_day` is the day of the month the user chose, so a task on the 31st
        // returns to the 31st after a shorter month. `repeat_of` links a finished copy
        // to the repeating task it came from.
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE tasks ADD COLUMN repeat TEXT;
             ALTER TABLE tasks ADD COLUMN repeat_day INTEGER;
             ALTER TABLE tasks ADD COLUMN repeat_of INTEGER
                 REFERENCES tasks (id) ON DELETE SET NULL;
             PRAGMA user_version = 7;
             COMMIT;",
        )?;
    }
    if version < 8 {
        // Filled in by the next sync: events are copied from Google again each time.
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE events ADD COLUMN response TEXT;
             ALTER TABLE events ADD COLUMN color TEXT NOT NULL DEFAULT '';
             PRAGMA user_version = 8;
             COMMIT;",
        )?;
    }
    if version < 9 {
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE projects ADD COLUMN archived_at TEXT;
             PRAGMA user_version = 9;
             COMMIT;",
        )?;
    }
    if version < 10 {
        // A checklist inside a task. Deleting the task deletes its steps.
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE task_steps (
                 id      INTEGER PRIMARY KEY,
                 task_id INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
                 text    TEXT NOT NULL,
                 done    INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX task_steps_by_task ON task_steps (task_id);
             PRAGMA user_version = 10;
             COMMIT;",
        )?;
    }
    if version < 11 {
        // The last day a repeating task comes back. Empty means it repeats for good.
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE tasks ADD COLUMN repeat_until TEXT;
             PRAGMA user_version = 11;
             COMMIT;",
        )?;
    }
    if version < 12 {
        // Hours and invoices: billing cycles, time entries, payments and two logs.
        conn.execute_batch(&format!("BEGIN; {} PRAGMA user_version = 12; COMMIT;", crate::hours_store::TABLES))?;
    }
    if version < 13 {
        // Task types for hours, which can now be renamed, reordered, added and removed.
        conn.execute_batch("BEGIN;")?;
        crate::task_types::create(conn)?;
        conn.execute_batch("PRAGMA user_version = 13; COMMIT;")?;
    }
    if version < 14 {
        // Daily tasks that rest in off season.
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE tasks ADD COLUMN seasonal INTEGER NOT NULL DEFAULT 0;
             PRAGMA user_version = 14;
             COMMIT;",
        )?;
    }
    if version < 15 {
        // Templates and their groups (kept online; here for copies and backups).
        conn.execute_batch(&format!("BEGIN; {} PRAGMA user_version = 15; COMMIT;", crate::templates::TABLES))?;
    }
    Ok(())
}

/// Every unfinished task, plus the finished ones from today and the latest 100.
/// Most urgent first; finished tasks last, newest first.
pub fn list(conn: &Connection) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, title, priority, due_date, completed_at IS NOT NULL,
                date(completed_at, 'localtime'), project_id, repeat, repeat_day, repeat_until,
                seasonal, {PAUSED}
         FROM tasks
         WHERE completed_at IS NULL
            OR date(completed_at, 'localtime') = date('now', 'localtime')
            OR id IN (SELECT id FROM tasks WHERE completed_at IS NOT NULL
                      ORDER BY completed_at DESC LIMIT 100)
         ORDER BY completed_at IS NOT NULL, completed_at DESC,
                  due_date IS NULL, due_date, priority, id"
    ))?;
    let rows = stmt.query_map([], |row| {
        Ok(Task {
            id: row.get(0)?,
            title: row.get(1)?,
            priority: row.get(2)?,
            due_date: row.get(3)?,
            done: row.get(4)?,
            completed_on: row.get(5)?,
            project_id: row.get(6)?,
            repeat: row.get(7)?,
            repeat_day: row.get(8)?,
            repeat_until: row.get(9)?,
            seasonal: row.get(10)?,
            paused: row.get(11)?,
        })
    })?;
    rows.collect()
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub id: i64,
    pub task_id: i64,
    pub text: String,
    pub done: bool,
}

/// Every step of every task, in the order they were added.
pub fn list_steps(conn: &Connection) -> Result<Vec<Step>> {
    let mut stmt = conn.prepare("SELECT id, task_id, text, done FROM task_steps ORDER BY task_id, id")?;
    let rows = stmt.query_map([], |row| {
        Ok(Step { id: row.get(0)?, task_id: row.get(1)?, text: row.get(2)?, done: row.get(3)? })
    })?;
    rows.collect()
}

/// Returns false when no task has that id.
pub fn add_step(conn: &Connection, task_id: i64, text: &str) -> Result<bool> {
    let changed = conn.execute(
        "INSERT INTO task_steps (task_id, text) SELECT id, ?2 FROM tasks WHERE id = ?1",
        params![task_id, text],
    )?;
    Ok(changed == 1)
}

/// Returns false when no step has that id.
pub fn set_step_done(conn: &Connection, id: i64, done: bool) -> Result<bool> {
    let changed = conn.execute("UPDATE task_steps SET done = ?2 WHERE id = ?1", params![id, done])?;
    Ok(changed == 1)
}

/// Returns false when no step has that id.
pub fn delete_step(conn: &Connection, id: i64) -> Result<bool> {
    let changed = conn.execute("DELETE FROM task_steps WHERE id = ?1", params![id])?;
    Ok(changed == 1)
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct DayCount {
    pub day: String,
    pub count: i64,
}

/// How many tasks were finished on each local day from `from` to `to`. Days with none are left out.
pub fn completed_per_day(conn: &Connection, from: &str, to: &str) -> Result<Vec<DayCount>> {
    let mut stmt = conn.prepare(
        "SELECT date(completed_at, 'localtime') AS day, count(*) FROM tasks
         WHERE completed_at IS NOT NULL AND day BETWEEN ?1 AND ?2
         GROUP BY day ORDER BY day",
    )?;
    let rows = stmt.query_map(params![from, to], |row| Ok(DayCount { day: row.get(0)?, count: row.get(1)? }))?;
    rows.collect()
}

/// True for a real calendar day written as YYYY-MM-DD.
pub fn is_valid_day(conn: &Connection, day: &str) -> Result<bool> {
    conn.query_row("SELECT date(?1) IS ?1", params![day], |row| row.get(0))
}

pub fn add(conn: &Connection, task: &TaskDetails) -> Result<()> {
    conn.execute(
        "INSERT INTO tasks (title, priority, due_date, project_id, repeat, repeat_day, repeat_until, seasonal)
         VALUES (?1, ?2, ?3, ?4, ?5, CAST(strftime('%d', ?3) AS INTEGER), ?6, ?7)",
        params![task.title, task.priority, task.due_date, task.project_id, task.repeat, task.repeat_until, task.seasonal],
    )?;
    Ok(())
}

/// The first date after both `due` and `today`. Missed dates are skipped.
fn next_due(conn: &Connection, repeat: &str, due: &str, day: i64, today: &str) -> Result<String> {
    let sql = match repeat {
        "daily" => "SELECT date(max(?1, ?3), '+1 day'), ?2",
        // The next day, moved on to Monday when it is a Saturday or Sunday.
        "weekdays" => {
            "WITH next (day) AS (SELECT date(max(?1, ?3), '+1 day'))
             SELECT date(day, '+' || CASE strftime('%w', day) WHEN '6' THEN 2 WHEN '0' THEN 1 ELSE 0 END
                              || ' days'), ?2
             FROM next"
        }
        "weekly" => {
            "SELECT date(?1, '+' || (7 * (1 + max(0, CAST(julianday(?3) - julianday(?1) AS INTEGER) / 7)))
                             || ' days'), ?2"
        }
        // This month of the later date if its day is still to come, otherwise the month after.
        // A month that is too short uses its last day.
        _ => {
            "WITH months (first) AS (
                 VALUES (date(max(?1, ?3), 'start of month')),
                        (date(max(?1, ?3), 'start of month', '+1 month'))),
             days (day) AS (
                 SELECT min(date(first, '+' || (?2 - 1) || ' days'), date(first, '+1 month', '-1 day'))
                 FROM months)
             SELECT min(day), ?2 FROM days WHERE day > max(?1, ?3)"
        }
    };
    conn.query_row(sql, params![due, day, today], |row| row.get(0))
}

/// Brings back every-day and every-weekday tasks without a date that were finished before today
/// and haven't reached their end date: each one leaves a finished copy for that day (so the weekly
/// counts keep it) and opens again, with its checklist unticked. A weekday task that opens on a
/// weekend stays out of sight until Monday.
pub fn your_name(conn: &Connection) -> Result<String> {
    Ok(settings::get(conn, NAME_KEY)?.unwrap_or_default())
}

/// Saves the name to greet you by, trimmed; an empty one is removed.
pub fn set_your_name(conn: &Connection, name: &str) -> Result<std::result::Result<String, String>> {
    let name = match check_your_name(name) {
        Ok(name) => name,
        Err(e) => return Ok(Err(e)),
    };
    settings::set(conn, NAME_KEY, (!name.is_empty()).then_some(name.as_str()))?;
    Ok(Ok(name))
}

/// The name trimmed, or the message to show when it is too long.
pub fn check_your_name(name: &str) -> std::result::Result<String, String> {
    let name = name.trim();
    if name.chars().count() > NAME_MAX {
        return Err(format!("Keep your name to {NAME_MAX} characters or fewer."));
    }
    Ok(name.to_string())
}

pub fn off_season(conn: &Connection) -> Result<bool> {
    Ok(settings::get(conn, OFF_SEASON_KEY)?.as_deref() == Some("1"))
}

/// Turns off season on or off. Turning it off brings dated seasonal tasks that fell behind
/// up to today (a weekday task to Monday at the weekend), so they don't all show as overdue.
pub fn set_off_season(conn: &Connection, on: bool, today: &str) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    settings::set(&tx, OFF_SEASON_KEY, on.then_some("1"))?;
    if !on {
        tx.execute(
            "UPDATE tasks SET due_date = CASE
                 WHEN repeat = 'weekdays' AND strftime('%w', ?1) = '6' THEN date(?1, '+2 day')
                 WHEN repeat = 'weekdays' AND strftime('%w', ?1) = '0' THEN date(?1, '+1 day')
                 ELSE ?1 END
             WHERE seasonal = 1 AND completed_at IS NULL AND repeat IN ('daily', 'weekdays')
               AND due_date < ?1 AND (repeat_until IS NULL OR repeat_until >= ?1)",
            [today],
        )?;
    }
    tx.commit()
}

pub fn reopen_daily(conn: &Connection, today: &str) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let finished = "repeat IN ('daily', 'weekdays') AND due_date IS NULL AND completed_at IS NOT NULL
                    AND date(completed_at, 'localtime') < ?1 AND (repeat_until IS NULL OR repeat_until >= ?1)";
    tx.execute(
        &format!(
            "INSERT INTO tasks (title, priority, project_id, completed_at, repeat_of)
             SELECT title, priority, project_id, completed_at, id FROM tasks WHERE {finished}"
        ),
        params![today],
    )?;
    tx.execute(
        &format!("UPDATE task_steps SET done = 0 WHERE task_id IN (SELECT id FROM tasks WHERE {finished})"),
        params![today],
    )?;
    let reopened = tx.execute(&format!("UPDATE tasks SET completed_at = NULL WHERE {finished}"), params![today])?;
    tx.commit()?;
    Ok(reopened)
}

/// Finishes or reopens a task. Returns false when no task has that id.
///
/// Finishing a repeating task leaves a finished copy behind and moves the task itself to
/// its next date, so its notes stay with it. `due` is the date the user saw: a second
/// click that arrives after the move is ignored instead of finishing the next date too.
pub fn set_done(conn: &Connection, id: i64, done: bool, due: Option<&str>) -> Result<bool> {
    let today: String = conn.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))?;
    set_done_on(conn, id, done, due, &today)
}

fn set_done_on(conn: &Connection, id: i64, done: bool, due: Option<&str>, today: &str) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    if done {
        let repeating: Option<(String, String, i64, Option<String>)> = tx
            .query_row(
                "SELECT repeat, due_date, repeat_day, repeat_until FROM tasks
                 WHERE id = ?1 AND completed_at IS NULL AND repeat IS NOT NULL AND due_date IS NOT NULL",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        // Past its end date the task is simply finished.
        let repeating = match repeating {
            Some((repeat, current, day, until)) => {
                let next = next_due(&tx, &repeat, &current, day, today)?;
                if until.is_some_and(|until| next > until) { None } else { Some((current, next)) }
            }
            None => None,
        };
        if let Some((current, next)) = repeating {
            if due == Some(current.as_str()) {
                tx.execute(
                    "INSERT INTO tasks (title, priority, due_date, project_id, completed_at, repeat_of)
                     SELECT title, priority, due_date, project_id, CURRENT_TIMESTAMP, id
                     FROM tasks WHERE id = ?1",
                    params![id],
                )?;
                tx.execute("UPDATE tasks SET due_date = ?2 WHERE id = ?1", params![id, next])?;
                // The checklist starts over for the next time.
                tx.execute("UPDATE task_steps SET done = 0 WHERE task_id = ?1", params![id])?;
                tx.commit()?;
            }
            return Ok(true);
        }
    } else {
        // Reopening the latest copy of a task that still repeats undoes the move.
        // Older copies reopen as ordinary tasks.
        let original: Option<i64> = tx
            .query_row(
                "SELECT t.id FROM tasks c JOIN tasks t ON t.id = c.repeat_of
                 WHERE c.id = ?1 AND c.completed_at IS NOT NULL
                   AND t.repeat IS NOT NULL AND t.completed_at IS NULL
                   AND c.id = (SELECT max(id) FROM tasks WHERE repeat_of = t.id)",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(original) = original {
            tx.execute(
                "UPDATE tasks SET due_date = (SELECT due_date FROM tasks WHERE id = ?2) WHERE id = ?1",
                params![original, id],
            )?;
            // A note may have been linked to the copy.
            tx.execute("UPDATE notes SET task_id = ?1 WHERE task_id = ?2", params![original, id])?;
            tx.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
            tx.commit()?;
            return Ok(true);
        }
    }
    let changed = tx.execute(
        "UPDATE tasks SET completed_at = CASE WHEN ?2 THEN CURRENT_TIMESTAMP END,
             repeat_of = CASE WHEN ?2 THEN repeat_of END
         WHERE id = ?1",
        params![id, done],
    )?;
    tx.commit()?;
    Ok(changed == 1)
}

/// Returns false when no task has that id.
pub fn update(conn: &Connection, id: i64, task: &TaskDetails) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE tasks SET title = ?2, priority = ?3, due_date = ?4, project_id = ?5, repeat = ?6,
             repeat_day = CASE WHEN due_date IS ?4 AND repeat IS ?6 THEN repeat_day
                               ELSE CAST(strftime('%d', ?4) AS INTEGER) END,
             repeat_until = ?7, seasonal = ?8
         WHERE id = ?1",
        params![id, task.title, task.priority, task.due_date, task.project_id, task.repeat, task.repeat_until, task.seasonal],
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
        "SELECT p.id, p.name, count(t.id), count(t.completed_at), p.archived_at IS NOT NULL
         FROM projects p LEFT JOIN tasks t ON t.project_id = p.id
         GROUP BY p.id ORDER BY p.name",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Project { id: row.get(0)?, name: row.get(1)?, total: row.get(2)?, done: row.get(3)?, archived: row.get(4)? })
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

/// Returns false when no project has that id.
pub fn set_project_archived(conn: &Connection, id: i64, archived: bool) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE projects SET archived_at = CASE WHEN ?2 THEN coalesce(archived_at, CURRENT_TIMESTAMP) END WHERE id = ?1",
        params![id, archived],
    )?;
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
            repeat: None,
            repeat_until: None,
            seasonal: false,
        }
    }

    fn repeating(title: &str, repeat: &str, due: &str) -> TaskDetails {
        TaskDetails { repeat: Some(repeat.into()), ..details(title, 2, Some(due), None) }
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
    fn your_name_is_trimmed_checked_and_cleared() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        assert_eq!(your_name(&conn).unwrap(), "");
        assert_eq!(set_your_name(&conn, "  Sam  ").unwrap(), Ok("Sam".to_string()));
        assert_eq!(your_name(&conn).unwrap(), "Sam");
        assert!(set_your_name(&conn, &"x".repeat(41)).unwrap().is_err());
        assert_eq!(your_name(&conn).unwrap(), "Sam");
        set_your_name(&conn, "   ").unwrap().unwrap();
        assert_eq!(your_name(&conn).unwrap(), "");
    }

    #[test]
    fn off_season_pauses_seasonal_tasks_and_catches_them_up() {
        let conn = test_db();
        let seasonal = |title: &str, repeat: &str, due: Option<&str>| TaskDetails {
            repeat: Some(repeat.into()),
            seasonal: true,
            ..details(title, 2, due, None)
        };
        add(&conn, &seasonal("Class prep", "daily", None)).unwrap();
        add(&conn, &seasonal("Grade", "weekdays", Some("2026-11-20"))).unwrap();
        add(&conn, &seasonal("Roll call", "daily", Some("2026-11-20"))).unwrap();
        add(&conn, &TaskDetails { repeat: Some("daily".into()), ..details("Stretch", 2, None, None) }).unwrap();
        let paused = |conn: &Connection| -> Vec<String> {
            list(conn).unwrap().into_iter().filter(|t| t.paused).map(|t| t.title).collect()
        };
        assert!(paused(&conn).is_empty());
        set_off_season(&conn, true, "2026-12-05").unwrap();
        assert!(off_season(&conn).unwrap());
        assert_eq!(paused(&conn), ["Grade", "Roll call", "Class prep"]);
        // Turning it off on a Saturday: the daily task comes to today, the weekday one to Monday.
        set_off_season(&conn, false, "2026-12-05").unwrap();
        assert!(paused(&conn).is_empty());
        let due = |title: &str| list(&conn).unwrap().into_iter().find(|t| t.title == title).unwrap().due_date;
        assert_eq!(due("Grade").as_deref(), Some("2026-12-07"));
        assert_eq!(due("Roll call").as_deref(), Some("2026-12-05"));
        assert_eq!(due("Class prep"), None);
    }

    #[test]
    fn daily_tasks_without_a_date_come_back_each_day() {
        let conn = test_db();
        add(&conn, &TaskDetails { repeat: Some("daily".into()), ..details("Stretch", 2, None, None) }).unwrap();
        let id = list(&conn).unwrap()[0].id;
        add_step(&conn, id, "Neck").unwrap();
        let step = list_steps(&conn).unwrap()[0].id;
        set_step_done(&conn, step, true).unwrap();

        assert!(set_done(&conn, id, true, None).unwrap());
        conn.execute("UPDATE tasks SET completed_at = '2026-12-03 10:00:00' WHERE id = ?1", [id]).unwrap();
        // Ticked today: nothing changes until tomorrow.
        assert_eq!(reopen_daily(&conn, "2026-12-03").unwrap(), 0);
        assert_eq!(reopen_daily(&conn, "2026-12-04").unwrap(), 1);

        let tasks = list(&conn).unwrap();
        let open = tasks.iter().find(|t| t.id == id).unwrap();
        assert!(!open.done && open.due_date.is_none() && open.repeat.as_deref() == Some("daily"));
        let copy = tasks.iter().find(|t| t.id != id).unwrap();
        assert!(copy.done && copy.repeat.is_none());
        assert_eq!(completed_per_day(&conn, "2026-12-01", "2026-12-31").unwrap().len(), 1);
        assert!(!list_steps(&conn).unwrap()[0].done);
        assert_eq!(reopen_daily(&conn, "2026-12-04").unwrap(), 0);
    }

    #[test]
    fn repeating_stops_after_the_end_date() {
        let conn = test_db();
        let until = |d: &str| TaskDetails { repeat_until: Some(d.into()), ..repeating("Water", "weekly", "2026-12-04") };
        add(&conn, &until("2026-12-11")).unwrap();
        let id = list(&conn).unwrap()[0].id;
        assert!(set_done_on(&conn, id, true, Some("2026-12-04"), "2026-12-04").unwrap());
        let task = list(&conn).unwrap().into_iter().find(|t| t.id == id).unwrap();
        assert_eq!((task.due_date.as_deref(), task.done), (Some("2026-12-11"), false));
        // The 18th is after the end date: the task is finished, with no copy.
        assert!(set_done_on(&conn, id, true, Some("2026-12-11"), "2026-12-11").unwrap());
        let tasks = list(&conn).unwrap();
        assert_eq!(tasks.len(), 2);
        assert!(tasks.iter().find(|t| t.id == id).unwrap().done);

        // An every-weekday task without a date stops coming back after its end date.
        add(&conn, &TaskDetails { repeat: Some("weekdays".into()), repeat_until: Some("2026-12-04".into()),
            ..details("Standup", 2, None, None) }).unwrap();
        let standup = list(&conn).unwrap().into_iter().find(|t| t.title == "Standup").unwrap().id;
        set_done(&conn, standup, true, None).unwrap();
        conn.execute("UPDATE tasks SET completed_at = '2026-12-03 10:00:00' WHERE id = ?1", [standup]).unwrap();
        assert_eq!(reopen_daily(&conn, "2026-12-04").unwrap(), 1);
        set_done(&conn, standup, true, None).unwrap();
        conn.execute("UPDATE tasks SET completed_at = '2026-12-04 10:00:00' WHERE id = ?1", [standup]).unwrap();
        assert_eq!(reopen_daily(&conn, "2026-12-07").unwrap(), 0);
    }

    #[test]
    fn checklists_belong_to_a_task_and_start_over_when_it_repeats() {
        let conn = test_db();
        add(&conn, &repeating("Clean", "weekly", "2026-12-04")).unwrap();
        add(&conn, &details("Other", 2, None, None)).unwrap();
        let ids: Vec<i64> = list(&conn).unwrap().iter().map(|t| t.id).collect();
        let (clean, other) = (ids[0], ids[1]);
        assert!(add_step(&conn, clean, "Kitchen").unwrap());
        assert!(add_step(&conn, clean, "Bathroom").unwrap());
        assert!(add_step(&conn, other, "Only step").unwrap());
        assert!(!add_step(&conn, 999, "Nowhere").unwrap());
        let steps = list_steps(&conn).unwrap();
        assert_eq!(steps.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Kitchen", "Bathroom", "Only step"]);

        assert!(set_step_done(&conn, steps[0].id, true).unwrap());
        assert!(list_steps(&conn).unwrap()[0].done);
        set_done_on(&conn, clean, true, Some("2026-12-04"), "2026-12-04").unwrap();
        assert!(list_steps(&conn).unwrap().iter().all(|s| !s.done));

        assert!(delete_step(&conn, steps[1].id).unwrap());
        assert!(!delete_step(&conn, steps[1].id).unwrap());
        delete(&conn, other).unwrap();
        assert_eq!(list_steps(&conn).unwrap().iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Kitchen"]);
    }

    #[test]
    fn add_complete_and_reopen() {
        let conn = test_db();
        add(&conn, &details("Write plan", 1, Some("2026-12-09"), None)).unwrap();
        let task = list(&conn).unwrap().remove(0);
        assert_eq!((task.priority, task.due_date.as_deref()), (1, Some("2026-12-09")));

        assert!(set_done(&conn, task.id, true, Some("2026-12-09")).unwrap());
        let finished = list(&conn).unwrap().remove(0);
        assert!(finished.done && finished.completed_on.is_some());

        assert!(set_done(&conn, task.id, false, None).unwrap());
        let reopened = list(&conn).unwrap().remove(0);
        assert!(!reopened.done && reopened.completed_on.is_none());
        assert!(!set_done(&conn, 999, true, None).unwrap());
    }

    #[test]
    fn next_dates_skip_missed_ones_and_fit_short_months() {
        let conn = test_db();
        for (repeat, due, day, today, expected) in [
            ("daily", "2026-12-04", 4, "2026-12-04", "2026-12-05"),
            ("daily", "2026-12-01", 1, "2026-12-04", "2026-12-05"),
            ("daily", "2026-12-06", 6, "2026-12-04", "2026-12-07"),
            ("weekdays", "2026-12-07", 7, "2026-12-07", "2026-12-08"),
            ("weekdays", "2026-12-04", 4, "2026-12-04", "2026-12-07"),
            ("weekdays", "2026-12-05", 5, "2026-12-05", "2026-12-07"),
            ("weekdays", "2026-12-01", 1, "2026-12-05", "2026-12-07"),
            ("weekly", "2026-12-04", 4, "2026-12-04", "2026-12-11"),
            ("weekly", "2026-11-30", 30, "2026-12-04", "2026-12-07"),
            ("weekly", "2026-11-20", 20, "2026-12-04", "2026-12-11"),
            ("weekly", "2026-12-10", 10, "2026-12-04", "2026-12-17"),
            ("monthly", "2026-12-04", 4, "2026-12-04", "2027-01-04"),
            ("monthly", "2027-01-31", 31, "2027-01-31", "2027-02-28"),
            ("monthly", "2027-02-28", 31, "2027-02-28", "2027-03-31"),
            ("monthly", "2028-01-30", 30, "2028-01-30", "2028-02-29"),
            ("monthly", "2026-09-15", 15, "2026-12-04", "2026-12-15"),
            ("monthly", "2026-09-02", 2, "2026-12-04", "2027-01-02"),
            ("monthly", "2027-01-20", 20, "2026-12-04", "2027-02-20"),
        ] {
            assert_eq!(next_due(&conn, repeat, due, day, today).unwrap(), expected, "{repeat} {due} on {today}");
        }
    }

    #[test]
    fn finishing_a_repeating_task_moves_it_and_reopening_moves_it_back() {
        let conn = test_db();
        let state = || -> Vec<(i64, Option<String>, bool, bool)> {
            list(&conn).unwrap().into_iter().map(|t| (t.id, t.due_date, t.done, t.repeat.is_some())).collect()
        };
        let day = |d: &str| Some(d.to_string());
        add(&conn, &repeating("Water plants", "weekly", "2026-12-04")).unwrap();
        conn.execute("INSERT INTO notes (title, body, task_id) VALUES ('n', '', 1)", []).unwrap();

        assert!(set_done_on(&conn, 1, true, Some("2026-12-04"), "2026-12-04").unwrap());
        let moved = [(1, day("2026-12-11"), false, true), (2, day("2026-12-04"), true, false)];
        assert_eq!(state(), moved);
        // A double click still carries the old date.
        assert!(set_done_on(&conn, 1, true, Some("2026-12-04"), "2026-12-04").unwrap());
        assert_eq!(state(), moved);

        assert!(set_done_on(&conn, 2, false, Some("2026-12-04"), "2026-12-04").unwrap());
        assert_eq!(state(), [(1, day("2026-12-04"), false, true)]);
        let linked: i64 = conn.query_row("SELECT task_id FROM notes", [], |row| row.get(0)).unwrap();
        assert_eq!(linked, 1);
    }

    #[test]
    fn older_copies_and_copies_of_deleted_tasks_reopen_as_ordinary_tasks() {
        let conn = test_db();
        add(&conn, &repeating("Stretch", "daily", "2026-12-04")).unwrap();
        set_done_on(&conn, 1, true, Some("2026-12-04"), "2026-12-04").unwrap();
        set_done_on(&conn, 1, true, Some("2026-12-05"), "2026-12-05").unwrap();

        set_done_on(&conn, 2, false, None, "2026-12-05").unwrap();
        let tasks = list(&conn).unwrap();
        assert_eq!(tasks.iter().filter(|t| !t.done).count(), 2);
        assert_eq!(tasks.iter().find(|t| t.id == 1).unwrap().due_date.as_deref(), Some("2026-12-06"));

        delete(&conn, 1).unwrap();
        assert!(set_done_on(&conn, 3, false, None, "2026-12-05").unwrap());
        assert!(list(&conn).unwrap().iter().all(|t| !t.done && t.repeat.is_none()));
    }

    #[test]
    fn renaming_keeps_the_chosen_day_of_the_month() {
        let conn = test_db();
        add(&conn, &repeating("Rent", "monthly", "2027-01-31")).unwrap();
        set_done_on(&conn, 1, true, Some("2027-01-31"), "2027-01-31").unwrap();
        update(&conn, 1, &repeating("Pay rent", "monthly", "2027-02-28")).unwrap();
        set_done_on(&conn, 1, true, Some("2027-02-28"), "2027-02-28").unwrap();
        let due = |conn: &Connection| list(conn).unwrap().into_iter().find(|t| t.id == 1).unwrap().due_date;
        assert_eq!(due(&conn).as_deref(), Some("2027-03-31"));

        update(&conn, 1, &repeating("Pay rent", "monthly", "2027-03-05")).unwrap();
        set_done_on(&conn, 1, true, Some("2027-03-05"), "2027-03-05").unwrap();
        assert_eq!(due(&conn).as_deref(), Some("2027-04-05"));
    }

    #[test]
    fn finished_tasks_are_counted_by_local_day() {
        let conn = test_db();
        for (title, done) in [("a", Some("2026-12-01 10:00:00")), ("b", Some("2026-12-01 15:00:00")),
                              ("c", Some("2026-12-03 09:00:00")), ("d", Some("2026-11-20 09:00:00")), ("e", None)] {
            conn.execute(
                "INSERT INTO tasks (title, completed_at) VALUES (?1, datetime(?2, 'utc'))",
                params![title, done],
            )
            .unwrap();
        }
        let counts = completed_per_day(&conn, "2026-11-29", "2026-12-05").unwrap();
        let expected = [("2026-12-01", 2), ("2026-12-03", 1)]
            .map(|(day, count)| DayCount { day: day.into(), count });
        assert_eq!(counts, expected);
    }

    #[test]
    fn urgent_first_and_finished_last() {
        let conn = test_db();
        add(&conn, &details("finished", 1, Some("2020-01-01"), None)).unwrap();
        set_done(&conn, 1, true, None).unwrap();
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
        set_done(&conn, 1, true, None).unwrap();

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
    fn archiving_keeps_the_project_and_its_tasks() {
        let conn = test_db();
        add_project(&conn, "Old").unwrap();
        add(&conn, &details("left over", 2, None, Some(1))).unwrap();
        assert!(set_project_archived(&conn, 1, true).unwrap());
        let project = list_projects(&conn).unwrap().remove(0);
        assert!(project.archived && project.total == 1);
        assert_eq!(list(&conn).unwrap()[0].project_id, Some(1));
        assert!(set_project_archived(&conn, 1, false).unwrap());
        assert!(!list_projects(&conn).unwrap()[0].archived);
        assert!(!set_project_archived(&conn, 9, true).unwrap());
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
