//! On a phone, new versions are installed from a new app file (later from the Play Store).

use tauri::AppHandle;

#[derive(Default)]
pub struct Pending;

#[derive(Clone, serde::Serialize)]
pub struct Available {
    version: String,
    notes: Option<String>,
}

pub async fn check(_app: &AppHandle) -> Result<Option<Available>, String> {
    Ok(None)
}

pub fn keep_checking(_app: AppHandle) {}

pub async fn install(_app: &AppHandle) -> Result<(), String> {
    Err(super::PC_ONLY.into())
}
