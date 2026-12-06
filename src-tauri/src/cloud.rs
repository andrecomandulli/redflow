//! Redflow's data in the online database. Development builds use it while phase 2c of
//! docs/team-accounts-plan.md moves one area at a time; the rest still uses the local file.
//! The steps called here are the functions in supabase/migrations.

use crate::account::{Account, in_background};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tauri::AppHandle;

const UNCLEAR: &str = "Redflow online sent an answer it doesn't understand. Try again.";

/// Runs online work away from the window, so the app stays responsive while it waits.
pub async fn run<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&Account) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    in_background(app.clone(), work).await
}

/// Runs one database step as the signed-in person and reads its answer.
pub fn call<T: DeserializeOwned>(account: &Account, step: &str, args: Value) -> Result<T, String> {
    understand(account.rest("POST", &format!("rpc/{step}"), Some(&args))?)
}

/// Reads rows the signed-in person owns, such as "task_steps?select=id,text".
pub fn get<T: DeserializeOwned>(account: &Account, path: &str) -> Result<T, String> {
    understand(account.rest("GET", path, None)?)
}

fn understand<T: DeserializeOwned>((status, answer): (u16, Value)) -> Result<T, String> {
    if (200..300).contains(&status) {
        // Steps that answer nothing read as null, which fits ().
        return serde_json::from_value(answer).map_err(|_| UNCLEAR.into());
    }
    Err(explain(status, &answer))
}

/// Puts the database's refusal in words for the screen.
fn explain(status: u16, answer: &Value) -> String {
    match answer["code"].as_str() {
        Some("P0002") => "It no longer exists.".into(),
        Some("23505") => "A project with that name already exists.".into(),
        Some("23503") => "That project no longer exists.".into(),
        Some("PGRST301" | "PGRST303") => "You're signed out. Sign in again.".into(),
        _ => match answer["message"].as_str() {
            Some(message) => format!("Redflow online refused that: {message}"),
            None => format!("Redflow online had a problem ({status}). Try again later."),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn says_why_in_plain_words() {
        let gone = json!({ "code": "P0002", "message": "It no longer exists." });
        assert_eq!(explain(400, &gone), "It no longer exists.");
        let twice = json!({ "code": "23505", "message": "duplicate key value" });
        assert_eq!(explain(409, &twice), "A project with that name already exists.");
        let other = json!({ "code": "42501", "message": "permission denied" });
        assert_eq!(explain(403, &other), "Redflow online refused that: permission denied");
        assert_eq!(explain(502, &Value::Null), "Redflow online had a problem (502). Try again later.");
    }
}
