mod db;
mod tray;

use rusqlite::Connection;
use std::sync::Mutex;
use tauri::{Manager, State};

struct Db(Mutex<Connection>);

fn clean_title(title: &str) -> Result<&str, String> {
    match title.trim() {
        "" => Err("The task needs a name.".into()),
        title => Ok(title),
    }
}

fn check_details(conn: &Connection, priority: i64, due_date: Option<&str>) -> Result<(), String> {
    if !(1..=3).contains(&priority) {
        return Err("That priority isn't valid.".into());
    }
    if let Some(day) = due_date {
        if !db::is_valid_day(conn, day).map_err(|e| e.to_string())? {
            return Err("That due date isn't valid.".into());
        }
    }
    Ok(())
}

fn require_found(result: rusqlite::Result<bool>) -> Result<(), String> {
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err("That task no longer exists.".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn list_tasks(db: State<Db>) -> Result<Vec<db::Task>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::list(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn add_task(
    db: State<Db>,
    title: String,
    priority: i64,
    due_date: Option<String>,
) -> Result<(), String> {
    let title = clean_title(&title)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    check_details(&conn, priority, due_date.as_deref())?;
    db::add(&conn, title, priority, due_date.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_task(
    db: State<Db>,
    id: i64,
    title: String,
    priority: i64,
    due_date: Option<String>,
) -> Result<(), String> {
    let title = clean_title(&title)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    check_details(&conn, priority, due_date.as_deref())?;
    require_found(db::update(&conn, id, title, priority, due_date.as_deref()))
}

#[tauri::command]
fn delete_task(db: State<Db>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::delete(&conn, id))
}

#[tauri::command]
fn set_task_done(db: State<Db>, id: i64, done: bool) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::set_done(&conn, id, done))
}

pub fn run() {
    tauri::Builder::default()
        // Opening the app again shows the running copy instead of starting a second one.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_window(app)))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = Connection::open(dir.join("tasks.db"))?;
            db::migrate(&conn)?;
            app.manage(Db(Mutex::new(conn)));
            tray::create(app)?;
            Ok(())
        })
        .on_window_event(tray::hide_on_close)
        .invoke_handler(tauri::generate_handler![
            list_tasks,
            add_task,
            update_task,
            set_task_done,
            delete_task
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
