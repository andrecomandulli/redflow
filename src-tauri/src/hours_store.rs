//! Saves and loads hours, payments and the two logs, and the commands the Hours page calls.
//! The sums themselves are in hours.rs.

use crate::hours::{self, CycleDetail, CycleRow, EntryRow, ReceivedRow, Report};
use crate::account::{self, Account};
use crate::{cloud, settings, task_types, with_db};
use serde_json::json;
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

const TARGET_KEY: &str = "hours_weekly_target_minutes";
const LOCAL_NAME_KEY: &str = "hours_local_name";
const DEFAULT_TARGET: i64 = 35 * 60;

/// What the Hours page reads, when kept online.
const HOURS_TABLES: [&str; 5] = ["pay_cycles", "time_entries", "invoice_lines", "task_types", "settings"];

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
    Ok(hours::report(&cycles(conn)?, &entries(conn, None)?, &received(conn, None)?, today, target_minutes(conn)?, &task_types::active(conn)?))
}

/// One cycle's entries and task lines, with the rates it uses.
pub fn detail_of(conn: &Connection, id: i64) -> Result<Option<CycleDetail>> {
    let all = cycles(conn)?;
    let Some(at) = all.iter().position(|c| c.id == id) else { return Ok(None) };
    let rates = hours::rates_in_use(&all).swap_remove(at);
    Ok(Some(hours::cycle_detail(&entries(conn, Some(id))?, &received(conn, Some(id))?, &rates, &task_types::active(conn)?)))
}

// --- Checking what the screen sends -------------------------------------------------

fn check_day(day: &str) -> std::result::Result<String, String> {
    hours::parse_day(day.trim()).map(hours::day_text).ok_or_else(|| "That date isn't valid.".into())
}

