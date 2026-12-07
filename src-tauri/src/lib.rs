// The sticky-window and tray helpers are PC-only, so a phone build leaves them unused.
#![cfg_attr(mobile, allow(dead_code))]

mod account;
mod backup;
mod calendar;
mod cloud;
mod db;
mod drive;
#[cfg(windows)]
mod emoji;
mod exchange;
mod expander;
mod export;
mod google;
mod google_commands;
mod hours;
mod hours_store;
mod moving;
mod online_backup;
#[cfg(windows)]
mod question;
mod notes;
#[cfg(mobile)]
mod phone;
#[cfg(desktop)]
mod quick_add;
#[cfg(mobile)]
use phone::quick_add;
mod reminders;
mod secrets;
mod settings;
mod shift_timer;
#[cfg(desktop)]
mod sticky;
#[cfg(mobile)]
use phone::sticky;
mod task_types;
mod templates;
#[cfg(desktop)]
mod tray;
#[cfg(windows)]
mod typing;
#[cfg(mobile)]
use phone::tray;
#[cfg(desktop)]
mod updates;
#[cfg(mobile)]
use phone::updates;

use db::TaskDetails;
use notes::{Note, NoteDetails};
use rusqlite::Connection;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

struct Db(Mutex<Connection>);

/// The folder that holds the backups.
struct Backups(PathBuf);

/// How the copies to the second backup folder went.
#[derive(Default, Clone, serde::Serialize)]
struct ExtraCopies {
    /// The folder the user picked, if any.
    folder: Option<String>,
    /// The folder inside it that holds the copies.
    copies_in: Option<String>,
    /// When the last check found every backup copied, as a local time.
    checked_at: Option<String>,
    /// Why the last copy failed, if it did.
    problem: Option<String>,
}

struct ExtraStatus(Mutex<ExtraCopies>);

/// How often reminders are looked for.
const REMINDER_CHECK: Duration = Duration::from_secs(30);

/// How often a running app checks whether today's daily copy exists.
const BACKUP_CHECK: Duration = Duration::from_secs(60 * 60);

/// Runs one database step. The lock is released before any window work, because
/// window events also use the database and would otherwise wait forever.
fn with_db<T>(
    app: &AppHandle,
    step: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    let db = app.state::<Db>();
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    step(&conn).map_err(|e| e.to_string())
}

fn clean_name(name: &str) -> Result<String, String> {
    match name.trim() {
        "" => Err("It needs a name.".into()),
        name => Ok(name.into()),
    }
}

fn check_details(conn: &Connection, mut task: TaskDetails) -> Result<TaskDetails, String> {
    task.title = clean_name(&task.title)?;
    if !(1..=3).contains(&task.priority) {
        return Err("That priority isn't valid.".into());
    }
    if let Some(day) = &task.due_date {
        if !db::is_valid_day(conn, day).map_err(|e| e.to_string())? {
            return Err("That due date isn't valid.".into());
        }
    }
    if let Some(repeat) = &task.repeat {
        if !db::REPEATS.contains(&repeat.as_str()) {
            return Err("That repeat isn't valid.".into());
        }
        // A daily or weekday task may have no date: it is then for every (week)day.
        if task.due_date.is_none() && !["daily", "weekdays"].contains(&repeat.as_str()) {
            return Err("A weekly or monthly task needs a due date.".into());
        }
        if let Some(until) = &task.repeat_until {
            if !db::is_valid_day(conn, until).map_err(|e| e.to_string())? {
                return Err("That end date isn't valid.".into());
            }
            if task.due_date.as_ref().is_some_and(|due| until < due) {
                return Err("The end date can't be before the due date.".into());
            }
        }
    } else {
        task.repeat_until = None;
    }
    // Only daily and weekday tasks rest in off season.
    task.seasonal &= task.repeat.as_deref().is_some_and(|r| ["daily", "weekdays"].contains(&r));
    Ok(task)
}

fn explain(error: rusqlite::Error) -> String {
    if db::is_duplicate(&error) {
        "A project with that name already exists.".into()
    } else {
        error.to_string()
    }
}

fn require_found(result: rusqlite::Result<bool>) -> Result<(), String> {
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err("It no longer exists.".into()),
        Err(e) => Err(explain(e)),
    }
}

/// Runs one step on the local file, for builds that don't use Redflow online yet.
pub(crate) fn local<T>(app: &AppHandle, step: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
    let db = app.state::<Db>();
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    step(&conn)
}

/// Today's date on this computer, as YYYY-MM-DD.
pub(crate) fn today(app: &AppHandle) -> Result<String, String> {
    with_db(app, |conn| conn.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0)))
}

