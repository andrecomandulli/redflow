//! Phase 2d: moving this computer's Redflow file into the signed-in person's account, once.
//! A backup is made first and the file itself is never changed, so it stays as a fallback.
//! Afterwards the numbers here and online are compared and shown.

use crate::account::{self, Account};
use crate::{Backups, backup, cloud, db, local, settings};
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde::Serialize;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

/// Saved in this computer's file once the move is done ("moved") or turned down ("skipped").
const MOVED_KEY: &str = "moved_online";

/// What is sent, table by table, with times as "YYYY-MM-DD HH:MM:SS" in UTC.
const TABLES: [(&str, &str); 13] = [
    ("projects", "SELECT id, name, datetime(created_at) AS created_at, datetime(archived_at) AS archived_at FROM projects"),
    ("tasks", "SELECT id, title, datetime(created_at) AS created_at, datetime(completed_at) AS completed_at, priority,
               due_date, project_id, repeat, repeat_day, repeat_of, repeat_until, seasonal FROM tasks"),
    ("task_steps", "SELECT id, task_id, text, done FROM task_steps"),
    ("notes", "SELECT id, title, body, content, color, project_id, task_id, datetime(created_at) AS created_at,
               datetime(updated_at) AS updated_at FROM notes"),
    ("task_types", "SELECT id, name, position, hidden FROM task_types"),
    ("pay_cycles", "SELECT id, start_date, end_date, rate_cents, local_rate, date_paid FROM pay_cycles"),
    ("time_entries", "SELECT id, cycle_id, date, task_type, minutes, notes FROM time_entries"),
    ("invoice_lines", "SELECT cycle_id, task_type, received_cents FROM invoice_lines"),
    ("rate_changes", "SELECT id, effective_date, rate_cents, local_rate, notes FROM rate_changes"),
    ("pay_issues", "SELECT id, cycle_id, date_noticed, issue_type, amount_cents, status, resolution_notes FROM pay_issues"),
    // The database keeps only the choices that follow the person.
    ("settings", "SELECT key, value FROM settings"),
    ("template_groups", "SELECT id, name, position FROM template_groups"),
    ("templates", "SELECT id, group_id, keyword, name, body, html, loose, enabled, datetime(created_at) AS created_at,
                   datetime(updated_at) AS updated_at FROM templates"),
];

/// The numbers compared after the move. Each works on the local file and on an online copy.
const CHECKS: [(&str, &str); 12] = [
    ("Tasks", "SELECT count(*) FROM tasks"),
    ("Finished tasks", "SELECT count(*) FROM tasks WHERE completed_at IS NOT NULL"),
    ("Checklist steps", "SELECT count(*) FROM task_steps"),
    ("Projects", "SELECT count(*) FROM projects"),
    ("Notes", "SELECT count(*) FROM notes"),
    ("Task types", "SELECT count(*) FROM task_types"),
    ("Pay cycles", "SELECT count(*) FROM pay_cycles"),
    ("Hour entries", "SELECT count(*) FROM time_entries"),
    ("Hours logged", "SELECT printf('%.2f', coalesce(sum(minutes), 0) / 60.0) FROM time_entries"),
    ("Money received", "SELECT printf('$%.2f', coalesce(sum(received_cents), 0) / 100.0) FROM invoice_lines"),
    ("Rate changes", "SELECT count(*) FROM rate_changes"),
    ("Payment issues", "SELECT count(*) FROM pay_issues"),
];

fn sql_error(e: rusqlite::Error) -> String {
    e.to_string()
}

fn rows(conn: &Connection, sql: &str) -> Result<Vec<Value>, String> {
    let mut stmt = conn.prepare(sql).map_err(sql_error)?;
    let names: Vec<String> = stmt.column_names().into_iter().map(String::from).collect();
    let mut found = stmt.query([]).map_err(sql_error)?;
    let mut out = Vec::new();
    while let Some(row) = found.next().map_err(sql_error)? {
        let mut object = Map::new();
        for (i, name) in names.iter().enumerate() {
            let value = match row.get_ref(i).map_err(sql_error)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) => json!(n),
                ValueRef::Real(n) => json!(n),
                ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
                ValueRef::Blob(_) => Value::Null,
            };
            object.insert(name.clone(), value);
        }
        out.push(Value::Object(object));
    }
    Ok(out)
}

/// Everything to send, as the database's move step expects it.
pub fn gather(conn: &Connection) -> Result<Value, String> {
    let mut data = Map::new();
    for (table, sql) in TABLES {
        data.insert(table.into(), Value::Array(rows(conn, sql)?));
    }
    data.insert("name".into(), Value::String(db::your_name(conn).map_err(sql_error)?));
    Ok(Value::Object(data))
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Line {
    label: &'static str,
    value: String,
}

pub fn summary(conn: &Connection) -> Result<Vec<Line>, String> {
    CHECKS
        .iter()
        .map(|(label, sql)| {
            let value = conn
                .query_row(sql, [], |r| match r.get_ref(0)? {
                    ValueRef::Integer(n) => Ok(n.to_string()),
                    other => Ok(other.as_str().unwrap_or_default().to_string()),
                })
                .map_err(sql_error)?;
            Ok(Line { label, value })
        })
        .collect()
}

/// True when this computer's file has anything worth moving.
fn has_data(conn: &Connection) -> Result<bool, String> {
    conn.query_row(
        "SELECT (SELECT count(*) FROM tasks) + (SELECT count(*) FROM projects) + (SELECT count(*) FROM notes)
              + (SELECT count(*) FROM time_entries) + (SELECT count(*) FROM rate_changes)
              + (SELECT count(*) FROM pay_issues) > 0",
        [],
        |r| r.get(0),
    )
    .map_err(sql_error)
}

/// Carries sticky windows over to the notes' new ids.
fn carry_windows(conn: &Connection, new_ids: &Value) -> Result<(), String> {
    for (old, new) in new_ids.as_object().into_iter().flatten() {
        let (Ok(old), Some(new)) = (old.parse::<i64>(), new.as_i64()) else { continue };
        conn.execute(
            "INSERT OR REPLACE INTO note_windows (id, is_sticky, on_top, sticky_x, sticky_y, sticky_width, sticky_height)
             SELECT ?2, is_sticky, on_top, sticky_x, sticky_y, sticky_width, sticky_height FROM notes WHERE id = ?1",
            [old, new],
        )
        .map_err(sql_error)?;
    }
    Ok(())
}

// --- Commands -----------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// Whether to ask now.
    offer: bool,
    /// What this computer's file holds.
    here: Vec<Line>,
}

/// Whether to offer the move: online builds, a file with data, not moved or turned down
/// before, and an account that is still empty.
#[tauri::command]
pub async fn move_status(app: AppHandle) -> Result<Offer, String> {
    let none = || Offer { offer: false, here: Vec::new() };
    if !account::ENABLED {
        return Ok(none());
    }
    let here = local(&app, |conn| {
        let decided = settings::get(conn, MOVED_KEY).map_err(sql_error)?.is_some();
        Ok(if decided || !has_data(conn)? { None } else { Some(summary(conn)?) })
    })?;
    let Some(here) = here else { return Ok(none()) };
    let empty = cloud::run(&app, |online| {
        let copy = cloud::snapshot(online, &["tasks", "projects", "notes", "time_entries", "rate_changes", "pay_issues"])?;
        has_data(&copy).map(|full| !full)
    })
    .await?;
    Ok(Offer { offer: empty, here })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    label: &'static str,
    here: String,
    online: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    lines: Vec<Compared>,
    all_match: bool,
    /// The backup made just before, by file name.
    backup: Option<String>,
}

/// Backs up this computer's file, moves everything online in one go, then compares.
#[tauri::command]
pub async fn move_data_online(app: AppHandle) -> Result<Moved, String> {
    if !account::ENABLED {
        return Err("This version of Redflow doesn't keep data online yet.".into());
    }
    let (backup, data, here) = local(&app, |conn| {
        let backup = backup::make(conn, &app.state::<Backups>().0, "before-move")?;
        Ok((backup, gather(conn)?, summary(conn)?))
    })?;
    let (new_ids, online) = cloud::run(&app, move |online: &Account| {
        let answer: Value = cloud::call(online, "import_everything", json!({ "p_data": data }))?;
        let copy = cloud::snapshot(online, &cloud::ALL)?;
        Ok((answer["notes"].clone(), summary(&copy)?))
    })
    .await?;
    local(&app, |conn| {
        carry_windows(conn, &new_ids)?;
        settings::set(conn, MOVED_KEY, Some("moved")).map_err(sql_error)
    })?;
    let lines: Vec<Compared> = here
        .into_iter()
        .zip(online)
        .map(|(h, o)| Compared { label: h.label, here: h.value, online: o.value })
        .collect();
    let all_match = lines.iter().all(|l| l.here == l.online);
    Ok(Moved { lines, all_match, backup })
}

/// Starts with an empty account instead; this computer's file stays as it is.
#[tauri::command]
pub fn skip_move(app: AppHandle) -> Result<(), String> {
    local(&app, |conn| settings::set(conn, MOVED_KEY, Some("skipped")).map_err(sql_error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_gathered_and_counted_the_same_on_both_sides() {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        assert!(!has_data(&conn).unwrap());
        db::add_project(&conn, "Website").unwrap();
        conn.execute_batch(
            "INSERT INTO tasks (title, project_id, completed_at, seasonal) VALUES ('Done', 1, '2026-12-02 15:00:00', 1);
             INSERT INTO task_steps (task_id, text, done) VALUES (1, 'Step', 1);
             INSERT INTO pay_cycles (start_date, end_date, local_rate) VALUES ('2026-11-24', '2026-12-08', 56.25);
             INSERT INTO time_entries (cycle_id, date, task_type, minutes) VALUES (1, '2026-12-01', 'Meetings', 90);
             INSERT INTO invoice_lines (cycle_id, task_type, received_cents) VALUES (1, 'Meetings', 2250);
             INSERT INTO settings (key, value) VALUES ('your_name', 'Red');",
        )
        .unwrap();
        assert!(has_data(&conn).unwrap());
        let data = gather(&conn).unwrap();
        assert_eq!(data["name"], "Red");
        assert_eq!(data["tasks"][0]["completed_at"], "2026-12-02 15:00:00");
        assert_eq!(data["tasks"][0]["seasonal"], 1);
        assert_eq!(data["pay_cycles"][0]["local_rate"], 56.25);
        assert_eq!(data["task_types"].as_array().unwrap().len(), 6);
        let numbers = summary(&conn).unwrap();
        let get = |label: &str| numbers.iter().find(|l| l.label == label).unwrap().value.clone();
        assert_eq!((get("Tasks"), get("Hours logged"), get("Money received")), ("1".into(), "1.50".into(), "$22.50".into()));
    }
}
