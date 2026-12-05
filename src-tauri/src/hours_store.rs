//! Saves and loads hours, payments and the two logs, and the commands the Hours page calls.
//! The sums themselves are in hours.rs.

use crate::hours::{self, CycleDetail, CycleRow, EntryRow, ReceivedRow, Report};
use crate::{settings, with_db};
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

const TARGET_KEY: &str = "hours_weekly_target_minutes";
const LOCAL_NAME_KEY: &str = "hours_local_name";
const DEFAULT_TARGET: i64 = 35 * 60;

/// The tables, added in layout version 12 (see db::migrate).
pub const TABLES: &str = "
    CREATE TABLE pay_cycles (
        id          INTEGER PRIMARY KEY,
        start_date  TEXT NOT NULL UNIQUE,
        end_date    TEXT NOT NULL,
        rate_cents  INTEGER,
        local_rate  REAL,
        date_paid   TEXT
    );
    CREATE TABLE time_entries (
        id          INTEGER PRIMARY KEY,
        cycle_id    INTEGER NOT NULL REFERENCES pay_cycles (id) ON DELETE CASCADE,
        date        TEXT NOT NULL,
        task_type   TEXT NOT NULL,
        minutes     INTEGER NOT NULL,
        notes       TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX time_entries_by_cycle ON time_entries (cycle_id);
    CREATE TABLE invoice_lines (
        cycle_id        INTEGER NOT NULL REFERENCES pay_cycles (id) ON DELETE CASCADE,
        task_type       TEXT NOT NULL,
        received_cents  INTEGER NOT NULL,
        PRIMARY KEY (cycle_id, task_type)
    );
    CREATE TABLE rate_changes (
        id              INTEGER PRIMARY KEY,
        effective_date  TEXT NOT NULL,
        rate_cents      INTEGER,
        local_rate      REAL,
        notes           TEXT NOT NULL DEFAULT ''
    );
    CREATE TABLE pay_issues (
        id                INTEGER PRIMARY KEY,
        cycle_id          INTEGER REFERENCES pay_cycles (id) ON DELETE SET NULL,
        date_noticed      TEXT NOT NULL,
        issue_type        TEXT NOT NULL,
        amount_cents      INTEGER,
        status            TEXT NOT NULL,
        resolution_notes  TEXT NOT NULL DEFAULT ''
    );";

fn today(conn: &Connection) -> Result<String> {
    conn.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))
}

/// Adds any missing cycles up to the end of next year (and at least 2028).
pub fn keep_cycles(conn: &Connection, today: &str) -> Result<()> {
    let mut insert = conn.prepare_cached("INSERT OR IGNORE INTO pay_cycles (start_date, end_date) VALUES (?1, ?2)")?;
    for (start, end) in hours::cycles_to_keep(today) {
        insert.execute(params![start, end])?;
    }
    Ok(())
}

/// The cycle a day is in, added if it is outside the usual range.
fn cycle_for(conn: &Connection, day: &str) -> Result<i64> {
    let (start, end) = hours::cycle_of(day).ok_or(rusqlite::Error::InvalidQuery)?;
    conn.execute("INSERT OR IGNORE INTO pay_cycles (start_date, end_date) VALUES (?1, ?2)", params![start, end])?;
    conn.query_row("SELECT id FROM pay_cycles WHERE start_date = ?1", [start], |row| row.get(0))
}

fn cycles(conn: &Connection) -> Result<Vec<CycleRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, start_date, end_date, rate_cents, local_rate, date_paid FROM pay_cycles ORDER BY start_date",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(CycleRow {
            id: row.get(0)?,
            start: row.get(1)?,
            end: row.get(2)?,
            rate_cents: row.get(3)?,
            local_rate: row.get(4)?,
            date_paid: row.get(5)?,
        })
    })?;
    rows.collect()
}

