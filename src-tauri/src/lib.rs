mod db;

use rusqlite::Connection;
use std::sync::Mutex;
use tauri::{Manager, State};

struct Db(Mutex<Connection>);

#[tauri::command]
fn list_today(db: State<Db>) -> Result<Vec<db::Task>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::list_today(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn add_task(db: State<Db>, title: String) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("The task needs a name.".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::add(&conn, title).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_task_done(db: State<Db>, id: i64, done: bool) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    match db::set_done(&conn, id, done) {
        Ok(true) => Ok(()),
        Ok(false) => Err("That task no longer exists.".into()),
        Err(e) => Err(e.to_string()),
    }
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
        .invoke_handler(tauri::generate_handler![list_today, add_task, set_task_done])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
