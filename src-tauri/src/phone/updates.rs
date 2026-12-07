//! Updates on a phone. A phone can't replace an app quietly unless the Play Store installed it, so
//! Redflow reads the same `latest.json` as the PC, downloads the phone file it lists, checks it,
//! and hands it to Android, which asks "Install update?" (`InstallerPlugin.kt`). Android installs
//! it only when it is signed with the same key as the copy already on the phone.

use std::io::Read;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, Runtime};

/// Where releases are listed. A development build may be pointed at a pretend server when it is built.
fn latest_url() -> &'static str {
    const REAL: &str = "https://github.com/andrecomandulli/redflow/releases/latest/download/latest.json";
    if cfg!(debug_assertions) { option_env!("REDFLOW_PHONE_UPDATE_URL").unwrap_or(REAL) } else { REAL }
}

/// Released phone files only come from the project's own GitHub releases.
const DOWNLOADS: &str = "https://github.com/andrecomandulli/redflow/releases/download/";

/// The phone file of the newest version, once `check` found one.
#[derive(Default)]
pub struct Pending(Mutex<Option<Found>>);

#[derive(Clone)]
struct Found {
    version: String,
    url: String,
    sha256: String,
}

#[derive(Clone, serde::Serialize)]
pub struct Available {
    version: String,
    notes: Option<String>,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(300))).build().into()
}

/// "0.7.10" as numbers, so it sorts after "0.7.9".
fn numbers(version: &str) -> Vec<u64> {
    version.trim_start_matches('v').split(['.', '-', '+']).map_while(|part| part.parse().ok()).collect()
}

/// Reads the release file and keeps the phone file for this kind of phone, if it is newer.
fn read_latest(text: &str, current: &str) -> Result<Option<(Available, Found)>, String> {
    let odd = || "The update list has an unexpected shape.".to_string();
    let json: Value = serde_json::from_str(text).map_err(|_| odd())?;
    let version = json["version"].as_str().ok_or_else(odd)?.trim_start_matches('v').to_string();
    if numbers(&version) <= numbers(current) {
        return Ok(None);
    }
    // Not under "platforms": the PC's updater expects every entry there to carry its own signature.
    let entry = &json["android"][std::env::consts::ARCH];
    let (Some(url), Some(sha256)) = (entry["url"].as_str(), entry["sha256"].as_str()) else {
        return Ok(None); // This release has no file for this phone.
    };
    if !cfg!(debug_assertions) && !url.starts_with(DOWNLOADS) {
        return Err("The update list points somewhere unexpected, so it was ignored.".into());
    }
    let notes = json["notes"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
    Ok(Some((
        Available { version: version.clone(), notes },
        Found { version, url: url.into(), sha256: sha256.to_lowercase() },
    )))
}

pub async fn check(app: &AppHandle) -> Result<Option<Available>, String> {
    let current = app.package_info().version.to_string();
    let found = tauri::async_runtime::spawn_blocking(move || {
        let offline = |_| "Could not reach GitHub. Check your internet connection.".to_string();
        let mut answer = agent().get(latest_url()).call().map_err(offline)?;
        let text = answer.body_mut().read_to_string().map_err(offline)?;
        read_latest(&text, &current)
    })
    .await
    .map_err(|e| e.to_string())??;
    let pending = app.state::<Pending>();
    *pending.0.lock().map_err(|e| e.to_string())? = found.as_ref().map(|(_, f)| f.clone());
    Ok(found.map(|(available, _)| available))
}

/// The phone checks from the screen (when it opens and comes back to the front), not in the background.
pub fn keep_checking(_app: AppHandle) {}

/// Downloads the new version, checks it arrived whole, and opens Android's installer.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let found = app.state::<Pending>().0.lock().map_err(|e| e.to_string())?.clone();
    let found = found.ok_or("Check for updates first.")?;
    let folder = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("updates");
    let file = folder.join(format!("Redflow-{}.apk", found.version));
    let path = file.clone();
    tauri::async_runtime::spawn_blocking(move || download(&found, &folder, &path))
        .await
        .map_err(|e| e.to_string())??;
    let installer = app.try_state::<Installer<tauri::Wry>>().ok_or(super::PC_ONLY)?;
    let answer: Value = installer
        .0
        .run_mobile_plugin("install", serde_json::json!({ "path": file.to_string_lossy() }))
        .map_err(|e| e.to_string())?;
    if answer["needsPermission"].as_bool() == Some(true) {
        return Err("Allow Redflow to install updates on the screen that opened, then come back and tap Update again.".into());
    }
    Ok(())
}

fn download(found: &Found, folder: &std::path::Path, file: &std::path::Path) -> Result<(), String> {
    let offline = |_| "Could not download the update. Check your internet connection.".to_string();
    // Only one update file is kept.
    let _ = std::fs::remove_dir_all(folder);
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut answer = agent().get(&found.url).call().map_err(offline)?;
    let mut reader = answer.body_mut().as_reader();
    let mut out = std::fs::File::create(file).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buffer).map_err(|_| "The download stopped. Try again.".to_string())?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        std::io::Write::write_all(&mut out, &buffer[..read]).map_err(|e| e.to_string())?;
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != found.sha256 {
        let _ = std::fs::remove_file(file);
        return Err("The update didn't arrive whole. Try again.".into());
    }
    Ok(())
}

/// The Android half (`InstallerPlugin.kt`), reached through Tauri's plugin bridge.
pub struct Installer<R: Runtime>(#[allow(dead_code)] tauri::plugin::PluginHandle<R>);

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("redflow-installer")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            app.manage(Installer(api.register_android_plugin("com.taskdashboard.desktop", "InstallerPlugin")?));
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}