fn entries(conn: &Connection, cycle: Option<i64>) -> Result<Vec<EntryRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, cycle_id, date, task_type, minutes, notes FROM time_entries
         WHERE ?1 IS NULL OR cycle_id = ?1 ORDER BY date, id",
    )?;
    let rows = stmt.query_map([cycle], |row| {
        Ok(EntryRow {
            id: row.get(0)?,
            cycle_id: row.get(1)?,
            date: row.get(2)?,
            task_type: row.get(3)?,
            minutes: row.get(4)?,
            notes: row.get(5)?,
        })
    })?;
    rows.collect()
}

fn received(conn: &Connection, cycle: Option<i64>) -> Result<Vec<ReceivedRow>> {
    let mut stmt =
        conn.prepare("SELECT cycle_id, task_type, received_cents FROM invoice_lines WHERE ?1 IS NULL OR cycle_id = ?1")?;
    let rows = stmt.query_map([cycle], |row| Ok(ReceivedRow { cycle_id: row.get(0)?, task_type: row.get(1)?, cents: row.get(2)? }))?;
    rows.collect()
}

fn target_minutes(conn: &Connection) -> Result<i64> {
    Ok(settings::get(conn, TARGET_KEY)?.and_then(|v| v.parse().ok()).unwrap_or(DEFAULT_TARGET))
}

pub fn report_on(conn: &Connection, today: &str) -> Result<Report> {
    keep_cycles(conn, today)?;
    Ok(hours::report(&cycles(conn)?, &entries(conn, None)?, &received(conn, None)?, today, target_minutes(conn)?))
}

/// One cycle's entries and task lines, with the rates it uses.
pub fn detail_of(conn: &Connection, id: i64) -> Result<Option<CycleDetail>> {
    let all = cycles(conn)?;
    let Some(at) = all.iter().position(|c| c.id == id) else { return Ok(None) };
    let rates = hours::rates_in_use(&all).swap_remove(at);
    Ok(Some(hours::cycle_detail(&entries(conn, Some(id))?, &received(conn, Some(id))?, &rates)))
}

// --- Checking what the screen sends -------------------------------------------------

fn check_day(day: &str) -> std::result::Result<String, String> {
    hours::parse_day(day.trim()).map(hours::day_text).ok_or_else(|| "That date isn't valid.".into())
}

fn check_optional_day(day: Option<String>) -> std::result::Result<Option<String>, String> {
    day.filter(|d| !d.trim().is_empty()).map(|d| check_day(&d)).transpose()
}

fn check_task_type(task_type: &str) -> std::result::Result<String, String> {
    hours::TASK_TYPES
        .iter()
        .find(|t| **t == task_type)
        .map(|t| t.to_string())
        .ok_or_else(|| "That task type isn't valid.".into())
}

fn check_money(amount: Option<String>) -> std::result::Result<Option<i64>, String> {
    amount.filter(|a| !a.trim().is_empty()).map(|a| hours::parse_dollars(&a)).transpose()
}

fn check_local_rate(rate: Option<String>) -> std::result::Result<Option<f64>, String> {
    let Some(rate) = rate.filter(|r| !r.trim().is_empty()) else { return Ok(None) };
    match rate.trim().replace(',', "").parse::<f64>() {
        Ok(r) if r > 0.0 && r.is_finite() => Ok(Some(r)),
        _ => Err("Write the local rate as a number above 0, for example 56.25.".into()),
    }
}

fn found(changed: usize) -> std::result::Result<(), String> {
    if changed == 1 { Ok(()) } else { Err("It no longer exists.".into()) }
}

/// Runs a database step and turns its error into text.
fn run<T>(app: &AppHandle, step: impl FnOnce(&Connection) -> Result<T>) -> std::result::Result<T, String> {
    with_db(app, step)
}

// --- Commands -----------------------------------------------------------------------

#[derive(Serialize)]
pub struct Page {
    #[serde(flatten)]
    report: Report,
    /// What local amounts are called, like "PHP". Empty means "local".
    local_name: String,
    /// The two currencies picked for today's rate.
    fx_from: String,
    fx_to: String,
}

