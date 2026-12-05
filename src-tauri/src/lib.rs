mod db;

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

fn require_found(result: rusqlite::Result<bool>) -> Result<(), String> {
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err("That task no longer exists.".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn list_today(db: State<Db>) -> Result<Vec<db::Task>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::list_today(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn add_task(db: State<Db>, title: String) -> Result<(), String> {
    let title = clean_title(&title)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::add(&conn, title).map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_task(db: State<Db>, id: i64, title: String) -> Result<(), String> {
    let title = clean_title(&title)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    require_found(db::rename(&conn, id, title))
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
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = Connection::open(dir.join("tasks.db"))?;
            db::migrate(&conn)?;
            app.manage(Db(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_today,
            add_task,
            rename_task,
            set_task_done,
            delete_task
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
