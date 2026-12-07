//! Google Calendar on a phone. Google no longer lets phone apps sign in through the browser the way
//! the PC does, so the phone asks Google Play services instead (`GoogleCalendarPlugin.kt`): Google shows
//! its own account picker and "Allow" screen and hands back a short-lived pass to *read* the calendar.
//! Nothing is kept but a mark that the calendar is connected; each pass is asked for again silently.

use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

/// Read only: the phone shows events and reminds of them, but never changes them.
pub const SCOPES: [&str; 2] = [
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
    "https://www.googleapis.com/auth/calendar.events.readonly",
];

/// A development build pointed at a pretend Google server skips Google Play services.
pub fn pretend() -> bool {
    cfg!(debug_assertions) && option_env!("GOOGLE_TEST_URL").is_some()
}

/// A pass to read the calendar. With `interactive`, Google may show its screens (Connect in Settings);
/// without, it answers only if the person already allowed it, and None means "connect again".
pub fn authorize(app: &AppHandle, interactive: bool) -> Result<Option<String>, String> {
    if pretend() {
        return Ok(Some("test-token".into()));
    }
    let plugin = app.try_state::<Plugin<tauri::Wry>>().ok_or(super::PC_ONLY)?;
    let answer: Value = plugin
        .0
        .run_mobile_plugin("authorize", serde_json::json!({ "scopes": SCOPES, "interactive": interactive }))
        .map_err(|e| e.to_string())?;
    if answer["needsConsent"].as_bool() == Some(true) {
        return Ok(None);
    }
    answer["token"].as_str().map(|t| Some(t.to_string())).ok_or("Google sent an incomplete answer.".into())
}

/// The Android half, reached through Tauri's plugin bridge.
pub struct Plugin<R: Runtime>(#[allow(dead_code)] tauri::plugin::PluginHandle<R>);

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("redflow-google-calendar")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            app.manage(Plugin(api.register_android_plugin("com.taskdashboard.desktop", "GoogleCalendarPlugin")?));
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}
