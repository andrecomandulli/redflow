//! Redflow's data in the online database, where every build keeps it (phase 2c of
//! docs/team-accounts-plan.md). The local file's code stays for unit tests and as the
//! layout of copies and backups. The steps called here are the functions in supabase/migrations.
//!
//! Reading mostly goes through `snapshot`: the tables needed are copied into a fresh database
//! in memory, laid out like the local file, so the same tested code reads them. Changes go
//! online, never into the copy.

use crate::account::{Account, in_background};
use crate::settings;
use rusqlite::Connection;
use rusqlite::types::Value as Sql;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tauri::AppHandle;

const UNCLEAR: &str = "Redflow online sent an answer it doesn't understand. Try again.";
const GONE: &str = "It no longer exists.";

/// Every table kept online, in an order where each comes after the ones it links to.
pub const ALL: [&str; 13] = [
    "projects", "tasks", "task_steps", "notes", "task_types", "pay_cycles", "time_entries",
    "invoice_lines", "rate_changes", "pay_issues", "settings", "template_groups", "templates",
];

/// Runs online work away from the window, so the app stays responsive while it waits.
pub async fn run<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&Account) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    in_background(app.clone(), work).await
}

/// Runs one database step as the signed-in person and reads its answer.
pub fn call<T: DeserializeOwned>(account: &Account, step: &str, args: Value) -> Result<T, String> {
    understand(account.rest("POST", &format!("rpc/{step}"), Some(&args))?)
}

/// Reads rows the signed-in person owns, such as "task_steps?select=id,text".
pub fn get<T: DeserializeOwned>(account: &Account, path: &str) -> Result<T, String> {
    understand(account.rest("GET", path, None)?)
}

/// Adds a row to one of the person's tables.
pub fn insert(account: &Account, table: &str, row: Value) -> Result<(), String> {
    understand::<Value>(account.rest_with("POST", table, Some(&row), "return=minimal")?).map(|_| ())
}

/// Adds a row to one of the person's tables and returns its new id.
pub fn insert_returning_id(account: &Account, table: &str, row: Value) -> Result<i64, String> {
    let rows: Vec<Value> = understand(account.rest_with("POST", &format!("{table}?select=id"), Some(&row), "return=representation")?)?;
    rows.first().and_then(|r| r["id"].as_i64()).ok_or_else(|| UNCLEAR.into())
}

/// Changes one row by id; says so when it is gone.
pub fn change(account: &Account, table: &str, id: i64, changes: Value) -> Result<(), String> {
    let path = format!("{table}?id=eq.{id}");
    found(understand(account.rest_with("PATCH", &path, Some(&changes), "return=representation")?)?)
}

/// Deletes one row by id; says so when it is gone.
pub fn remove(account: &Account, table: &str, id: i64) -> Result<(), String> {
    let path = format!("{table}?id=eq.{id}");
    found(understand(account.rest_with("DELETE", &path, None, "return=representation")?)?)
}

fn found(rows: Vec<Value>) -> Result<(), String> {
    if rows.is_empty() { Err(GONE.into()) } else { Ok(()) }
}

fn understand<T: DeserializeOwned>((status, answer): (u16, Value)) -> Result<T, String> {
    if (200..300).contains(&status) {
        // Steps that answer nothing read as null, which fits ().
        return serde_json::from_value(answer).map_err(|_| UNCLEAR.into());
    }
    Err(explain(status, &answer))
}

/// Puts the database's refusal in words for the screen.
fn explain(status: u16, answer: &Value) -> String {
    match answer["code"].as_str() {
        Some("P0002") => GONE.into(),
        // Messages the database functions wrote for people, such as "Keep at least one task type."
        Some("P0001") => answer["message"].as_str().unwrap_or(UNCLEAR).into(),
        Some("23505") => duplicate(answer["message"].as_str().unwrap_or_default()).into(),
        Some("23503") => "What it's linked to no longer exists.".into(),
        Some("PGRST301" | "PGRST303") => "You're signed out. Sign in again.".into(),
        _ => match answer["message"].as_str() {
            Some(message) => format!("Redflow online refused that: {message}"),
            None => format!("Redflow online had a problem ({status}). Try again later."),
        },
    }
}