#[tauri::command]
pub fn hours_report(app: AppHandle) -> std::result::Result<Page, String> {
    run(&app, |conn| {
        let report = report_on(conn, &today(conn)?)?;
        let local_name = settings::get(conn, LOCAL_NAME_KEY)?.unwrap_or_default();
        // Until a pair is picked: dollars to the local currency, if its name is a currency code.
        let fallback = crate::exchange::check_code(&local_name).unwrap_or_else(|_| "EUR".into());
        let fx_from = settings::get(conn, crate::exchange::FROM_KEY)?.unwrap_or_else(|| "USD".into());
        let fx_to = settings::get(conn, crate::exchange::TO_KEY)?.unwrap_or(fallback);
        Ok(Page { report, local_name, fx_from, fx_to })
    })
}

#[tauri::command]
pub fn hours_cycle(app: AppHandle, id: i64) -> std::result::Result<CycleDetail, String> {
    run(&app, |conn| detail_of(conn, id))?.ok_or_else(|| "That cycle no longer exists.".into())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDetails {
    date: String,
    task_type: String,
    /// h:mm
    duration: String,
    #[serde(default)]
    notes: String,
}

struct CheckedEntry {
    date: String,
    task_type: String,
    minutes: i64,
    notes: String,
}

fn check_entry(details: EntryDetails) -> std::result::Result<CheckedEntry, String> {
    Ok(CheckedEntry {
        date: check_day(&details.date)?,
        task_type: check_task_type(&details.task_type)?,
        minutes: hours::parse_duration(&details.duration)?,
        notes: details.notes.trim().to_string(),
    })
}

fn add_entry(conn: &Connection, e: &CheckedEntry) -> Result<i64> {
    let cycle = cycle_for(conn, &e.date)?;
    conn.execute(
        "INSERT INTO time_entries (cycle_id, date, task_type, minutes, notes) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![cycle, e.date, e.task_type, e.minutes, e.notes],
    )?;
    Ok(cycle)
}

/// Saves an entry and returns the id of the cycle it went into.
#[tauri::command]
pub fn add_time_entry(app: AppHandle, details: EntryDetails) -> std::result::Result<i64, String> {
    let entry = check_entry(details)?;
    run(&app, |conn| add_entry(conn, &entry))
}

#[tauri::command]
pub fn update_time_entry(app: AppHandle, id: i64, details: EntryDetails) -> std::result::Result<i64, String> {
    let e = check_entry(details)?;
    let (changed, cycle) = run(&app, |conn| {
        let cycle = cycle_for(conn, &e.date)?;
        let changed = conn.execute(
            "UPDATE time_entries SET cycle_id = ?2, date = ?3, task_type = ?4, minutes = ?5, notes = ?6 WHERE id = ?1",
            params![id, cycle, e.date, e.task_type, e.minutes, e.notes],
        )?;
        Ok((changed, cycle))
    })?;
    found(changed).map(|_| cycle)
}

#[tauri::command]
pub fn delete_time_entry(app: AppHandle, id: i64) -> std::result::Result<(), String> {
    found(run(&app, |conn| conn.execute("DELETE FROM time_entries WHERE id = ?1", [id]))?)
}

/// Sets or clears a cycle's own rates. A cleared rate is inherited again. Setting a new
/// value adds a line to the rate change log.
pub fn set_rates(conn: &Connection, id: i64, rate: Option<i64>, local: Option<f64>) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let before: Option<(String, Option<i64>, Option<f64>)> = tx
        .query_row("SELECT start_date, rate_cents, local_rate FROM pay_cycles WHERE id = ?1", [id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .optional()?;
    let Some((start, old_rate, old_local)) = before else { return Ok(false) };
    tx.execute("UPDATE pay_cycles SET rate_cents = ?2, local_rate = ?3 WHERE id = ?1", params![id, rate, local])?;
    let new_rate = rate.filter(|r| Some(*r) != old_rate);
    let new_local = local.filter(|l| Some(*l) != old_local);
    if new_rate.is_some() || new_local.is_some() {
        tx.execute(
            "INSERT INTO rate_changes (effective_date, rate_cents, local_rate) VALUES (?1, ?2, ?3)",
            params![start, new_rate, new_local],
        )?;
    }
    tx.commit()?;
    Ok(true)
}

#[tauri::command]
pub fn set_cycle_rates(app: AppHandle, id: i64, rate: Option<String>, local_rate: Option<String>) -> std::result::Result<(), String> {
    let rate = check_money(rate)?;
    let local = check_local_rate(local_rate)?;
    if run(&app, |conn| set_rates(conn, id, rate, local))? { Ok(()) } else { Err("That cycle no longer exists.".into()) }
}

#[tauri::command]
pub fn set_cycle_paid_date(app: AppHandle, id: i64, day: Option<String>) -> std::result::Result<(), String> {
    let day = check_optional_day(day)?;
    found(run(&app, |conn| conn.execute("UPDATE pay_cycles SET date_paid = ?2 WHERE id = ?1", params![id, day]))?)
}

/// Saves what was paid for one task type in one cycle, or clears it when empty.
#[tauri::command]
pub fn set_received(app: AppHandle, cycle_id: i64, task_type: String, amount: Option<String>) -> std::result::Result<(), String> {
    let task_type = check_task_type(&task_type)?;
    let amount = check_money(amount)?;
    run(&app, |conn| match amount {
        Some(cents) => conn.execute(
            "INSERT INTO invoice_lines (cycle_id, task_type, received_cents) VALUES (?1, ?2, ?3)
             ON CONFLICT (cycle_id, task_type) DO UPDATE SET received_cents = excluded.received_cents",
            params![cycle_id, task_type, cents],
        ),
        None => conn.execute("DELETE FROM invoice_lines WHERE cycle_id = ?1 AND task_type = ?2", params![cycle_id, task_type]),
    })
    .map(|_| ())
}

#[tauri::command]
pub fn set_weekly_target(app: AppHandle, hours: String) -> std::result::Result<(), String> {
    let minutes = match hours.trim().parse::<f64>() {
        Ok(h) if h > 0.0 && h <= 168.0 => (h * 60.0).round() as i64,
        _ => return Err("The weekly target must be a number of hours between 0 and 168.".into()),
    };
    run(&app, |conn| settings::set(conn, TARGET_KEY, Some(&minutes.to_string())))
}

#[tauri::command]
pub fn set_local_name(app: AppHandle, name: String) -> std::result::Result<(), String> {
    let name: String = name.trim().chars().take(12).collect();
    run(&app, |conn| settings::set(conn, LOCAL_NAME_KEY, Some(&name).filter(|n| !n.is_empty()).map(|n| n.as_str())))
}

// --- Rate change log ----------------------------------------------------------------

#[derive(Serialize)]
pub struct RateChange {
    id: i64,
    effective_date: String,
    rate_cents: Option<i64>,
    local_rate: Option<f64>,
    notes: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateChangeDetails {
    effective_date: String,
    rate: Option<String>,
    local_rate: Option<String>,
    #[serde(default)]
    notes: String,
}

fn check_rate_change(d: RateChangeDetails) -> std::result::Result<(String, Option<i64>, Option<f64>, String), String> {
    Ok((check_day(&d.effective_date)?, check_money(d.rate)?, check_local_rate(d.local_rate)?, d.notes.trim().to_string()))
}

#[tauri::command]
pub fn list_rate_changes(app: AppHandle) -> std::result::Result<Vec<RateChange>, String> {
    run(&app, |conn| {
        let mut stmt = conn.prepare(
            "SELECT id, effective_date, rate_cents, local_rate, notes FROM rate_changes ORDER BY effective_date DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RateChange {
                id: row.get(0)?,
                effective_date: row.get(1)?,
                rate_cents: row.get(2)?,
                local_rate: row.get(3)?,
                notes: row.get(4)?,
            })
        })?;
        rows.collect()
    })
}