fn task_args(details: &TaskDetails) -> serde_json::Value {
    json!({
        "p_title": details.title, "p_priority": details.priority, "p_due_date": details.due_date,
        "p_project_id": details.project_id, "p_repeat": details.repeat,
        "p_repeat_until": details.repeat_until, "p_seasonal": details.seasonal,
    })
}

// Task, checklist and project commands are async so the window never waits on the internet.
// They keep data online (account::ENABLED); unit tests check the local file's code.

#[tauri::command]
async fn list_tasks(app: AppHandle) -> Result<Vec<db::Task>, String> {
    let today = today(&app)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| {
            let zone = online.time_zone();
            cloud::call::<i64>(online, "reopen_daily", json!({ "p_today": today, "p_tz": zone }))?;
            cloud::call(online, "tasks_list", json!({ "p_tz": zone }))
        })
        .await;
    }
    local(&app, |conn| {
        db::reopen_daily(conn, &today).map_err(|e| e.to_string())?;
        db::list(conn).map_err(|e| e.to_string())
    })
}

#[tauri::command]
async fn add_task(app: AppHandle, details: TaskDetails) -> Result<(), String> {
    let details = local(&app, |conn| check_details(conn, details))?;
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::call(online, "task_add", task_args(&details))).await;
    }
    local(&app, |conn| db::add(conn, &details).map_err(|e| e.to_string()))
}

#[tauri::command]
async fn update_task(app: AppHandle, id: i64, details: TaskDetails) -> Result<(), String> {
    let details = local(&app, |conn| check_details(conn, details))?;
    if account::ENABLED {
        let mut args = task_args(&details);
        args["p_id"] = json!(id);
        return cloud::run(&app, move |online| cloud::call(online, "task_update", args)).await;
    }
    local(&app, |conn| require_found(db::update(conn, id, &details)))
}

#[tauri::command]
async fn set_task_done(app: AppHandle, id: i64, done: bool, due: Option<String>) -> Result<(), String> {
    if account::ENABLED {
        let args = json!({ "p_id": id, "p_done": done, "p_due": due, "p_today": today(&app)? });
        return cloud::run(&app, move |online| cloud::call(online, "task_set_done", args)).await;
    }
    local(&app, |conn| require_found(db::set_done(conn, id, done, due.as_deref())))
}

#[tauri::command]
async fn list_steps(app: AppHandle) -> Result<Vec<db::Step>, String> {
    if account::ENABLED {
        return cloud::run(&app, |online| {
            cloud::get(online, "task_steps?select=id,task_id,text,done&order=task_id,id")
        })
        .await;
    }
    local(&app, |conn| db::list_steps(conn).map_err(|e| e.to_string()))
}

#[tauri::command]
async fn add_step(app: AppHandle, task_id: i64, text: String) -> Result<(), String> {
    let text = match text.trim() {
        "" => return Err("A step needs some text.".into()),
        text => text.to_string(),
    };
    if account::ENABLED {
        let args = json!({ "p_task_id": task_id, "p_text": text });
        return cloud::run(&app, move |online| cloud::call(online, "step_add", args)).await;
    }
    local(&app, |conn| require_found(db::add_step(conn, task_id, &text)))
}

#[tauri::command]
async fn set_step_done(app: AppHandle, id: i64, done: bool) -> Result<(), String> {
    if account::ENABLED {
        let args = json!({ "p_id": id, "p_done": done });
        return cloud::run(&app, move |online| cloud::call(online, "step_set_done", args)).await;
    }
    local(&app, |conn| require_found(db::set_step_done(conn, id, done)))
}

#[tauri::command]
async fn delete_step(app: AppHandle, id: i64) -> Result<(), String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::call(online, "step_delete", json!({ "p_id": id }))).await;
    }
    local(&app, |conn| require_found(db::delete_step(conn, id)))
}

#[tauri::command]
async fn completed_per_day(app: AppHandle, from: String, to: String) -> Result<Vec<db::DayCount>, String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| {
            let args = json!({ "p_from": from, "p_to": to, "p_tz": online.time_zone() });
            cloud::call(online, "completed_per_day", args)
        })
        .await;
    }
    local(&app, |conn| db::completed_per_day(conn, &from, &to).map_err(|e| e.to_string()))
}

#[tauri::command]
async fn delete_task(app: AppHandle, id: i64) -> Result<(), String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::call(online, "task_delete", json!({ "p_id": id }))).await;
    }
    local(&app, |conn| require_found(db::delete(conn, id)))
}

