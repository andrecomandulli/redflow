mod backup;
mod calendar;
mod db;
mod google;
mod google_commands;
mod notes;
mod sticky;
mod tray;

use db::TaskDetails;
use notes::{Note, NoteDetails};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

struct Db(Mutex<Connection>);

/// The folder that holds the backups.
struct Backups(PathBuf);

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
        if task.due_date.is_none() {
            return Err("A repeating task needs a due date.".into());
        }
    }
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

#[tauri::command]
fn list_tasks(db: State<Db>) -> Result<Vec<db::Task>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::list(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn add_task(db: State<Db>, details: TaskDetails) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let details = check_details(&conn, details)?;
    db::add(&conn, &details).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_task(db: State<Db>, id: i64, details: TaskDetails) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let details = check_details(&conn, details)?;
    require_found(db::update(&conn, id, &details))
}

#[tauri::command]
fn set_task_done(db: State<Db>, id: i64, done: bool, due: Option<String>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::set_done(&conn, id, done, due.as_deref()))
}

#[tauri::command]
fn completed_per_day(db: State<Db>, from: String, to: String) -> Result<Vec<db::DayCount>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::completed_per_day(&conn, &from, &to).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_task(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::delete(&conn, id))
}

#[tauri::command]
fn list_projects(db: State<Db>) -> Result<Vec<db::Project>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::list_projects(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn add_project(db: State<Db>, name: String) -> Result<(), String> {
    let name = clean_name(&name)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::add_project(&conn, &name).map_err(explain)
}

#[tauri::command]
fn rename_project(db: State<Db>, id: i64, name: String) -> Result<(), String> {
    let name = clean_name(&name)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::rename_project(&conn, id, &name))
}

#[tauri::command]
fn set_project_archived(db: State<Db>, id: i64, archived: bool) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::set_project_archived(&conn, id, archived))
}

#[tauri::command]
fn delete_project(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::delete_project(&conn, id))
}

#[tauri::command]
fn list_notes(db: State<Db>) -> Result<Vec<Note>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    notes::list(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_note(db: State<Db>, id: i64) -> Result<Note, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    notes::get(&conn, id).map_err(|e| e.to_string())?.ok_or("It no longer exists.".into())
}

#[tauri::command]
fn add_note(db: State<Db>, details: NoteDetails) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    notes::add(&conn, &details).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_note(db: State<Db>, id: i64, details: NoteDetails) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(notes::update(&conn, id, &details))
}

#[tauri::command]
fn delete_note(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(notes::delete(&conn, id))
}

#[tauri::command]
fn update_note_text(db: State<Db>, id: i64, details: NoteDetails) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(notes::update_text(&conn, id, &details))
}

#[tauri::command]
fn set_note_color(db: State<Db>, id: i64, color: String) -> Result<(), String> {
    if !notes::COLORS.contains(&color.as_str()) {
        return Err("That color isn't available.".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(notes::set_color(&conn, id, &color))
}

#[tauri::command]
fn list_backups(backups: State<Backups>) -> Result<Vec<backup::Backup>, String> {
    backup::list(&backups.0)
}

#[tauri::command]
fn back_up_now(db: State<Db>, backups: State<Backups>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    backup::make(&conn, &backups.0, "manual").map(|_| ())
}

/// Restores a backup, then restarts so every window shows the restored data.
#[tauri::command]
fn restore_backup(app: AppHandle, name: String) -> Result<(), String> {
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
        let made = with_db(&app, |conn| Ok(backup::make(conn, &app.state::<Backups>().0, "daily")));
        if let Err(e) | Ok(Err(e)) = made {
            eprintln!("Daily backup failed: {e}");
        }
        std::thread::sleep(BACKUP_CHECK);
    });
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

pub fn run() {
    tauri::Builder::default()
        // Opening the app again shows the running copy instead of starting a second one.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_window(app)))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = Connection::open(dir.join("tasks.db"))?;
            db::migrate(&conn)?;
            app.manage(Db(Mutex::new(conn)));
            app.manage(Backups(backup::folder(&dir)));
            keep_daily_backups(app.handle().clone());
            app.manage(google::Google::new(&app.config().identifier));
            tray::create(app)?;
            sticky::restore(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                tray::hide_on_close(window, event);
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
            google_commands::google_status,
            google_commands::google_start_sign_in,
            google_commands::google_finish_sign_in,
            google_commands::google_cancel_sign_in,
            google_commands::google_disconnect,
            google_commands::google_sync,
            google_commands::set_calendar_shown,
            google_commands::add_event,
            google_commands::update_event,
            google_commands::delete_event
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