#[tauri::command]
pub fn add_rate_change(app: AppHandle, details: RateChangeDetails) -> std::result::Result<(), String> {
    let (day, rate, local, notes) = check_rate_change(details)?;
    run(&app, |conn| {
        conn.execute(
            "INSERT INTO rate_changes (effective_date, rate_cents, local_rate, notes) VALUES (?1, ?2, ?3, ?4)",
            params![day, rate, local, notes],
        )
    })
    .map(|_| ())
}

#[tauri::command]
pub fn update_rate_change(app: AppHandle, id: i64, details: RateChangeDetails) -> std::result::Result<(), String> {
    let (day, rate, local, notes) = check_rate_change(details)?;
    found(run(&app, |conn| {
        conn.execute(
            "UPDATE rate_changes SET effective_date = ?2, rate_cents = ?3, local_rate = ?4, notes = ?5 WHERE id = ?1",
            params![id, day, rate, local, notes],
        )
    })?)
}

#[tauri::command]
pub fn delete_rate_change(app: AppHandle, id: i64) -> std::result::Result<(), String> {
    found(run(&app, |conn| conn.execute("DELETE FROM rate_changes WHERE id = ?1", [id]))?)
}

// --- Payment issue log --------------------------------------------------------------

pub const ISSUE_STATUSES: [&str; 3] = ["Open", "In progress", "Resolved"];

