//! Automatic updates from the GitHub releases. Each update is signed with Red's private key,
//! and the app only installs updates that match the public key in `tauri.conf.json`.

use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Told to the screen when a check finds a newer version.
const AVAILABLE: &str = "update-available";
/// How long after starting the first check waits, and how often it checks after that.
const FIRST_CHECK: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// The update found by the last check, kept until it is installed.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Clone, serde::Serialize)]
pub struct Available {
    version: String,
    notes: Option<String>,
}

/// Looks for a newer version. Development builds can be pointed at a test server
/// with REDFLOW_UPDATE_URL.
pub async fn check(app: &AppHandle) -> Result<Option<Available>, String> {
    let mut builder = app.updater_builder();
    if cfg!(debug_assertions) {
        if let Ok(url) = std::env::var("REDFLOW_UPDATE_URL") {
            let url = url.parse().map_err(|e| format!("{e}"))?;
            builder = builder.endpoints(vec![url]).map_err(|e| e.to_string())?;
        }
    }
    let update = builder.build().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let available = update.as_ref().map(|u| Available { version: u.version.clone(), notes: u.body.clone() });
    *app.state::<Pending>().0.lock().map_err(|e| e.to_string())? = update;
    Ok(available)
}

/// Checks soon after the app starts, then every few hours, and tells the screen what it finds.
pub fn keep_checking(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio_sleep(FIRST_CHECK).await;
        loop {
            match check(&app).await {
                Ok(Some(available)) => {
                    let _ = app.emit(AVAILABLE, available);
                }
                Ok(None) => {}
                // Being offline is normal; the next check tries again.
                Err(e) => eprintln!("Could not check for updates: {e}"),
            }
            tokio_sleep(CHECK_EVERY).await;
        }
    });
}

async fn tokio_sleep(wait: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(wait)).await;
}

/// Downloads the update found by the last check, checks its signature, installs it and restarts.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let update = app.state::<Pending>().0.lock().map_err(|e| e.to_string())?.take();
    let Some(update) = update else { return Err("There is no update to install. Check again.".into()) };
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    // On Windows the installer closes the app itself; elsewhere it restarts here.
    app.restart()
}