#[tauri::command]
async fn list_projects(app: AppHandle) -> Result<Vec<db::Project>, String> {
    if account::ENABLED {
        return cloud::run(&app, |online| cloud::call(online, "projects_list", json!({}))).await;
    }
    local(&app, |conn| db::list_projects(conn).map_err(|e| e.to_string()))
}

#[tauri::command]
async fn add_project(app: AppHandle, name: String) -> Result<(), String> {
    let name = clean_name(&name)?;
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::call(online, "project_add", json!({ "p_name": name }))).await;
    }
    local(&app, |conn| db::add_project(conn, &name).map_err(explain))
}

#[tauri::command]
async fn rename_project(app: AppHandle, id: i64, name: String) -> Result<(), String> {
    let name = clean_name(&name)?;
    if account::ENABLED {
        let args = json!({ "p_id": id, "p_name": name });
        return cloud::run(&app, move |online| cloud::call(online, "project_rename", args)).await;
    }
    local(&app, |conn| require_found(db::rename_project(conn, id, &name)))
}

#[tauri::command]
async fn set_project_archived(app: AppHandle, id: i64, archived: bool) -> Result<(), String> {
    if account::ENABLED {
        let args = json!({ "p_id": id, "p_archived": archived });
        return cloud::run(&app, move |online| cloud::call(online, "project_set_archived", args)).await;
    }
    local(&app, |conn| require_found(db::set_project_archived(conn, id, archived)))
}

#[tauri::command]
async fn delete_project(app: AppHandle, id: i64) -> Result<(), String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::call(online, "project_delete", json!({ "p_id": id }))).await;
    }
    local(&app, |conn| require_found(db::delete_project(conn, id)))
}

fn online_notes(online: &account::Account, id: Option<i64>) -> Result<Vec<Note>, String> {
    cloud::call(online, "notes_list", json!({ "p_tz": online.time_zone(), "p_id": id }))
}

fn note_args(details: &NoteDetails) -> serde_json::Value {
    json!({
        "p_title": details.title, "p_body": details.body, "p_content": details.content,
        "p_project_id": details.project_id, "p_task_id": details.task_id,
    })
}

#[tauri::command]
async fn list_notes(app: AppHandle) -> Result<Vec<Note>, String> {
    if account::ENABLED {
        let mut notes = cloud::run(&app, |online| online_notes(online, None)).await?;
        local(&app, |conn| notes::add_windows(conn, &mut notes).map_err(|e| e.to_string()))?;
        return Ok(notes);
    }
    local(&app, |conn| notes::list(conn).map_err(|e| e.to_string()))
}

#[tauri::command]
async fn get_note(app: AppHandle, id: i64) -> Result<Note, String> {
    if account::ENABLED {
        let mut notes = cloud::run(&app, move |online| online_notes(online, Some(id))).await?;
        local(&app, |conn| notes::add_windows(conn, &mut notes).map_err(|e| e.to_string()))?;
        return notes.pop().ok_or("It no longer exists.".into());
    }
    local(&app, |conn| notes::get(conn, id).map_err(|e| e.to_string())?.ok_or("It no longer exists.".into()))
}

#[tauri::command]
async fn add_note(app: AppHandle, details: NoteDetails) -> Result<i64, String> {
    if account::ENABLED {
        return cloud::run(&app, move |online| cloud::call(online, "note_add", note_args(&details))).await;
    }
    local(&app, |conn| notes::add(conn, &details).map_err(|e| e.to_string()))
}

#[tauri::command]
async fn update_note(app: AppHandle, id: i64, details: NoteDetails) -> Result<(), String> {
    if account::ENABLED {
        let mut args = note_args(&details);
        args["p_id"] = json!(id);
        return cloud::run(&app, move |online| cloud::call(online, "note_update", args)).await;
    }
    local(&app, |conn| require_found(notes::update(conn, id, &details)))
}

#[tauri::command]
async fn delete_note(app: AppHandle, id: i64) -> Result<(), String> {
    if account::ENABLED {
        cloud::run(&app, move |online| cloud::call::<()>(online, "note_delete", json!({ "p_id": id }))).await?;
        return local(&app, |conn| notes::forget_window(conn, id).map_err(|e| e.to_string()));
    }
    local(&app, |conn| require_found(notes::delete(conn, id)))
}

#[tauri::command]
async fn update_note_text(app: AppHandle, id: i64, details: NoteDetails) -> Result<(), String> {
    if account::ENABLED {
        let args = json!({ "p_id": id, "p_title": details.title, "p_body": details.body, "p_content": details.content });
        return cloud::run(&app, move |online| cloud::call(online, "note_update_text", args)).await;
    }
    local(&app, |conn| require_found(notes::update_text(conn, id, &details)))
}