#[derive(Serialize)]
pub struct Issue {
    id: i64,
    cycle_id: Option<i64>,
    date_noticed: String,
    issue_type: String,
    amount_cents: Option<i64>,
    status: String,
    resolution_notes: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetails {
    cycle_id: Option<i64>,
    date_noticed: String,
    issue_type: String,
    amount: Option<String>,
    status: String,
    #[serde(default)]
    resolution_notes: String,
}

type CheckedIssue = (Option<i64>, String, String, Option<i64>, String, String);

fn check_issue(d: IssueDetails) -> std::result::Result<CheckedIssue, String> {
    let issue_type = match d.issue_type.trim() {
        "" => return Err("Say what kind of issue it is.".into()),
        t => t.to_string(),
    };
    if !ISSUE_STATUSES.contains(&d.status.as_str()) {
        return Err("That status isn't valid.".into());
    }
    Ok((d.cycle_id, check_day(&d.date_noticed)?, issue_type, check_money(d.amount)?, d.status, d.resolution_notes.trim().into()))
}

#[tauri::command]
pub fn list_pay_issues(app: AppHandle) -> std::result::Result<Vec<Issue>, String> {
    run(&app, |conn| {
        let mut stmt = conn.prepare(
            "SELECT id, cycle_id, date_noticed, issue_type, amount_cents, status, resolution_notes
             FROM pay_issues ORDER BY status = 'Resolved', date_noticed DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Issue {
                id: row.get(0)?,
                cycle_id: row.get(1)?,
                date_noticed: row.get(2)?,
                issue_type: row.get(3)?,
                amount_cents: row.get(4)?,
                status: row.get(5)?,
                resolution_notes: row.get(6)?,
            })
        })?;
        rows.collect()
    })
}

#[tauri::command]
pub fn add_pay_issue(app: AppHandle, details: IssueDetails) -> std::result::Result<(), String> {
    let (cycle, day, kind, amount, status, notes) = check_issue(details)?;
    run(&app, |conn| {
        conn.execute(
            "INSERT INTO pay_issues (cycle_id, date_noticed, issue_type, amount_cents, status, resolution_notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![cycle, day, kind, amount, status, notes],
        )
    })
    .map(|_| ())
}

