//! "Export everything": a folder of CSV files (they open in Google Sheets or any spreadsheet)
//! and each note as a text file. Times are local; amounts are plain numbers.

use crate::{drive, hours_store, with_db};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// One CSV field. Quotes when needed, and stops a spreadsheet from treating text that
/// starts with = + - @ as a formula.
pub fn field(text: &str, is_text: bool) -> String {
    let text = if is_text && text.starts_with(['=', '+', '-', '@']) { format!("'{text}") } else { text.to_string() };
    if text.contains([',', '"', '\n', '\r']) || text.starts_with(' ') || text.ends_with(' ') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// A CSV file's text, with a byte order mark so every spreadsheet reads it as UTF-8.
pub fn csv(header: &[&str], rows: &[Vec<(String, bool)>]) -> String {
    let mut out = String::from("\u{feff}");
    out.push_str(&header.iter().map(|h| field(h, true)).collect::<Vec<_>>().join(","));
    out.push_str("\r\n");
    for row in rows {
        out.push_str(&row.iter().map(|(v, t)| field(v, *t)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

/// Runs a query and writes every column as it comes.
fn query_csv(conn: &Connection, sql: &str) -> Result<String> {
    let mut stmt = conn.prepare(sql)?;
    let header: Vec<String> = stmt.column_names().into_iter().map(String::from).collect();
    let width = header.len();
    let rows = stmt.query_map([], |row| {
        (0..width)
            .map(|i| {
                Ok(match row.get_ref(i)? {
                    ValueRef::Null => (String::new(), false),
                    ValueRef::Integer(n) => (n.to_string(), false),
                    ValueRef::Real(n) => (n.to_string(), false),
                    ValueRef::Text(t) => (String::from_utf8_lossy(t).into_owned(), true),
                    ValueRef::Blob(_) => (String::new(), false),
                })
            })
            .collect::<Result<Vec<_>>>()
    })?;
    let rows = rows.collect::<Result<Vec<_>>>()?;
    let names: Vec<&str> = header.iter().map(String::as_str).collect();
    Ok(csv(&names, &rows))
}

const TABLES: [(&str, &str); 8] = [
    ("Tasks.csv",
     "SELECT t.id AS \"ID\", t.title AS \"Title\",
             CASE t.priority WHEN 1 THEN 'High' WHEN 2 THEN 'Medium' ELSE 'Low' END AS \"Priority\",
             t.due_date AS \"Due date\", CASE WHEN t.completed_at IS NULL THEN 'No' ELSE 'Yes' END AS \"Done\",
             datetime(t.completed_at, 'localtime') AS \"Finished at\", p.name AS \"Project\",
             t.repeat AS \"Repeats\", t.repeat_until AS \"Repeats until\", datetime(t.created_at, 'localtime') AS \"Created at\"
      FROM tasks t LEFT JOIN projects p ON p.id = t.project_id ORDER BY t.completed_at IS NOT NULL, t.due_date IS NULL, t.due_date, t.id"),
    ("Checklist steps.csv",
     "SELECT t.title AS \"Task\", s.text AS \"Step\", CASE WHEN s.done THEN 'Yes' ELSE 'No' END AS \"Done\"
      FROM task_steps s JOIN tasks t ON t.id = s.task_id ORDER BY t.id, s.id"),
    ("Projects.csv",
     "SELECT name AS \"Project\", CASE WHEN archived_at IS NULL THEN 'No' ELSE 'Yes' END AS \"Archived\",
             (SELECT count(*) FROM tasks WHERE project_id = projects.id) AS \"Tasks\",
             (SELECT count(*) FROM tasks WHERE project_id = projects.id AND completed_at IS NOT NULL) AS \"Done\",
             datetime(created_at, 'localtime') AS \"Created at\"
      FROM projects ORDER BY name"),
    ("Notes.csv",
     "SELECT n.title AS \"Title\", n.body AS \"Text\", p.name AS \"Project\", t.title AS \"Task\",
             datetime(n.created_at, 'localtime') AS \"Created at\", datetime(n.updated_at, 'localtime') AS \"Updated at\"
      FROM notes n LEFT JOIN projects p ON p.id = n.project_id LEFT JOIN tasks t ON t.id = n.task_id
      ORDER BY n.updated_at DESC"),
    ("Hours - payments.csv",
     "SELECT c.start_date AS \"Cycle start\", c.end_date AS \"Cycle end\", i.task_type AS \"Task type\",
             printf('%.2f', i.received_cents / 100.0) AS \"Received ($)\"
      FROM invoice_lines i JOIN pay_cycles c ON c.id = i.cycle_id ORDER BY c.start_date, i.task_type"),
    ("Hours - rate changes.csv",
     "SELECT effective_date AS \"From\", CASE WHEN rate_cents IS NOT NULL THEN printf('%.2f', rate_cents / 100.0) END AS \"Rate ($/hr)\",
             local_rate AS \"Local rate (per $1)\", notes AS \"Notes\"
      FROM rate_changes ORDER BY effective_date, id"),
    ("Hours - payment issues.csv",
     "SELECT p.date_noticed AS \"Noticed\", c.start_date AS \"Cycle start\", c.end_date AS \"Cycle end\",
             p.issue_type AS \"Issue\", CASE WHEN p.amount_cents IS NOT NULL THEN printf('%.2f', p.amount_cents / 100.0) END AS \"Amount ($)\", p.status AS \"Status\",
             p.resolution_notes AS \"Resolution notes\"
      FROM pay_issues p LEFT JOIN pay_cycles c ON c.id = p.cycle_id ORDER BY p.date_noticed, p.id"),
    ("Hours - weekly target.csv",
     "SELECT coalesce((SELECT value / 60.0 FROM settings WHERE key = 'hours_weekly_target_minutes'), 35) AS \"Weekly target (hours)\""),
];

fn money(cents: i64) -> (String, bool) {
    (format!("{:.2}", cents as f64 / 100.0), false)
}

fn optional<T: ToString>(value: Option<T>) -> (String, bool) {
    (value.map(|v| v.to_string()).unwrap_or_default(), false)
}

fn text(value: &str) -> (String, bool) {
    (value.to_string(), true)
}

/// The cycles and the daily log, with the amounts worked out as on the Hours page.
fn hours_files(conn: &Connection, today: &str) -> Result<Vec<(String, String)>> {
    let report = hours_store::report_on(conn, today)?;
    let cycles: Vec<Vec<(String, bool)>> = report
        .cycles
        .iter()
        .map(|c| {
            vec![
                text(&c.name), text(&c.start), text(&c.end), money(c.rates.rate_cents),
                optional(c.rates.local_rate), (format!("{:.2}", c.hours), false), money(c.expected_cents),
                optional(c.expected_local.map(|l| format!("{l:.2}"))), optional(c.received_cents.map(|r| format!("{:.2}", r as f64 / 100.0))),
                optional(c.difference_cents.map(|d| format!("{:.2}", d as f64 / 100.0))),
                text(&serde_json::to_value(c.status).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()),
                optional(c.date_paid.clone()),
            ]
        })
        .collect();
    let mut log = Vec::new();
    for cycle in report.cycles.iter().filter(|c| c.minutes > 0) {
        if let Some(detail) = hours_store::detail_of(conn, cycle.id)? {
            for e in detail.entries {
                log.push(vec![
                    text(&e.date), text(e.day), text(&cycle.name), text(&e.task_type),
                    text(&format!("{}:{:02}", e.minutes / 60, e.minutes % 60)), (format!("{:.2}", e.hours), false),
                    money(e.expected_cents), optional(e.expected_local.map(|l| format!("{l:.2}"))), text(&e.notes),
                ]);
            }
        }
    }
    Ok(vec![
        ("Hours - cycles.csv".into(), csv(&["Cycle", "Start", "End", "Rate ($/hr)", "Local rate (per $1)", "Hours", "Expected ($)",
            "Expected (local)", "Received ($)", "Difference ($)", "Status", "Date paid"], &cycles)),
        ("Hours - daily log.csv".into(), csv(&["Date", "Day", "Cycle", "Task type", "Time (h:mm)", "Hours", "Expected ($)",
            "Expected (local)", "Notes"], &log)),
    ])
}

/// A name that is safe as a file name on every computer.
pub fn file_name(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean: String = clean.chars().take(80).collect();
    let clean = clean.trim_end_matches(['.', ' ']).to_string();
    if clean.is_empty() { "Untitled".into() } else { clean }
}

/// Writes every file into a new folder inside `into`, and returns the folder.
pub fn write_all(conn: &Connection, into: &Path) -> std::result::Result<PathBuf, String> {
    let stamp: String = conn
        .query_row("SELECT strftime('%Y-%m-%d %H%M', 'now', 'localtime')", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let today = &stamp[..10];
    let folder = into.join(format!("Redflow export {stamp}"));
    let notes_folder = folder.join("Notes");
    fs::create_dir_all(&notes_folder).map_err(|e| format!("Could not make the export folder. {e}"))?;
    let write = |name: &str, body: &str| fs::write(folder.join(name), body).map_err(|e| format!("Could not write {name}. {e}"));

    for (name, sql) in TABLES {
        write(name, &query_csv(conn, sql).map_err(|e| e.to_string())?)?;
    }
    for (name, body) in hours_files(conn, today).map_err(|e| e.to_string())? {
        write(&name, &body)?;
    }

    // Each note as a text file, named after its title.
    let mut stmt = conn.prepare("SELECT id, title, body FROM notes ORDER BY id").map_err(|e| e.to_string())?;
    let notes = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .and_then(|rows| rows.collect::<Result<Vec<_>>>())
        .map_err(|e| e.to_string())?;
    let mut used = std::collections::HashSet::new();
    for (id, title, body) in notes {
        let mut name = file_name(&title);
        if !used.insert(name.to_lowercase()) {
            name = format!("{name} ({id})");
        }
        fs::write(notes_folder.join(format!("{name}.txt")), format!("{title}\r\n\r\n{}", body.replace("\r\n", "\n").replace('\n', "\r\n")))
            .map_err(|e| format!("Could not write the note \"{title}\". {e}"))?;
    }
    Ok(folder)
}

#[derive(Serialize)]
pub struct Exported {
    folder: String,
}

/// Exports into Google Drive's "Redflow exports" folder, or a folder the user picks.
#[tauri::command]
pub async fn export_everything(app: AppHandle, to_google_drive: bool) -> std::result::Result<Option<Exported>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let into = if to_google_drive {
            drive::folder().ok_or("Google Drive for desktop isn't running, or its folder can't be found.")?.join("Redflow exports")
        } else {
            let Some(picked) = app.dialog().file().set_title("Choose where to save the export").blocking_pick_folder() else {
                return Ok(None);
            };
            picked.into_path().map_err(|e| e.to_string())?
        };
        let folder = if crate::account::ENABLED {
            let copy = crate::cloud::snapshot(&tauri::Manager::state::<crate::account::Account>(&app), &crate::cloud::ALL)?;
            write_all(&copy, &into)?
        } else {
            with_db(&app, |conn| Ok(write_all(conn, &into)))??
        };
        Ok(Some(Exported { folder: folder.to_string_lossy().into_owned() }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_export_folder(app: AppHandle, folder: String) -> std::result::Result<(), String> {
    app.opener().open_path(folder, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_quoted_and_formulas_kept_as_text() {
        assert_eq!(field("plain", true), "plain");
        assert_eq!(field("a, b", true), "\"a, b\"");
        assert_eq!(field("say \"hi\"", true), "\"say \"\"hi\"\"\"");
        assert_eq!(field("two\nlines", true), "\"two\nlines\"");
        assert_eq!(field("=SUM(A1)", true), "'=SUM(A1)");
        assert_eq!(field("-12.50", false), "-12.50");
        let out = csv(&["A", "B"], &[vec![("1".into(), false), ("x,y".into(), true)]]);
        assert_eq!(out, "\u{feff}A,B\r\n1,\"x,y\"\r\n");
        assert_eq!(file_name("  Plan: Q1/Q2?  "), "Plan Q1 Q2");
        assert_eq!(file_name("..."), "Untitled");
    }

    #[test]
    fn everything_is_written_to_a_new_folder() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (name) VALUES ('Course');
             INSERT INTO tasks (title, project_id, due_date) VALUES ('Read, then write', 1, '2026-12-05');
             INSERT INTO task_steps (task_id, text) VALUES (1, 'Chapter 1');
             INSERT INTO notes (title, body) VALUES ('Ideas', 'one\ntwo'), ('Ideas', 'again');",
        )
        .unwrap();
        hours_store::keep_cycles(&conn, "2026-12-04").unwrap();
        conn.execute_batch(
            "UPDATE pay_cycles SET rate_cents = 1500 WHERE start_date = '2026-07-09';
             INSERT INTO time_entries (cycle_id, date, task_type, minutes)
             SELECT id, '2026-12-01', 'Meetings', 90 FROM pay_cycles WHERE start_date = '2026-11-24';",
        )
        .unwrap();
        let into = std::env::temp_dir().join(format!("redflow-export-test-{}", std::process::id()));
        let folder = write_all(&conn, &into).unwrap();
        let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
        assert!(read("Tasks.csv").contains("\"Read, then write\",Medium,2026-12-05,No"));
        assert!(read("Checklist steps.csv").contains("Chapter 1"));
        assert!(read("Projects.csv").contains("Course,No,1,0"));
        assert!(read("Hours - daily log.csv").contains("2026-12-01,Tue,24 Nov - 8 Dec 2026,Meetings,1:30,1.50,22.50"));
        assert_eq!(read("Hours - cycles.csv").lines().count(), 60);
        assert!(read("Hours - weekly target.csv").contains("35"));
        let notes: Vec<_> = fs::read_dir(folder.join("Notes")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(notes.len(), 2);
        fs::remove_dir_all(&into).ok();
    }
}