#[tauri::command]
async fn set_note_color(app: AppHandle, id: i64, color: String) -> Result<(), String> {
    if !notes::COLORS.contains(&color.as_str()) {
        return Err("That color isn't available.".into());
    }
    if account::ENABLED {
        let args = json!({ "p_id": id, "p_color": color });
        return cloud::run(&app, move |online| cloud::call(online, "note_set_color", args)).await;
    }
    local(&app, |conn| require_found(notes::set_color(conn, id, &color)))
}

#[tauri::command]
fn list_backups(backups: State<Backups>) -> Result<Vec<backup::Backup>, String> {
    backup::list(&backups.0)
}

#[tauri::command]
async fn back_up_now(app: AppHandle) -> Result<(), String> {
    let dir = app.state::<Backups>().0.clone();
    if account::ENABLED {
        cloud::run(&app, move |online| online_backup::make(online, &dir, "manual")).await?;
    } else {
        local(&app, |conn| backup::make(conn, &dir, "manual"))?;
    }
    copy_to_extra_folder(&app);
    Ok(())
}

/// Copies new backups to the second folder, if one is chosen, and records how it went.
fn copy_to_extra_folder(app: &AppHandle) -> ExtraCopies {
    let folder = with_db(app, |conn| settings::get(conn, backup::EXTRA_FOLDER_KEY)).unwrap_or(None);
    let mut status = extra_status_for(folder.clone());
    if let Some(folder) = folder {
        let extra = backup::extra_folder(std::path::Path::new(&folder));
        match backup::mirror(&app.state::<Backups>().0, &extra) {
            Ok(_) => {
                status.checked_at =
                    with_db(app, |conn| conn.query_row("SELECT datetime('now', 'localtime')", [], |r| r.get(0))).ok();
            }
            Err(e) => status.problem = Some(e),
        }
    }
    if let Ok(mut saved) = app.state::<ExtraStatus>().0.lock() {
        *saved = status.clone();
    }
    status
}

fn extra_status_for(folder: Option<String>) -> ExtraCopies {
    let copies_in =
        folder.as_ref().map(|f| backup::extra_folder(std::path::Path::new(f)).to_string_lossy().into_owned());
    ExtraCopies { folder, copies_in, ..Default::default() }
}

#[tauri::command]
fn extra_backup_status(app: AppHandle) -> Result<ExtraCopies, String> {
    let status = app.state::<ExtraStatus>().0.lock().map_err(|e| e.to_string())?.clone();
    let folder = with_db(&app, |conn| settings::get(conn, backup::EXTRA_FOLDER_KEY))?;
    // Before the first check since the app started, only the folder is known.
    Ok(if status.folder == folder { status } else { extra_status_for(folder) })
}

