//! Signing in to Redflow's online database (Supabase) with Google, and joining with the
//! sign-up code. The sign-in is kept in the system password store, like the calendar's.
//!
//! Every build signs in: development builds to the test project, released builds to the
//! real one (since 0.8.0, see docs/switch-over-day.md).

#[cfg(desktop)]
use crate::google::answer_browser;
use crate::google::random;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
#[cfg(desktop)]
use std::net::TcpListener;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Url};

/// Whether this build signs in and keeps data online. Off only in unit tests, which check
/// the local file's code.
pub const ENABLED: bool = cfg!(not(test));

/// The project's address and its public key. The key is meant to be public: the database's
/// own rules keep each person's data private. The secret key never goes in the code.
#[cfg(debug_assertions)]
const PROJECT: (&str, &str) =
    ("https://nsmgvmvshavsulfbgtre.supabase.co", "sb_publishable_V9MTgU2A0xNRvanQAgpnkw_24zCjdDF");
#[cfg(not(debug_assertions))]
const PROJECT: (&str, &str) =
    ("https://cjrbtaixryzlomztxfwf.supabase.co", "sb_publishable_5_eUdW33SV13MUGTDghS7w_IvDPqt3a");

/// Where the browser sends a phone's sign-in back to; it opens Redflow.
#[cfg_attr(desktop, allow(dead_code))]
const PHONE_RETURN: &str = "redflow://auth";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const SIGNED_OUT: &str = "You're signed out. Sign in again.";
const OFFLINE: &str = "Could not reach Redflow online. Check your internet connection.";

struct SignIn {
    attempt: u64,
    /// On a PC, the browser comes back to this local address. A phone uses a redflow:// link.
    #[cfg(desktop)]
    listener: TcpListener,
    state: String,
    verifier: String,
}

#[derive(Clone)]
struct Session {
    access: String,
    until: Instant,
    email: String,
    google_name: String,
}

pub struct Account {
    agent: ureq::Agent,
    service: String,
    session: Mutex<Option<Session>>,
    sign_in: Mutex<Option<SignIn>>,
    attempts: AtomicU64,
    /// The computer's time zone, such as "America/New_York", so "today" and the day a task
    /// was finished are worked out as the person sees them.
    time_zone: Mutex<String>,
    /// Phones only: the redflow:// link the browser came back with.
    #[cfg(mobile)]
    returned: Mutex<Option<String>>,
}

/// What the screen needs to know: whether to show the sign-in, the code, or the app.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    signed_in: bool,
    email: String,
    /// The name Google knows, to fill in when joining.
    suggested_name: String,
    joined: bool,
    removed: bool,
    name: String,
    is_admin: bool,
}

type Answer = Result<ureq::http::Response<ureq::Body>, ureq::Error>;

fn read(answer: Answer) -> Result<(u16, Value), String> {
    let mut answer = answer.map_err(|_| OFFLINE.to_string())?;
    let status = answer.status().as_u16();
    let text = answer.body_mut().read_to_string().map_err(|_| OFFLINE.to_string())?;
    Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
}

fn url(path: &str) -> String {
    format!("{}{path}", PROJECT.0)
}

/// The reason Supabase gave, in its own words, for messages that should never happen.
fn reason(answer: &Value) -> String {
    ["msg", "message", "error_description", "error"]
        .iter()
        .find_map(|key| answer[*key].as_str())
        .unwrap_or("unknown")
        .to_string()
}

impl Account {
    pub fn new(identifier: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into();
        Account {
            agent,
            service: format!("{identifier}.account"),
            session: Mutex::new(None),
            sign_in: Mutex::new(None),
            attempts: AtomicU64::new(0),
            time_zone: Mutex::new("UTC".into()),
            #[cfg(mobile)]
            returned: Mutex::new(None),
        }
    }

    // --- Password store ---

    fn entry(&self) -> crate::secrets::Secret {
        crate::secrets::Secret::new(&self.service, "refresh-token")
    }

    fn saved_refresh(&self) -> Result<Option<String>, String> {
        self.entry().get()
    }

    fn forget(&self) -> Result<(), String> {
        *self.session.lock().map_err(|e| e.to_string())? = None;
        self.entry().delete()
    }