fn check_optional_day(day: Option<String>) -> std::result::Result<Option<String>, String> {
    day.filter(|d| !d.trim().is_empty()).map(|d| check_day(&d)).transpose()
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

fn page(conn: &Connection, today: &str) -> Result<Page> {
    let report = report_on(conn, today)?;
    let local_name = settings::get(conn, LOCAL_NAME_KEY)?.unwrap_or_default();
    // Until a pair is picked: dollars to the local currency, if its name is a currency code.
    let fallback = crate::exchange::check_code(&local_name).unwrap_or_else(|_| "EUR".into());
    let fx_from = settings::get(conn, crate::exchange::FROM_KEY)?.unwrap_or_else(|| "USD".into());
    let fx_to = settings::get(conn, crate::exchange::TO_KEY)?.unwrap_or(fallback);
    Ok(Page { report, local_name, fx_from, fx_to })
}

/// A copy of the hours kept online, with this year's and next year's cycles added first.
fn online_hours(online: &Account, today: &str) -> std::result::Result<Connection, String> {
    cloud::call::<()>(online, "cycles_keep", json!({ "p_cycles": hours::cycles_to_keep(today) }))?;
    cloud::snapshot(online, &HOURS_TABLES)
}

#[tauri::command]
pub async fn hours_report(app: AppHandle) -> std::result::Result<Page, String> {
    if account::ENABLED {
        let today = crate::today(&app)?;
        return cloud::run(&app, move |online| page(&online_hours(online, &today)?, &today).map_err(|e| e.to_string())).await;
    }
    run(&app, |conn| page(conn, &today(conn)?))
}

#[tauri::command]
pub async fn hours_cycle(app: AppHandle, id: i64) -> std::result::Result<CycleDetail, String> {
    let found = if account::ENABLED {
        let today = crate::today(&app)?;
        cloud::run(&app, move |online| detail_of(&online_hours(online, &today)?, id).map_err(|e| e.to_string())).await?
    } else {
        run(&app, |conn| detail_of(conn, id))?
    };
    found.ok_or_else(|| "That cycle no longer exists.".into())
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

/// Checks an entry against the task types in `conn`.
fn check_entry(conn: &Connection, details: EntryDetails) -> std::result::Result<CheckedEntry, String> {
    Ok(CheckedEntry {
        date: check_day(&details.date)?,
        task_type: task_types::check(conn, &details.task_type).map_err(|e| e.to_string())??,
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

/// Adds (no id) or changes an entry online, and returns the id of the cycle it went into.
async fn save_online(app: &AppHandle, id: Option<i64>, details: EntryDetails) -> std::result::Result<i64, String> {
    cloud::run(app, move |online| {
        let e = check_entry(&cloud::snapshot(online, &["task_types"])?, details)?;
        let (start, end) = hours::cycle_of(&e.date).ok_or("That date isn't valid.")?;
        let args = json!({
            "p_id": id, "p_start": start, "p_end": end, "p_date": e.date,
            "p_type": e.task_type, "p_minutes": e.minutes, "p_notes": e.notes,
        });
        cloud::call(online, "entry_save", args)
    })
    .await
}

/// Saves an entry and returns the id of the cycle it went into.
#[tauri::command]
pub async fn add_time_entry(app: AppHandle, details: EntryDetails) -> std::result::Result<i64, String> {
    if account::ENABLED {
        return save_online(&app, None, details).await;
    }
    let entry = crate::local(&app, |conn| check_entry(conn, details))?;
    run(&app, |conn| add_entry(conn, &entry))
}

#[tauri::command]
pub async fn update_time_entry(app: AppHandle, id: i64, details: EntryDetails) -> std::result::Result<i64, String> {
    if account::ENABLED {
        return save_online(&app, Some(id), details).await;
    }
    let e = crate::local(&app, |conn| check_entry(conn, details))?;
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
pub async fn delete_time_entry(app: AppHandle, id: i64) -> std::result::Result<(), String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::remove(online, "time_entries", id)).await;
    }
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
pub async fn set_cycle_rates(app: AppHandle, id: i64, rate: Option<String>, local_rate: Option<String>) -> std::result::Result<(), String> {
    let rate = check_money(rate)?;
    let local = check_local_rate(local_rate)?;
    let saved = if account::ENABLED {
        let args = json!({ "p_id": id, "p_rate": rate, "p_local": local });
        cloud::run(&app, move |online| cloud::call(online, "cycle_set_rates", args)).await?
    } else {
        run(&app, |conn| set_rates(conn, id, rate, local))?
    };
    if saved { Ok(()) } else { Err("That cycle no longer exists.".into()) }
}

#[tauri::command]
pub async fn set_cycle_paid_date(app: AppHandle, id: i64, day: Option<String>) -> std::result::Result<(), String> {
    let day = check_optional_day(day)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::change(online, "pay_cycles", id, json!({ "date_paid": day }))).await;
    }
    found(run(&app, |conn| conn.execute("UPDATE pay_cycles SET date_paid = ?2 WHERE id = ?1", params![id, day]))?)
}

/// Saves what was paid for one task type in one cycle, or clears it when empty.
#[tauri::command]
pub async fn set_received(app: AppHandle, cycle_id: i64, task_type: String, amount: Option<String>) -> std::result::Result<(), String> {
    let amount = check_money(amount)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| {
            let copy = cloud::snapshot(online, &["task_types"])?;
            let task_type = task_types::check(&copy, &task_type).map_err(|e| e.to_string())??;
            cloud::call(online, "received_set", json!({ "p_cycle_id": cycle_id, "p_type": task_type, "p_cents": amount }))
        })
        .await;
    }
    let task_type = run(&app, |conn| task_types::check(conn, &task_type))??;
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
pub async fn set_weekly_target(app: AppHandle, hours: String) -> std::result::Result<(), String> {
    let minutes = match hours.trim().parse::<f64>() {
        Ok(h) if h > 0.0 && h <= 168.0 => (h * 60.0).round() as i64,
        _ => return Err("The weekly target must be a number of hours between 0 and 168.".into()),
    };
    if account::ENABLED {
        let minutes = minutes.to_string();
        return cloud::run(&app, move |online| cloud::set_settings(online, &[(TARGET_KEY, Some(&minutes))])).await;
    }
    run(&app, |conn| settings::set(conn, TARGET_KEY, Some(&minutes.to_string())))
}

#[tauri::command]
pub async fn set_local_name(app: AppHandle, name: String) -> std::result::Result<(), String> {
    let name: String = name.trim().chars().take(12).collect();
    if account::ENABLED {
        return cloud::run(&app, move |online| {
            cloud::set_settings(online, &[(LOCAL_NAME_KEY, Some(name.as_str()).filter(|n| !n.is_empty()))])
        })
        .await;
    }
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

fn rate_changes(conn: &Connection) -> Result<Vec<RateChange>> {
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
}

#[tauri::command]
pub async fn list_rate_changes(app: AppHandle) -> std::result::Result<Vec<RateChange>, String> {
    if account::ENABLED {
        return cloud::run(&app, |online| rate_changes(&cloud::snapshot(online, &["rate_changes"])?).map_err(|e| e.to_string())).await;
    }
    run(&app, rate_changes)
}

fn rate_change_row(day: String, rate: Option<i64>, local: Option<f64>, notes: String) -> serde_json::Value {
    json!({ "effective_date": day, "rate_cents": rate, "local_rate": local, "notes": notes })
}

#[tauri::command]
pub async fn add_rate_change(app: AppHandle, details: RateChangeDetails) -> std::result::Result<(), String> {
    let (day, rate, local, notes) = check_rate_change(details)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::insert(online, "rate_changes", rate_change_row(day, rate, local, notes))).await;
    }
    run(&app, |conn| {
        conn.execute(
            "INSERT INTO rate_changes (effective_date, rate_cents, local_rate, notes) VALUES (?1, ?2, ?3, ?4)",
            params![day, rate, local, notes],
        )
    })
    .map(|_| ())
}