/// Which name is taken, from the rule the database names.
fn duplicate(message: &str) -> &'static str {
    if message.contains("templates_keyword") {
        "Another template already uses that keyword."
    } else if message.contains("template_groups_name") {
        "A group with that name already exists."
    } else {
        "A project with that name already exists."
    }
}

/// A copy of the person's tables in memory, laid out like the local file.
pub fn snapshot(account: &Account, tables: &[&str]) -> Result<Connection, String> {
    if let Some(unknown) = tables.iter().find(|t| !ALL.contains(t)) {
        return Err(format!("Redflow has no table called {unknown}."));
    }
    let answer: Value = call(account, "snapshot", json!({ "p_tables": tables }))?;
    copy_of(&answer, tables)
}

/// Builds the copy from the database's answer, {"table": [row, ...]}.
fn copy_of(answer: &Value, tables: &[&str]) -> Result<Connection, String> {
    let error = |e: rusqlite::Error| e.to_string();
    let copy = Connection::open_in_memory().map_err(error)?;
    crate::db::migrate(&copy).map_err(error)?;
    // Rows arrive in any order, so links are not checked while filling.
    copy.pragma_update(None, "foreign_keys", false).map_err(error)?;
    for table in ALL.iter().filter(|t| tables.contains(t)) {
        copy.execute(&format!("DELETE FROM {table}"), []).map_err(error)?;
        for row in answer[*table].as_array().ok_or(UNCLEAR)? {
            let row = row.as_object().ok_or(UNCLEAR)?;
            if !row.keys().all(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_lowercase() || c == '_')) {
                return Err(UNCLEAR.into());
            }
            let columns: Vec<&str> = row.keys().map(String::as_str).collect();
            let sql = format!(
                "INSERT INTO {table} ({}) VALUES ({})",
                columns.join(", "),
                vec!["?"; columns.len()].join(", ")
            );
            copy.prepare_cached(&sql)
                .and_then(|mut insert| insert.execute(rusqlite::params_from_iter(row.values().map(to_sql))))
                .map_err(error)?;
        }
    }
    Ok(copy)
}