    /// Keeps a new session: the short-lived pass in memory, the long-lived one in the store.
    fn keep(&self, answer: &Value) -> Result<Session, String> {
        let incomplete = || "Redflow online sent an incomplete answer. Try again.".to_string();
        let access = answer["access_token"].as_str().ok_or_else(incomplete)?;
        let refresh = answer["refresh_token"].as_str().ok_or_else(incomplete)?;
        self.entry().set(refresh)?;
        let user = &answer["user"];
        let meta = &user["user_metadata"];
        // Renews a minute early, so it never runs out halfway through a request.
        let seconds = answer["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60);
        let session = Session {
            access: access.into(),
            until: Instant::now() + Duration::from_secs(seconds),
            email: user["email"].as_str().unwrap_or_default().into(),
            google_name: meta["full_name"].as_str().or(meta["name"].as_str()).unwrap_or_default().into(),
        };
        *self.session.lock().map_err(|e| e.to_string())? = Some(session.clone());
        Ok(session)
    }

    /// The current session, renewed when it has run out. None when nobody is signed in.
    fn session(&self) -> Result<Option<Session>, String> {
        let current = self.session.lock().map_err(|e| e.to_string())?.clone();
        if let Some(session) = current
            && Instant::now() < session.until
        {
            return Ok(Some(session));
        }
        let Some(refresh) = self.saved_refresh()? else { return Ok(None) };
        let (status, answer) = read(
            self.agent
                .post(url("/auth/v1/token?grant_type=refresh_token"))
                .header("apikey", PROJECT.1)
                .send_json(json!({ "refresh_token": refresh })),
        )?;
        if status == 200 {
            return self.keep(&answer).map(Some);
        }
        if (400..500).contains(&status) {
            // The saved sign-in no longer works, for example after signing out elsewhere.
            self.forget()?;
            return Ok(None);
        }
        Err(format!("Redflow online had a problem ({status}). Try again later."))
    }

    fn access(&self) -> Result<String, String> {
        Ok(self.session()?.ok_or(SIGNED_OUT)?.access)
    }

    /// Calls the online database as the signed-in person.
    pub fn rest(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
        self.rest_with(method, path, body, "")
    }

    /// Like rest, with a PostgREST "Prefer" header, such as "return=representation".
    pub fn rest_with(&self, method: &str, path: &str, body: Option<&Value>, prefer: &str) -> Result<(u16, Value), String> {
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(url(&format!("/rest/v1/{path}")))
            .header("apikey", PROJECT.1)
            .header("Authorization", format!("Bearer {}", self.access()?))
            .header("Content-Type", "application/json");
        if !prefer.is_empty() {
            request = request.header("Prefer", prefer);
        }
        let request = request
            .body(body.map(|b| b.to_string()).unwrap_or_default())
            .map_err(|e| e.to_string())?;
        read(self.agent.run(request))
    }

    pub fn time_zone(&self) -> String {
        self.time_zone.lock().map(|zone| zone.clone()).unwrap_or_else(|_| "UTC".into())
    }

    pub fn set_time_zone(&self, zone: &str) {
        if let Ok(mut current) = self.time_zone.lock()
            && !zone.trim().is_empty()
        {
            *current = zone.trim().into();
        }
    }

    pub fn status(&self) -> Result<Status, String> {
        if !ENABLED {
            return Ok(Status::default());
        }
        let Some(session) = self.session()? else {
            return Ok(Status { enabled: true, ..Status::default() });
        };
        let (code, rows) = self.rest("GET", "profiles?select=name,is_admin,removed_at", None)?;
        if code != 200 {
            return Err(format!("Could not read your account ({}).", reason(&rows)));
        }
        let profile = rows.get(0);
        Ok(Status {
            enabled: true,
            signed_in: true,
            email: session.email,
            suggested_name: session.google_name.chars().take(40).collect(),
            joined: profile.is_some_and(|p| p["removed_at"].is_null()),
            removed: profile.is_some_and(|p| !p["removed_at"].is_null()),
            name: profile.and_then(|p| p["name"].as_str()).unwrap_or_default().into(),
            is_admin: profile.is_some_and(|p| p["is_admin"] == true),
        })
    }

    // --- Signing in with Google ---

    /// Prepares a sign-in and returns the page to open in the browser.
    pub fn start_sign_in(&self) -> Result<String, String> {
        #[cfg(desktop)]
        let (listener, back) = {
            let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            (listener, format!("http://127.0.0.1:{port}"))
        };
        #[cfg(mobile)]
        let back = {
            *self.returned.lock().map_err(|e| e.to_string())? = None;
            PHONE_RETURN.to_string()
        };
        let (state, verifier) = (random()?, random()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        // Supabase passes back only what is in this address, so the check against
        // someone else's sign-in rides in the path.
        let redirect = format!("{back}/signed-in/{state}");
        let mut page = Url::parse(&url("/auth/v1/authorize")).map_err(|e| e.to_string())?;
        page.query_pairs_mut().extend_pairs([
            ("provider", "google"),
            ("redirect_to", redirect.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "s256"),
        ]);
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        *self.sign_in.lock().map_err(|e| e.to_string())? = Some(SignIn {
            attempt,
            #[cfg(desktop)]
            listener,
            state,
            verifier,
        });
        Ok(page.into())
    }

    /// Phones: a redflow:// link opened Redflow, maybe the end of a sign-in.
    #[cfg(mobile)]
    pub fn link_opened(&self, link: &str) {
        if let Ok(mut returned) = self.returned.lock() {
            *returned = Some(link.to_string());
        }
    }

    pub fn cancel_sign_in(&self) {
        self.attempts.fetch_add(1, Ordering::SeqCst);
    }

    /// Waits until the person is done in the browser, then keeps the sign-in.
    pub fn finish_sign_in(&self) -> Result<(), String> {
        let sign_in = self.sign_in.lock().map_err(|e| e.to_string())?.take();
        let sign_in = sign_in.ok_or("The sign-in was not started.")?;
        let code = self.wait_for_code(&sign_in)?;
        let (status, answer) = read(
            self.agent
                .post(url("/auth/v1/token?grant_type=pkce"))
                .header("apikey", PROJECT.1)
                .send_json(json!({ "auth_code": code, "code_verifier": sign_in.verifier })),
        )?;
        if status != 200 {
            return Err(format!("The sign-in didn't work ({}). Try again.", reason(&answer)));
        }
        self.keep(&answer).map(|_| ())
    }

    fn wait_for_code(&self, sign_in: &SignIn) -> Result<String, String> {
        let deadline = Instant::now() + SIGN_IN_TIMEOUT;
        while Instant::now() < deadline {
            if self.attempts.load(Ordering::SeqCst) != sign_in.attempt {
                return Err("The sign-in was cancelled.".into());
            }
            #[cfg(desktop)]
            match sign_in.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(result) = answer_browser(stream, |line| read_redirect(line, &sign_in.state)) {
                        return result;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(150)),
            }
            #[cfg(mobile)]
            {
                let link = self.returned.lock().map_err(|e| e.to_string())?.take();
                if let Some(result) = link.and_then(|link| read_link(&link, &sign_in.state)) {
                    return result;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }
        Err("The sign-in took too long. Try again.".into())
    }

    /// Signs in with a made-up test person's email and password. Only in development
    /// builds, and only the test project allows it, for automatic testing.
    #[cfg(debug_assertions)]
    pub fn test_sign_in(&self, email: &str, password: &str) -> Result<(), String> {
        let (status, answer) = read(
            self.agent
                .post(url("/auth/v1/token?grant_type=password"))
                .header("apikey", PROJECT.1)
                .send_json(json!({ "email": email, "password": password })),
        )?;
        if status != 200 {
            return Err(format!("Test sign-in refused ({}).", reason(&answer)));
        }
        self.keep(&answer).map(|_| ())
    }

    pub fn sign_out(&self) -> Result<(), String> {
        if let Ok(Some(session)) = self.session() {
            // Offline is fine: the saved sign-in is removed from this computer either way.
            let _ = self
                .agent
                .post(url("/auth/v1/logout?scope=local"))
                .header("apikey", PROJECT.1)
                .header("Authorization", format!("Bearer {}", session.access))
                .send_empty();
        }
        self.forget()
    }

    // --- Joining ---

    /// Joins with the sign-up code, and says how it went in words for the screen.
    pub fn join(&self, code: &str, name: &str) -> Result<(), String> {
        let name: String = name.trim().chars().take(40).collect();
        let (status, answer) =
            self.rest("POST", "rpc/join_with_code", Some(&json!({ "code": code.trim(), "name": name })))?;
        if status != 200 {
            return Err(format!("Could not join ({}).", reason(&answer)));
        }
        match answer.as_str() {
            Some("joined" | "already") => Ok(()),
            Some("wrong") => Err("That code isn't right. Check it with whoever gave it to you.".into()),
            Some("wait") => Err("Too many wrong tries. Wait 15 minutes, then try again.".into()),
            Some("removed") => Err("Your access was removed. Ask the admin to let you back in.".into()),
            Some("no code") => Err("Sign-up isn't open yet. Ask the admin for a code.".into()),
            _ => Err("Redflow online sent an answer it doesn't understand. Try again.".into()),
        }
    }

    // --- Admin ---
    // The database checks that the caller is the admin; these only pass its answer on.

    fn admin_call(&self, step: &str, body: Value) -> Result<Value, String> {
        let (status, answer) = self.rest("POST", &format!("rpc/{step}"), Some(&body))?;
        if status == 200 || status == 204 {
            return Ok(answer);
        }
        // The database's own messages ("Only the admin can do this.") are written for people.
        Err(reason(&answer))
    }

    /// Everyone who has joined: user_id, name, email, joined_at, removed_at, is_admin.
    pub fn admin_members(&self) -> Result<Value, String> {
        self.admin_call("admin_members", json!({}))
    }

    pub fn admin_set_removed(&self, person: &str, removed: bool) -> Result<(), String> {
        self.admin_call("admin_set_removed", json!({ "person": person, "removed": removed })).map(|_| ())
    }

    pub fn admin_set_signup_code(&self, code: &str) -> Result<(), String> {
        if code.trim().chars().count() < 12 {
            return Err("Make the code at least 12 characters, so it is hard to guess.".into());
        }
        self.admin_call("admin_set_signup_code", json!({ "code": code.trim() })).map(|_| ())
    }
}

/// Finds the sign-in code in the first line of a browser request, if it is for this sign-in.
/// Phones: the link the browser comes back with, read the same way as the PC's address.
#[cfg_attr(desktop, allow(dead_code))]
fn read_link(link: &str, state: &str) -> Option<Result<String, String>> {
    let rest = link.strip_prefix(PHONE_RETURN)?;
    read_redirect(&format!("GET {rest} HTTP/1.1"), state)
}

fn read_redirect(line: &str, state: &str) -> Option<Result<String, String>> {
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    if url.path() != format!("/signed-in/{state}") {
        return None;
    }
    let get = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    match (get("code"), get("error_description").or(get("error"))) {
        (Some(code), _) => Some(Ok(code)),
        (None, Some(error)) => Some(Err(format!("Google sign-in stopped: {error}"))),
        (None, None) => Some(Err("Google sign-in stopped. Try again.".into())),
    }
}

// --- Commands ---

pub(crate) async fn in_background<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&Account) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<Account>()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn account_status(app: AppHandle, time_zone: Option<String>) -> Result<Status, String> {
    if let Some(zone) = time_zone {
        app.state::<Account>().set_time_zone(&zone);
    }
    in_background(app, |account| account.status()).await
}

#[tauri::command]
pub async fn account_start_sign_in(app: AppHandle) -> Result<String, String> {
    in_background(app, |account| account.start_sign_in()).await
}

#[tauri::command]
pub async fn account_finish_sign_in(app: AppHandle) -> Result<(), String> {
    in_background(app, |account| account.finish_sign_in()).await
}

#[tauri::command]
pub fn account_cancel_sign_in(app: AppHandle) {
    app.state::<Account>().cancel_sign_in();
}

#[tauri::command]
pub async fn account_join(app: AppHandle, code: String, name: String) -> Result<(), String> {
    in_background(app, move |account| account.join(&code, &name)).await
}

#[tauri::command]
pub async fn account_sign_out(app: AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    crate::templates::ready::forget(&app);
    in_background(app, |account| account.sign_out()).await
}

#[tauri::command]
pub async fn admin_members(app: AppHandle) -> Result<Value, String> {
    in_background(app, |account| account.admin_members()).await
}

#[tauri::command]
pub async fn admin_set_removed(app: AppHandle, person: String, removed: bool) -> Result<(), String> {
    in_background(app, move |account| account.admin_set_removed(&person, removed)).await
}

#[tauri::command]
pub async fn admin_set_signup_code(app: AppHandle, code: String) -> Result<(), String> {
    in_background(app, move |account| account.admin_set_signup_code(&code)).await
}

/// Development builds only: released builds refuse it.
#[tauri::command]
pub async fn account_test_sign_in(app: AppHandle, email: String, password: String) -> Result<(), String> {
    #[cfg(debug_assertions)]
    return in_background(app, move |account| account.test_sign_in(&email, &password)).await;
    #[cfg(not(debug_assertions))]
    {
        let _ = (app, email, password);
        Err("Not available.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_answer_to_this_sign_in() {
        let ok = read_redirect("GET /signed-in/abc?code=XYZ HTTP/1.1", "abc");
        assert_eq!(ok, Some(Ok("XYZ".into())));
        assert_eq!(read_redirect("GET /signed-in/other?code=XYZ HTTP/1.1", "abc"), None);
        assert_eq!(read_redirect("GET /favicon.ico HTTP/1.1", "abc"), None);
        assert_eq!(read_link("redflow://auth/signed-in/abc?code=XYZ", "abc"), Some(Ok("XYZ".into())));
        assert_eq!(read_link("redflow://auth/signed-in/other?code=XYZ", "abc"), None);
        assert_eq!(read_link("https://example.com/signed-in/abc?code=XYZ", "abc"), None);
        let stopped = read_redirect("GET /signed-in/abc?error=access_denied&error_description=No HTTP/1.1", "abc");
        assert_eq!(stopped, Some(Err("Google sign-in stopped: No".into())));
    }
}