#[tauri::command]
pub async fn update_rate_change(app: AppHandle, id: i64, details: RateChangeDetails) -> std::result::Result<(), String> {
    let (day, rate, local, notes) = check_rate_change(details)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::change(online, "rate_changes", id, rate_change_row(day, rate, local, notes))).await;
    }
    found(run(&app, |conn| {
        conn.execute(
            "UPDATE rate_changes SET effective_date = ?2, rate_cents = ?3, local_rate = ?4, notes = ?5 WHERE id = ?1",
            params![id, day, rate, local, notes],
        )
    })?)
}

#[tauri::command]
pub async fn delete_rate_change(app: AppHandle, id: i64) -> std::result::Result<(), String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::remove(online, "rate_changes", id)).await;
    }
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

fn pay_issues(conn: &Connection) -> Result<Vec<Issue>> {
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
}

#[tauri::command]
pub async fn list_pay_issues(app: AppHandle) -> std::result::Result<Vec<Issue>, String> {
    if account::ENABLED {
        return cloud::run(&app, |online| pay_issues(&cloud::snapshot(online, &["pay_issues"])?).map_err(|e| e.to_string())).await;
    }
    run(&app, pay_issues)
}

fn issue_row((cycle, day, kind, amount, status, notes): CheckedIssue) -> serde_json::Value {
    json!({
        "cycle_id": cycle, "date_noticed": day, "issue_type": kind, "amount_cents": amount,
        "status": status, "resolution_notes": notes,
    })
}

#[tauri::command]
pub async fn add_pay_issue(app: AppHandle, details: IssueDetails) -> std::result::Result<(), String> {
    let checked = check_issue(details)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::insert(online, "pay_issues", issue_row(checked))).await;
    }
    let (cycle, day, kind, amount, status, notes) = checked;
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
pub async fn update_pay_issue(app: AppHandle, id: i64, details: IssueDetails) -> std::result::Result<(), String> {
    let checked = check_issue(details)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::change(online, "pay_issues", id, issue_row(checked))).await;
    }
    let (cycle, day, kind, amount, status, notes) = checked;
    found(run(&app, |conn| {
        conn.execute(
            "UPDATE pay_issues SET cycle_id = ?2, date_noticed = ?3, issue_type = ?4, amount_cents = ?5,
                 status = ?6, resolution_notes = ?7 WHERE id = ?1",
            params![id, cycle, day, kind, amount, status, notes],
        )
    })?)
}

#[tauri::command]
pub async fn delete_pay_issue(app: AppHandle, id: i64) -> std::result::Result<(), String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::remove(online, "pay_issues", id)).await;
    }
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