fn to_sql(value: &Value) -> Sql {
    match value {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => n.as_i64().map(Sql::Integer).unwrap_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

/// Saves these settings online as they are in a copy, after code has changed them there.
pub fn save_settings(account: &Account, copy: &Connection, keys: &[&str]) -> Result<(), String> {
    let mut values = Map::new();
    for key in keys {
        let value = settings::get(copy, key).map_err(|e| e.to_string())?;
        values.insert(key.to_string(), value.map(Value::String).unwrap_or(Value::Null));
    }
    call(account, "settings_set", json!({ "p_values": values }))
}

/// Saves settings online from (key, value) pairs; None removes the key.
pub fn set_settings(account: &Account, pairs: &[(&str, Option<&str>)]) -> Result<(), String> {
    let values: Map<String, Value> =
        pairs.iter().map(|(k, v)| (k.to_string(), v.map(|v| Value::String(v.into())).unwrap_or(Value::Null))).collect();
    call(account, "settings_set", json!({ "p_values": values }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_in_plain_words() {
        let gone = json!({ "code": "P0002", "message": "It no longer exists." });
        assert_eq!(explain(400, &gone), "It no longer exists.");
        let twice = json!({ "code": "23505", "message": "duplicate key value" });
        assert_eq!(explain(409, &twice), "A project with that name already exists.");
        let worded = json!({ "code": "P0001", "message": "Keep at least one task type." });
        assert_eq!(explain(400, &worded), "Keep at least one task type.");
        let keyword = json!({ "code": "23505", "message": "duplicate key value violates unique constraint \"templates_keyword_per_person\"" });
        assert_eq!(explain(409, &keyword), "Another template already uses that keyword.");
        let group = json!({ "code": "23505", "message": "duplicate key value violates unique constraint \"template_groups_name_per_person\"" });
        assert_eq!(explain(409, &group), "A group with that name already exists.");
        let other = json!({ "code": "42501", "message": "permission denied" });
        assert_eq!(explain(403, &other), "Redflow online refused that: permission denied");
        assert_eq!(explain(502, &Value::Null), "Redflow online had a problem (502). Try again later.");
    }

    #[test]
    fn the_copy_reads_like_the_local_file() {
        let answer = json!({
            "projects": [{ "id": 7, "name": "Website", "created_at": "2026-12-01 10:00:00", "archived_at": null }],
            "tasks": [
                { "id": 40, "title": "Done one", "created_at": "2026-12-01 10:00:00", "completed_at": "2026-12-02 15:00:00",
                  "priority": 2, "due_date": null, "project_id": 7, "repeat": null, "repeat_day": null,
                  "repeat_of": null, "repeat_until": null, "seasonal": false },
                { "id": 41, "title": "Open one", "created_at": "2026-12-01 10:00:00", "completed_at": null,
                  "priority": 1, "due_date": "2026-12-09", "project_id": 7, "repeat": null, "repeat_day": 9,
                  "repeat_of": null, "repeat_until": null, "seasonal": true }
            ],
            "notes": [{ "id": 3, "title": "Plans", "body": "x", "content": null, "color": "blue", "project_id": 7,
                        "task_id": null, "created_at": "2026-12-01 10:00:00", "updated_at": "2026-12-02 10:00:00" }],
            "task_types": [{ "id": 5, "name": "Meetings", "position": 0, "hidden": false }],
            "pay_cycles": [{ "id": 9, "start_date": "2026-11-24", "end_date": "2026-12-08", "rate_cents": 1500,
                             "local_rate": 56.25, "date_paid": null }],
            "time_entries": [{ "id": 1, "cycle_id": 9, "date": "2026-12-01", "task_type": "Meetings", "minutes": 90, "notes": "" }],
            "invoice_lines": [], "rate_changes": [], "pay_issues": [], "task_steps": [],
            "template_groups": [{ "id": 2, "name": "Emails", "position": 0 }],
            "templates": [{ "id": 8, "group_id": 2, "keyword": "/sig", "name": "Signature", "body": "Best",
                            "html": "<p>Best</p>", "loose": true, "enabled": false,
                            "created_at": "2026-12-01 10:00:00", "updated_at": "2026-12-02 10:00:00" }],
            "settings": [{ "key": "off_season", "value": "1" }]
        });
        let copy = copy_of(&answer, &ALL).unwrap();
        let tasks = crate::db::list(&copy).unwrap();
        assert_eq!(tasks.iter().map(|t| (t.id, t.paused)).collect::<Vec<_>>(), [(41, true), (40, false)]);
        let projects = crate::db::list_projects(&copy).unwrap();
        assert_eq!((projects[0].total, projects[0].done), (2, 1));
        let notes = crate::notes::list(&copy).unwrap();
        assert_eq!((notes[0].link_name.as_deref(), notes[0].color.as_str()), (Some("Website"), "blue"));
        // Only the online task types, not the ones a new local file starts with.
        let types = crate::task_types::list(&copy).unwrap();
        assert_eq!(types.iter().map(|t| (t.name.as_str(), t.uses)).collect::<Vec<_>>(), [("Meetings", 1)]);
        let report = crate::hours_store::report_on(&copy, "2026-12-04").unwrap();
        assert_eq!(report.totals.hours, 1.5);
        let templates = crate::templates::library(&copy).unwrap();
        assert_eq!((templates.groups[0].count, templates.templates[0].loose, templates.templates[0].enabled), (1, true, false));
        assert!(copy_of(&json!({ "tasks": [{ "bad name": 1 }] }), &["tasks"]).is_err());
    }

    #[test]
    fn json_values_fit_the_local_layout() {
        assert_eq!(to_sql(&json!(true)), Sql::Integer(1));
        assert_eq!(to_sql(&json!(56.25)), Sql::Real(56.25));
        assert_eq!(to_sql(&json!(1500)), Sql::Integer(1500));
        assert_eq!(to_sql(&json!("2026-12-04")), Sql::Text("2026-12-04".into()));
        assert_eq!(to_sql(&Value::Null), Sql::Null);
    }
}