#[tauri::command]
pub fn update_pay_issue(app: AppHandle, id: i64, details: IssueDetails) -> std::result::Result<(), String> {
    let (cycle, day, kind, amount, status, notes) = check_issue(details)?;
    found(run(&app, |conn| {
        conn.execute(
            "UPDATE pay_issues SET cycle_id = ?2, date_noticed = ?3, issue_type = ?4, amount_cents = ?5,
                 status = ?6, resolution_notes = ?7 WHERE id = ?1",
            params![id, cycle, day, kind, amount, status, notes],
        )
    })?)
}

#[tauri::command]
pub fn delete_pay_issue(app: AppHandle, id: i64) -> std::result::Result<(), String> {
    found(run(&app, |conn| conn.execute("DELETE FROM pay_issues WHERE id = ?1", [id]))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn
    }

    fn entry(date: &str, task: &str, minutes: i64) -> CheckedEntry {
        CheckedEntry { date: date.into(), task_type: task.into(), minutes, notes: String::new() }
    }

    #[test]
    fn cycles_are_kept_and_entries_find_their_own() {
        let conn = test_db();
        keep_cycles(&conn, "2026-12-04").unwrap();
        keep_cycles(&conn, "2026-12-04").unwrap();
        let count = |c: &Connection| c.query_row("SELECT count(*) FROM pay_cycles", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count(&conn), 59);
        let cycle = add_entry(&conn, &entry("2026-12-05", "Messaging Shift", 150)).unwrap();
        let start: String = conn.query_row("SELECT start_date FROM pay_cycles WHERE id = ?1", [cycle], |r| r.get(0)).unwrap();
        assert_eq!(start, "2026-11-24");
        // A day before the first cycle gets a cycle of its own.
        add_entry(&conn, &entry("2026-06-30", "Orientation", 60)).unwrap();
        assert_eq!(count(&conn), 60);
        let report = report_on(&conn, "2026-12-04").unwrap();
        assert_eq!(report.cycles[0].start, "2026-06-24");
        assert_eq!(report.totals.hours, 3.5);
        assert!(report.cycles.iter().find(|c| c.start == "2026-11-24").unwrap().current);
    }

    #[test]
    fn setting_a_rate_carries_it_forward_and_logs_it() {
        let conn = test_db();
        keep_cycles(&conn, "2026-12-04").unwrap();
        let id_of = |start: &str| conn.query_row("SELECT id FROM pay_cycles WHERE start_date = ?1", [start], |r| r.get::<_, i64>(0)).unwrap();
        assert!(set_rates(&conn, id_of("2026-07-09"), Some(1500), Some(56.0)).unwrap());
        assert!(set_rates(&conn, id_of("2026-09-09"), Some(1600), None).unwrap());
        // Saving the same values again adds nothing to the log.
        assert!(set_rates(&conn, id_of("2026-09-09"), Some(1600), None).unwrap());
        add_entry(&conn, &entry("2026-08-10", "Meetings", 60)).unwrap();
        add_entry(&conn, &entry("2026-12-10", "Meetings", 60)).unwrap();
        let report = report_on(&conn, "2026-12-04").unwrap();
        let at = |start: &str| report.cycles.iter().find(|c| c.start == start).unwrap();
        assert_eq!((at("2026-08-09").expected_cents, at("2026-08-09").expected_local), (1500, Some(840.0)));
        assert_eq!((at("2026-12-09").expected_cents, at("2026-12-09").rates.rate_set_here), (1600, false));
        assert_eq!(at("2026-12-09").rates.local_rate, Some(56.0));
        let logged: i64 = conn.query_row("SELECT count(*) FROM rate_changes", [], |r| r.get(0)).unwrap();
        assert_eq!(logged, 2);
        let detail = detail_of(&conn, id_of("2026-12-09")).unwrap().unwrap();
        assert_eq!(detail.entries[0].expected_cents, 1600);
        assert!(!set_rates(&conn, 9999, Some(1), None).unwrap());
    }
}