/// Asks for a folder. None when the user cancels.
#[cfg(desktop)]
pub(crate) fn pick_folder(app: &AppHandle, title: &str) -> Result<Option<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    match app.dialog().file().set_title(title).blocking_pick_folder() {
        Some(picked) => picked.into_path().map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// Phones have no folder picker; saving files is done on the PC.
#[cfg(mobile)]
pub(crate) fn pick_folder(_app: &AppHandle, _title: &str) -> Result<Option<PathBuf>, String> {
    Err(phone::PC_ONLY.into())
}

/// Asks for a folder, saves the choice and copies the backups there. None when the user cancels.
#[tauri::command]
async fn choose_extra_backup_folder(app: AppHandle) -> Result<Option<ExtraCopies>, String> {
    let Some(picked) = pick_folder(&app, "Choose a folder for a second copy of your backups")? else {
        return Ok(None);
    };
    let picked = picked.to_string_lossy().into_owned();
    with_db(&app, |conn| settings::set(conn, backup::EXTRA_FOLDER_KEY, Some(&picked)))?;
    Ok(Some(copy_to_extra_folder(&app)))
}

/// Makes the Google Drive folder the second backup folder.
#[tauri::command]
fn use_google_drive_for_backups(app: AppHandle) -> Result<ExtraCopies, String> {
    let folder = drive::folder().ok_or("Google Drive for desktop isn't running, or its folder can't be found.")?;
    let folder = folder.to_string_lossy().into_owned();
    with_db(&app, |conn| settings::set(conn, backup::EXTRA_FOLDER_KEY, Some(&folder)))?;
    Ok(copy_to_extra_folder(&app))
}

/// Stops copying to the second folder. The copies already there stay.
#[tauri::command]
fn stop_extra_backup_folder(app: AppHandle) -> Result<(), String> {
    with_db(&app, |conn| settings::set(conn, backup::EXTRA_FOLDER_KEY, None))?;
    *app.state::<ExtraStatus>().0.lock().map_err(|e| e.to_string())? = ExtraCopies::default();
    Ok(())
}

#[tauri::command]
fn open_extra_backup_folder(app: AppHandle) -> Result<(), String> {
    let folder = with_db(&app, |conn| settings::get(conn, backup::EXTRA_FOLDER_KEY))?.ok_or("No folder is chosen.")?;
    let extra = backup::extra_folder(std::path::Path::new(&folder));
    app.opener().open_path(extra.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Restores a backup, then restarts so every window shows the restored data.
#[tauri::command]
async fn restore_backup(app: AppHandle, name: String) -> Result<(), String> {
    if account::ENABLED {
        let dir = app.state::<Backups>().0.clone();
        let wanted = local(&app, |conn| online_backup::read(&backup::open(conn, &dir, &name)?))?;
        let same_notes = wanted.owner.is_some();
        let new_ids = cloud::run(&app, move |online| online_backup::restore(online, &dir, wanted)).await?;
        local(&app, |conn| online_backup::follow_windows(conn, &new_ids, same_notes))?;
        app.restart()
    }
    {
        let db = app.state::<Db>();
        let mut conn = db.0.lock().map_err(|e| e.to_string())?;
        backup::restore(&mut conn, &app.state::<Backups>().0, &name)?;
    }
    app.restart()
}

#[tauri::command]
fn open_backups_folder(app: AppHandle) -> Result<(), String> {
    let dir = app.state::<Backups>().0.clone();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Makes today's daily copy now, and checks again every hour while the app runs.
fn keep_daily_backups(app: AppHandle) {
    std::thread::spawn(move || loop {
        let dir = app.state::<Backups>().0.clone();
        let made = if account::ENABLED {
            // Once a day from the online data; nothing is fetched when today's copy is there.
            local(&app, |conn| backup::made_today(conn, &dir)).and_then(|done| {
                if done { Ok(None) } else { online_backup::make(&app.state::<account::Account>(), &dir, "daily") }
            })
        } else {
            local(&app, |conn| backup::make(conn, &dir, "daily"))
        };
        if let Err(e) = made {
            eprintln!("Daily backup failed: {e}");
        }
        // Also catches up after the second folder was away, such as a drive that was unplugged.
        copy_to_extra_folder(&app);
        std::thread::sleep(BACKUP_CHECK);
    });
}

fn notify(app: &AppHandle, reminder: &reminders::Reminder) -> Result<(), String> {
    app.notification().builder().title(&reminder.title).body(&reminder.body).show().map_err(|e| e.to_string())
}

/// Sends reminders while the app runs, also with the window closed.
fn send_reminders(app: AppHandle) {
    std::thread::spawn(move || loop {
        let due = with_db(&app, |conn| {
            let (local, utc): (String, String) = conn.query_row(
                "SELECT strftime('%Y-%m-%d %H:%M', 'now', 'localtime'), datetime('now')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            // Tasks kept online are read after the local file is let go.
            let mut due: Vec<_> = match account::ENABLED {
                true => Vec::new(),
                false => reminders::due_tasks_reminder(conn, &local)?.into_iter().collect(),
            };
            due.extend(reminders::due_event_reminders(conn, &utc)?);
            let day = match account::ENABLED {
                true => reminders::tasks_reminder_day(conn, &local)?,
                false => None,
            };
            Ok((due, day))
        })
        .and_then(|(mut due, day)| {
            if let Some(day) = day {
                due.extend(online_tasks_reminder(&app.state::<account::Account>(), &day)?);
                with_db(&app, |conn| reminders::mark_tasks_sent(conn, &day))?;
            }
            Ok(due)
        });
        match due {
            Ok(due) => {
                for reminder in &due {
                    if let Err(e) = notify(&app, reminder) {
                        eprintln!("Could not show a reminder: {e}");
                    }
                }
            }
            Err(e) => eprintln!("Could not check reminders: {e}"),
        }
        std::thread::sleep(REMINDER_CHECK);
    });
}

/// The daily task reminder from the tasks kept online.
fn online_tasks_reminder(online: &account::Account, day: &str) -> Result<Option<reminders::Reminder>, String> {
    let copy = cloud::snapshot(online, &["tasks", "settings"])?;
    reminders::tasks_reminder(&copy, day).map_err(|e| e.to_string())
}

#[tauri::command]
fn reminder_choices(db: State<Db>) -> Result<reminders::Choices, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    reminders::choices(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_reminder_choices(db: State<Db>, choices: reminders::Choices) -> Result<(), String> {
    if choices.task_time.as_deref().is_some_and(|t| !reminders::is_valid_time(t)) {
        return Err("That time isn't valid.".into());
    }
    if choices.event_minutes.is_some_and(|m| !reminders::EVENT_MINUTES.contains(&m)) {
        return Err("That number of minutes isn't available.".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    reminders::save_choices(&conn, &choices).map_err(|e| e.to_string())
}

/// Shows today's task reminder now, so the user can see what reminders look like.
#[tauri::command]
async fn test_reminder(app: AppHandle) -> Result<(), String> {
    let found = if account::ENABLED {
        let day = today(&app)?;
        cloud::run(&app, move |online| online_tasks_reminder(online, &day)).await?
    } else {
        with_db(&app, |conn| {
            let today: String = conn.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))?;
            reminders::tasks_reminder(conn, &today)
        })?
    };
    let reminder = found.unwrap_or(reminders::Reminder { title: "Redflow reminders are on".into(), body: "Nothing is due today.".into() });
    notify(&app, &reminder)
}

/// One day the phone wants the task reminder on, and when: an ISO time the phone worked out in its own time zone.
#[derive(serde::Deserialize)]
#[cfg_attr(desktop, allow(dead_code))]
struct ReminderTime {
    day: String,
    at: String,
}

/// The phone's own alarms for the daily task reminder, so it comes even while Redflow is closed (a phone
/// stops apps in the background). Replaces the ones set before; each says what is due that day, and a day
/// with nothing due gets none. The phone calls this again whenever tasks change. Returns how many were set.
#[cfg(mobile)]
#[tauri::command]
async fn schedule_phone_reminders(app: AppHandle, times: Vec<ReminderTime>) -> Result<usize, String> {
    let ids: Vec<i32> = (0..PHONE_REMINDERS).map(|i| PHONE_REMINDER_ID + i).collect();
    app.notification().cancel(ids).map_err(|e| e.to_string())?;
    let times: Vec<ReminderTime> = times.into_iter().take(PHONE_REMINDERS as usize).collect();
    let days: Vec<String> = times.iter().map(|t| t.day.clone()).collect();
    let found = if account::ENABLED {
        cloud::run(&app, move |online| {
            let copy = cloud::snapshot(online, &["tasks", "settings"])?;
            days.iter().map(|day| reminders::tasks_reminder(&copy, day)).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
        })
        .await?
    } else {
        with_db(&app, |conn| days.iter().map(|day| reminders::tasks_reminder(conn, day)).collect())?
    };
    let mut set = 0;
    for (i, (time, reminder)) in times.iter().zip(found).enumerate() {
        let Some(reminder) = reminder else { continue };
        let schedule = serde_json::from_value(json!({ "at": { "date": time.at, "allowWhileIdle": true } }))
            .map_err(|e| format!("That reminder time isn't valid. {e}"))?;
        app.notification()
            .builder()
            .id(PHONE_REMINDER_ID + i as i32)
            .title(&reminder.title)
            .body(&reminder.body)
            .schedule(schedule)
            .show()
            .map_err(|e| e.to_string())?;
        set += 1;
    }
    Ok(set)
}

/// A PC sends reminders itself while Redflow runs (send_reminders), so it sets no alarms.
#[cfg(desktop)]
#[tauri::command]
async fn schedule_phone_reminders(_times: Vec<ReminderTime>) -> Result<usize, String> {
    Ok(0)
}

/// The phone keeps a week of daily reminders ahead, under these notification ids.
#[cfg(mobile)]
const PHONE_REMINDER_ID: i32 = 7001;
#[cfg(mobile)]
const PHONE_REMINDERS: i32 = 7;
/// And up to this many reminders before calendar events, under these.
#[cfg(mobile)]
const PHONE_EVENT_REMINDER_ID: i32 = 7101;
#[cfg(mobile)]
const PHONE_EVENT_REMINDERS: i32 = 60;

/// One reminder before a calendar event, worked out by the phone (`src/phone/reminders.js`): when, as
/// an ISO time, and what it says.
#[derive(serde::Deserialize)]
#[cfg_attr(desktop, allow(dead_code))]
struct EventAlarm {
    at: String,
    title: String,
    body: String,
}

/// The phone's own alarms before calendar events. Replaces the ones set before. Returns how many were set.
#[cfg(mobile)]
#[tauri::command]
fn schedule_phone_event_reminders(app: AppHandle, alarms: Vec<EventAlarm>) -> Result<usize, String> {
    let ids: Vec<i32> = (0..PHONE_EVENT_REMINDERS).map(|i| PHONE_EVENT_REMINDER_ID + i).collect();
    app.notification().cancel(ids).map_err(|e| e.to_string())?;
    let alarms: Vec<EventAlarm> = alarms.into_iter().take(PHONE_EVENT_REMINDERS as usize).collect();
    for (i, alarm) in alarms.iter().enumerate() {
        let schedule = serde_json::from_value(json!({ "at": { "date": alarm.at, "allowWhileIdle": true } }))
            .map_err(|e| format!("That reminder time isn't valid. {e}"))?;
        app.notification()
            .builder()
            .id(PHONE_EVENT_REMINDER_ID + i as i32)
            .title(&alarm.title)
            .body(&alarm.body)
            .schedule(schedule)
            .show()
            .map_err(|e| e.to_string())?;
    }
    Ok(alarms.len())
}

/// A PC reminds of events itself while Redflow runs (send_reminders).
#[cfg(desktop)]
#[tauri::command]
fn schedule_phone_event_reminders(_alarms: Vec<EventAlarm>) -> Result<usize, String> {
    Ok(0)
}

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<Option<updates::Available>, String> {
    updates::check(&app).await
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    updates::install(&app).await
}

#[tauri::command]
fn quick_add_status(app: AppHandle) -> quick_add::Shortcut {
    quick_add::status(&app)
}

#[tauri::command]
async fn hide_quick_add(app: AppHandle) {
    quick_add::hide(&app)
}

/// Whether off season is on.
#[tauri::command]
async fn off_season(app: AppHandle) -> Result<bool, String> {
    if account::ENABLED {
        return cloud::run(&app, |online| cloud::call(online, "off_season_on", json!({}))).await;
    }
    with_db(&app, db::off_season)
}

/// The name the Dashboard greets you by, or "" when none is set.
#[tauri::command]
async fn your_name(app: AppHandle) -> Result<String, String> {
    if account::ENABLED {
        return cloud::run(&app, |online| {
            let rows: Vec<serde_json::Value> = cloud::get(online, "profiles?select=name")?;
            Ok(rows.first().and_then(|r| r["name"].as_str()).unwrap_or_default().to_string())
        })
        .await;
    }
    with_db(&app, db::your_name)
}

/// Saves the name to greet you by and returns it as saved.
#[tauri::command]
async fn set_your_name(app: AppHandle, name: String) -> Result<String, String> {
    if account::ENABLED {
        let name = db::check_your_name(&name)?;
        return cloud::run(&app, move |online| cloud::call(online, "profile_set_name", json!({ "p_name": name }))).await;
    }
    with_db(&app, |conn| db::set_your_name(conn, &name))?
}

/// Turns off season on or off, and tells every window.
#[tauri::command]
async fn set_off_season(app: AppHandle, on: bool) -> Result<(), String> {
    let today = today(&app)?;
    if account::ENABLED {
        let args = json!({ "p_on": on, "p_today": today });
        cloud::run(&app, move |online| cloud::call::<()>(online, "set_off_season", args)).await?;
    } else {
        with_db(&app, |conn| db::set_off_season(conn, on, &today))?;
    }
    tasks_changed(app)
}

/// Tells every window that the tasks changed, after one is added from quick add.
#[tauri::command]
fn tasks_changed(app: AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    app.emit("tasks-changed", ()).map_err(|e| e.to_string())
}

/// Tells every window that hours changed, after some are logged from quick add.
#[tauri::command]
fn hours_changed(app: AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    app.emit("hours-changed", ()).map_err(|e| e.to_string())
}

// These are async because creating a window in a normal command freezes on Windows.
#[tauri::command]
async fn open_sticky(app: AppHandle, id: i64) -> Result<(), String> {
    sticky::open(&app, id)
}

#[tauri::command]
async fn close_sticky(app: AppHandle, id: i64) -> Result<(), String> {
    sticky::close(&app, id)
}

#[tauri::command]
async fn set_sticky_on_top(app: AppHandle, id: i64, on_top: bool) -> Result<(), String> {
    sticky::set_on_top(&app, id, on_top)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Opening the app again shows the running copy instead of starting a second one.
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_window(app)))
        .plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(mobile)]
    let builder = builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(updates::plugin())
        .plugin(phone::google_calendar::plugin());
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            #[cfg(mobile)]
            secrets::set_folder(dir.join("sign-ins"));
            let conn = Connection::open(dir.join("tasks.db"))?;
            db::migrate(&conn)?;
            if account::ENABLED {
                conn.execute_batch(notes::WINDOWS_TABLE)?;
            }
            app.manage(Db(Mutex::new(conn)));
            app.manage(Backups(backup::folder(&dir)));
            app.manage(ExtraStatus(Mutex::new(ExtraCopies::default())));
            // A phone reads the same online data, which the PC already backs up every day.
            #[cfg(desktop)]
            keep_daily_backups(app.handle().clone());
            // A phone sets its own alarms instead (schedule_phone_reminders): this loop only runs while the app does.
            #[cfg(desktop)]
            send_reminders(app.handle().clone());
            app.manage(updates::Pending::default());
            app.manage(exchange::Rates::default());
            updates::keep_checking(app.handle().clone());
            app.manage(google::Google::new(&app.config().identifier));
            #[cfg(mobile)]
            app.state::<google::Google>().set_app(app.handle().clone());
            app.manage(account::Account::new(&app.config().identifier));
            #[cfg(mobile)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for link in event.urls() {
                        handle.state::<account::Account>().link_opened(link.as_str());
                    }
                });
            }
            tray::create(app)?;
            quick_add::create(app)?;
            #[cfg(windows)]
            templates::ready::start(app.handle().clone());
            sticky::restore(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                tray::hide_on_close(window, event);
            } else if window.label() == quick_add::LABEL {
                quick_add::on_window_event(window, event);
            } else {
                sticky::on_window_event(window, event);
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_tasks,
            add_task,
            update_task,
            set_task_done,
            delete_task,
            completed_per_day,
            list_steps,
            add_step,
            set_step_done,
            delete_step,
            list_projects,
            add_project,
            rename_project,
            delete_project,
            set_project_archived,
            list_notes,
            get_note,
            add_note,
            update_note,
            delete_note,
            update_note_text,
            set_note_color,
            open_sticky,
            close_sticky,
            set_sticky_on_top,
            list_backups,
            back_up_now,
            restore_backup,
            open_backups_folder,
            extra_backup_status,
            reminder_choices,
            save_reminder_choices,
            test_reminder,
            schedule_phone_reminders,
            schedule_phone_event_reminders,
            quick_add_status,
            quick_add::quick_add_place,
            quick_add::quick_add_opens,
            quick_add::set_quick_add_opens,
            quick_add::picker_templates,
            quick_add::use_template,
            quick_add::template_question,
            quick_add::answer_template_question,
            app_version,
            check_for_update,
            install_update,
            hide_quick_add,
            tasks_changed,
            hours_changed,
            choose_extra_backup_folder,
            stop_extra_backup_folder,
            open_extra_backup_folder,
            google_commands::google_status,
            google_commands::google_start_sign_in,
            google_commands::google_finish_sign_in,
            google_commands::google_cancel_sign_in,
            google_commands::google_disconnect,
            google_commands::google_sync,
            google_commands::set_calendar_shown,
            google_commands::add_event,
            google_commands::update_event,
            google_commands::delete_event,
            google_commands::respond_to_event,
            google_commands::google_phone_connect,
            moving::move_status,
            moving::move_data_online,
            moving::skip_move,
            hours_store::hours_report,
            hours_store::hours_cycle,
            hours_store::add_time_entry,
            hours_store::update_time_entry,
            hours_store::delete_time_entry,
            hours_store::set_cycle_rates,
            hours_store::set_cycle_paid_date,
            hours_store::set_received,
            hours_store::set_weekly_target,
            hours_store::set_local_name,
            hours_store::list_rate_changes,
            hours_store::add_rate_change,
            hours_store::update_rate_change,
            hours_store::delete_rate_change,
            hours_store::list_pay_issues,
            hours_store::add_pay_issue,
            hours_store::update_pay_issue,
            hours_store::delete_pay_issue,
            off_season,
            set_off_season,
            your_name,
            set_your_name,
            account::account_status,
            account::account_start_sign_in,
            account::account_finish_sign_in,
            account::account_cancel_sign_in,
            account::account_join,
            account::account_sign_out,
            account::account_test_sign_in,
            account::admin_members,
            account::admin_set_removed,
            account::admin_set_signup_code,
            task_types::list_task_types,
            task_types::add_task_type,
            task_types::rename_task_type,
            task_types::move_task_type,
            task_types::remove_task_type,
            task_types::show_task_type,
            templates::list_templates,
            templates::add_template,
            templates::update_template,
            templates::delete_template,
            templates::add_template_group,
            templates::rename_template_group,
            templates::delete_template_group,
            templates::read_template_file,
            templates::import_templates,
            templates::export_templates,
            templates::template_settings,
            templates::set_template_settings,
            templates::recent_apps,
            exchange::exchange_rate,
            exchange::set_exchange_pair,
            shift_timer::timer_status,
            shift_timer::start_timer,
            shift_timer::stop_timer,
            shift_timer::resume_timer,
            shift_timer::clear_timer,
            drive::find_google_drive,
            use_google_drive_for_backups,
            export::export_everything,
            export::open_export_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
