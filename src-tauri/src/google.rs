//! Talks to Google: sign-in, and reading and changing calendar events.
//!
//! The sign-in is kept in the system's password store (Credential Manager on
//! Windows, Keychain on Mac). It is never written to the database or sent back
//! to the screen code.

use crate::calendar::{Calendar, Event};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::Url;

const SCOPES: [&str; 2] = [
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
    "https://www.googleapis.com/auth/calendar.events",
];
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const SIGNED_OUT: &str = "Google has signed you out. Sign in again in Settings.";
#[cfg(mobile)]
const PHONE_SIGNED_OUT: &str = "Google needs you to connect the calendar again, in Settings.";
/// Phones keep only this mark in the password store; there is no client or saved sign-in.
#[cfg(mobile)]
const PHONE_CONNECTED: &str = "phone-connected";

#[derive(Serialize, Deserialize)]
pub struct Client {
    pub id: String,
    pub secret: String,
}

/// What the user can fill in for an event. Without `times`, a changed event keeps its times.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventDetails {
    pub title: String,
    pub location: String,
    pub times: Option<Times>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Times {
    pub all_day: bool,
    pub start: String,
    pub end: String,
    pub time_zone: String,
}

struct SignIn {
    attempt: u64,
    listener: TcpListener,
    redirect: String,
    state: String,
    verifier: String,
    client: Client,
}

pub struct Google {
    agent: ureq::Agent,
    /// The name under which the sign-in is kept in the password store.
    service: String,
    access: Mutex<Option<(String, Instant)>>,
    sign_in: Mutex<Option<SignIn>>,
    attempts: AtomicU64,
    /// Held during a sync or a change, so an older copy never replaces a newer one.
    pub work: Mutex<()>,
    /// Phones ask Google Play services for each pass (`phone::google_calendar`), which needs the app.
    #[cfg(mobile)]
    app: std::sync::OnceLock<tauri::AppHandle>,
}

pub struct ApiError {
    /// Google's answer code, or 0 when there was no answer.
    pub status: u16,
    pub message: String,
}

impl From<String> for ApiError {
    fn from(message: String) -> Self {
        ApiError { status: 0, message }
    }
}

/// Google's addresses. Development builds can use a pretend server for testing.
fn address(path: &str) -> String {
    // A phone has no environment to set, so its test address is built in.
    #[cfg(debug_assertions)]
    if let Some(base) = std::env::var("GOOGLE_TEST_URL").ok().or(option_env!("GOOGLE_TEST_URL").map(String::from)) {
        return format!("{base}/{path}");
    }
    match path {
        "auth" => "https://accounts.google.com/o/oauth2/v2/auth".into(),
        "token" | "revoke" => format!("https://oauth2.googleapis.com/{path}"),
        _ => format!("https://www.googleapis.com/{path}"),
    }
}

/// An address under the Calendar API. Each part is escaped, because calendar ids
/// contain characters such as @ and #.
fn api_url(parts: &[&str], query: &[(&str, &str)]) -> Result<Url, String> {
    let mut url = Url::parse(&address("calendar/v3")).map_err(|e| e.to_string())?;
    url.path_segments_mut().map_err(|_| "Bad address")?.extend(parts);
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    Ok(url)
}

pub(crate) fn random() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

type Answer = Result<ureq::http::Response<ureq::Body>, ureq::Error>;

fn read(answer: Answer) -> Result<(u16, Value), String> {
    let offline = |_| "Could not reach Google. Check your internet connection.".to_string();
    let mut answer = answer.map_err(offline)?;
    let status = answer.status().as_u16();
    let text = answer.body_mut().read_to_string().map_err(offline)?;
    Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
}

impl Google {
    pub fn new(identifier: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into();
        Google {
            agent,
            service: format!("{identifier}.google"),
            access: Mutex::new(None),
            sign_in: Mutex::new(None),
            attempts: AtomicU64::new(0),
            work: Mutex::new(()),
            #[cfg(mobile)]
            app: std::sync::OnceLock::new(),
        }
    }

    #[cfg(mobile)]
    pub fn set_app(&self, app: tauri::AppHandle) {
        let _ = self.app.set(app);
    }

    /// Phones: Google shows its account picker and "Allow" screen. Read only, see `phone::google_calendar`.
    #[cfg(mobile)]
    pub fn phone_connect(&self) -> Result<(), String> {
        let app = self.app.get().ok_or("Redflow isn't ready yet. Try again.")?;
        let token = crate::phone::google_calendar::authorize(app, true)?
            .ok_or("Google didn't give access to the calendar. Try again.")?;
        self.keep_phone_pass(token)?;
        self.store(PHONE_CONNECTED, "1")
    }

    /// Google doesn't say how long a phone's pass lasts; it is about an hour, so it is asked for again sooner.
    #[cfg(mobile)]
    fn keep_phone_pass(&self, token: String) -> Result<String, String> {
        let until = Instant::now() + Duration::from_secs(45 * 60);
        *self.access.lock().map_err(|e| e.to_string())? = Some((token.clone(), until));
        Ok(token)
    }

    // --- Password store ---

    fn entry(&self, name: &str) -> crate::secrets::Secret {
        crate::secrets::Secret::new(&self.service, name)
    }

    fn load(&self, name: &str) -> Result<Option<String>, String> {
        self.entry(name).get()
    }

    fn store(&self, name: &str, value: &str) -> Result<(), String> {
        self.entry(name).set(value)
    }

    fn forget(&self, name: &str) -> Result<(), String> {
        self.entry(name).delete()
    }

    pub fn client(&self) -> Result<Option<Client>, String> {
        Ok(self.load("client")?.and_then(|text| serde_json::from_str(&text).ok()))
    }

    pub fn is_signed_in(&self) -> Result<bool, String> {
        #[cfg(mobile)]
        return Ok(self.load(PHONE_CONNECTED)?.is_some());
        #[cfg(desktop)]
        Ok(self.load("refresh-token")?.is_some())
    }

    // --- Sign-in ---

    /// Prepares a sign-in and returns the Google page to open in the browser.
    pub fn start_sign_in(&self, client: Client) -> Result<String, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let redirect = format!("http://127.0.0.1:{port}");
        let (state, verifier) = (random()?, random()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));

        let mut url = Url::parse(&address("auth")).map_err(|e| e.to_string())?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", client.id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", &SCOPES.join(" ")),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ]);
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        let sign_in = SignIn { attempt, listener, redirect, state, verifier, client };
        *self.sign_in.lock().map_err(|e| e.to_string())? = Some(sign_in);
        Ok(url.into())
    }

    /// Stops a sign-in that is waiting for the browser.
    pub fn cancel_sign_in(&self) {
        self.attempts.fetch_add(1, Ordering::SeqCst);
    }

    /// Waits until the user is done in the browser, then saves the sign-in.
    pub fn finish_sign_in(&self) -> Result<(), String> {
        let sign_in = self.sign_in.lock().map_err(|e| e.to_string())?.take();
        let sign_in = sign_in.ok_or("The sign-in was not started.")?;
        let code = self.wait_for_code(&sign_in)?;
        let (status, answer) = read(self.agent.post(address("token")).send_form([
            ("client_id", sign_in.client.id.as_str()),
            ("client_secret", sign_in.client.secret.as_str()),
            ("code", code.as_str()),
            ("code_verifier", sign_in.verifier.as_str()),
            ("redirect_uri", sign_in.redirect.as_str()),
            ("grant_type", "authorization_code"),
        ]))?;
        if status != 200 {
            return Err(match answer["error"].as_str() {
                Some("invalid_client") => {
                    "Google does not recognize the client ID and secret. Check both.".into()
                }
                other => format!("Google refused the sign-in ({}).", other.unwrap_or("unknown")),
            });
        }
        let granted: Vec<&str> = answer["scope"].as_str().unwrap_or("").split(' ').collect();
        if !SCOPES.iter().all(|scope| granted.contains(scope)) {
            return Err("Both calendar boxes must be ticked on the Google page. Try again.".into());
        }
        let refresh = answer["refresh_token"].as_str().ok_or("Google sent an incomplete answer.")?;
        let client = serde_json::to_string(&sign_in.client).map_err(|e| e.to_string())?;
        self.store("client", &client)?;
        self.store("refresh-token", refresh)?;
        self.remember_access(&answer)?;
        Ok(())
    }

    fn wait_for_code(&self, sign_in: &SignIn) -> Result<String, String> {
        let deadline = Instant::now() + SIGN_IN_TIMEOUT;
        while Instant::now() < deadline {
            if self.attempts.load(Ordering::SeqCst) != sign_in.attempt {
                return Err("The sign-in was cancelled.".into());
            }
            match sign_in.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(result) = answer_browser(stream, |line| read_redirect(line, &sign_in.state)) {
                        return result;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(150)),
            }
        }
        Err("The sign-in took too long. Try again.".into())
    }

    fn remember_access(&self, answer: &Value) -> Result<String, String> {
        let token = answer["access_token"].as_str().ok_or("Google sent an incomplete answer.")?;
        // Renews a minute early, so it never runs out halfway through a request.
        let seconds = answer["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60);
        let until = Instant::now() + Duration::from_secs(seconds);
        *self.access.lock().map_err(|e| e.to_string())? = Some((token.into(), until));
        Ok(token.into())
    }

    fn access_token(&self) -> Result<String, String> {
        let current = self.access.lock().map_err(|e| e.to_string())?.clone();
        if let Some((token, until)) = current
            && Instant::now() < until
        {
            return Ok(token);
        }
        #[cfg(mobile)]
        {
            if self.load(PHONE_CONNECTED)?.is_none() {
                return Err(PHONE_SIGNED_OUT.into());
            }
            let app = self.app.get().ok_or("Redflow isn't ready yet. Try again.")?;
            match crate::phone::google_calendar::authorize(app, false)? {
                Some(token) => self.keep_phone_pass(token),
                None => Err(PHONE_SIGNED_OUT.into()),
            }
        }
        #[cfg(desktop)]
        self.renew_access()
    }

    /// The PC renews its pass with the saved sign-in.
    #[cfg(desktop)]
    fn renew_access(&self) -> Result<String, String> {
        let client = self.client()?.ok_or(SIGNED_OUT)?;
        let refresh = self.load("refresh-token")?.ok_or(SIGNED_OUT)?;
        let (status, answer) = read(self.agent.post(address("token")).send_form([
            ("client_id", client.id.as_str()),
            ("client_secret", client.secret.as_str()),
            ("refresh_token", refresh.as_str()),
            ("grant_type", "refresh_token"),
        ]))?;
        if status == 200 {
            return self.remember_access(&answer);
        }
        if answer["error"] == "invalid_grant" {
            self.forget("refresh-token")?;
            return Err(SIGNED_OUT.into());
        }
        Err(format!("Google refused the connection (error {status}). Try again later."))
    }

    /// Ends the connection at Google and removes the saved sign-in from this computer.
    pub fn disconnect(&self) -> Result<(), String> {
        #[cfg(mobile)]
        {
            // Ends Redflow's access at Google too, so Connect asks again.
            if let Ok(Some((token, _))) = self.access.lock().map(|a| a.clone()) {
                let _ = self.agent.post(address("revoke")).send_form([("token", token.as_str())]);
            }
            *self.access.lock().map_err(|e| e.to_string())? = None;
            self.forget(PHONE_CONNECTED)
        }
        #[cfg(desktop)]
        {
            if let Some(token) = self.load("refresh-token")? {
                // Offline is fine: the saved sign-in is removed either way.
                let _ = self.agent.post(address("revoke")).send_form([("token", token.as_str())]);
            }
            *self.access.lock().map_err(|e| e.to_string())? = None;
            self.forget("refresh-token")?;
            self.forget("client")
        }
    }

    // --- Calendar ---

    fn call(
        &self,
        method: &str,
        url: &Url,
        etag: Option<&str>,
        body: Option<&Value>,
    ) -> Result<Value, ApiError> {
        let mut retried = false;
        loop {
            let mut request = ureq::http::Request::builder()
                .method(method)
                .uri(url.as_str())
                .header("Authorization", format!("Bearer {}", self.access_token()?));
            if let Some(etag) = etag {
                request = request.header("If-Match", etag);
            }
            let answer = match body {
                Some(body) => {
                    let request = request.header("Content-Type", "application/json");
                    self.agent.run(request.body(body.to_string()).map_err(|e| e.to_string())?)
                }
                None => self.agent.run(request.body(()).map_err(|e| e.to_string())?),
            };
            let (status, answer) = read(answer)?;
            if (200..300).contains(&status) {
                return Ok(answer);
            }
            if status == 401 && !retried {
                retried = true;
                *self.access.lock().map_err(|e| e.to_string())? = None;
                continue;
            }
            let message = match status {
                412 => "It was changed in Google Calendar in the meantime. Sync and try again.".into(),
                404 | 410 => "It no longer exists in Google Calendar.".into(),
                _ => {
                    let reason = answer["error"]["message"].as_str().unwrap_or("no reason given");
                    format!("Google refused this: {reason}")
                }
            };
            return Err(ApiError { status, message });
        }
    }

    /// Reads a list that Google may split over several pages.
    fn call_pages(&self, parts: &[&str], query: &[(&str, &str)]) -> Result<Vec<Value>, ApiError> {
        let mut items = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut query = query.to_vec();
            if let Some(page) = &page {
                query.push(("pageToken", page));
            }
            let mut answer = self.call("GET", &api_url(parts, &query)?, None, None)?;
            if let Value::Array(more) = answer["items"].take() {
                items.extend(more);
            }
            page = answer["nextPageToken"].as_str().map(Into::into);
            if page.is_none() {
                return Ok(items);
            }
        }
    }

    pub fn calendars(&self) -> Result<Vec<Calendar>, ApiError> {
        let items = self.call_pages(&["users", "me", "calendarList"], &[("maxResults", "250")])?;
        Ok(items.iter().filter_map(read_calendar).collect())
    }

    pub fn events(
        &self,
        calendar: &Calendar,
        range: &(String, String),
    ) -> Result<Vec<Event>, ApiError> {
        let query = [
            ("singleEvents", "true"),
            ("maxResults", "2500"),
            ("timeMin", range.0.as_str()),
            ("timeMax", range.1.as_str()),
        ];
        let items = self.call_pages(&["calendars", &calendar.id, "events"], &query)?;
        Ok(items.iter().filter_map(|item| read_event(calendar, item)).collect())
    }

    /// Adds an event, or changes the one with the given id and version mark.
    pub fn save_event(
        &self,
        calendar: &Calendar,
        existing: Option<(&str, &str)>,
        details: &EventDetails,
    ) -> Result<Event, ApiError> {
        let body = event_body(details);
        let answer = match existing {
            Some((id, etag)) => {
                let url = api_url(&["calendars", &calendar.id, "events", id], &[])?;
                self.call("PATCH", &url, Some(etag), Some(&body))?
            }
            None => {
                let url = api_url(&["calendars", &calendar.id, "events"], &[])?;
                self.call("POST", &url, None, Some(&body))?
            }
        };
        read_event(calendar, &answer)
            .ok_or_else(|| "Google sent an incomplete answer.".to_string().into())
    }

/// Answers an invitation: "accepted", "tentative" or "declined". Only the user's own answer
    /// changes. Nobody is emailed. Returns the event as it is now, or None when it was declined,
    /// because declined events are not shown.
    pub fn respond(&self, calendar: &Calendar, id: &str, answer: &str) -> Result<Option<Event>, ApiError> {
        let url = api_url(&["calendars", &calendar.id, "events", id], &[])?;
        let current = self.call("GET", &url, None, None)?;
        let body = with_answer(&current, answer).ok_or_else(|| ApiError::from("You aren't invited to this event.".to_string()))?;
        let url = api_url(&["calendars", &calendar.id, "events", id], &[("sendUpdates", "none")])?;
        let saved = self.call("PATCH", &url, current["etag"].as_str(), Some(&body))?;
        Ok(read_event(calendar, &saved))
    }

    pub fn delete_event(&self, calendar_id: &str, id: &str, etag: &str) -> Result<(), ApiError> {
        let url = api_url(&["calendars", calendar_id, "events", id], &[])?;
        match self.call("DELETE", &url, Some(etag), None) {
            Err(e) if e.status == 404 || e.status == 410 => Ok(()),
            result => result.map(|_| ()),
        }
    }
}

/// Answers one browser request. `read` finds the sign-in code in the request's first line,
/// and returns nothing for requests that are not the answer to this sign-in, such as the
/// browser asking for an icon.
pub(crate) fn answer_browser(
    stream: TcpStream,
    read: impl Fn(&str) -> Option<Result<String, String>>,
) -> Option<Result<String, String>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut reader = BufReader::new((&stream).take(16 * 1024));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    // Reads the rest of the request, so the browser gets the answer cleanly.
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|length| length > 2) {
        header.clear();
    }
    let result = read(&line);
    let (status, text) = match &result {
        Some(Ok(_)) => ("200 OK", "Almost done. Return to Redflow to see if it connected."),
        Some(Err(_)) => ("200 OK", "Sign-in stopped. Return to Redflow."),
        None => ("404 Not Found", "Nothing here."),
    };
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Redflow</title>\
         <body style=\"font:18px system-ui;margin:20vh auto;max-width:30em;text-align:center\">{text}"
    );
    let _ = write!(
        &stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{page}",
        page.len()
    );
    result
}

/// Finds the sign-in code in the first line of a browser request.
fn read_redirect(line: &str, state: &str) -> Option<Result<String, String>> {
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let get = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    if get("state")? != state {
        return None;
    }
    match (get("code"), get("error")) {
        (Some(code), _) => Some(Ok(code)),
        (None, Some(error)) if error == "access_denied" => {
            Some(Err("You did not give permission on the Google page.".into()))
        }
        (None, error) => {
            Some(Err(format!("Google refused the sign-in ({}).", error.unwrap_or_default())))
        }
    }
}

fn event_body(details: &EventDetails) -> Value {
    let mut body = json!({ "summary": details.title, "location": details.location });
    if let Some(times) = &details.times {
        // Clears the other kind of time, for events that switch to or from all-day.
        let moment = |value: &str| match times.all_day {
            true => json!({ "date": value, "dateTime": null, "timeZone": null }),
            false => json!({ "date": null, "dateTime": value, "timeZone": times.time_zone }),
        };
        body["start"] = moment(&times.start);
        body["end"] = moment(&times.end);
    }
    body
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or("").into()
}

fn read_calendar(item: &Value) -> Option<Calendar> {
    let name = item["summaryOverride"].as_str().or(item["summary"].as_str());
    Some(Calendar {
        id: item["id"].as_str()?.into(),
        name: name.unwrap_or("Calendar").into(),
        color: item["backgroundColor"].as_str().unwrap_or("#888888").into(),
        can_edit: matches!(item["accessRole"].as_str(), Some("owner" | "writer")),
        is_primary: item["primary"] == true,
        shown: item["selected"] == true || item["primary"] == true,
    })
}

/// Google Calendar's event colors, by the number the API uses for each.
fn event_color(id: &str) -> &'static str {
    match id {
        "1" => "#7986cb", // Lavender
        "2" => "#33b679", // Sage
        "3" => "#8e24aa", // Grape
        "4" => "#e67c73", // Flamingo
        "5" => "#f6bf26", // Banana
        "6" => "#f4511e", // Tangerine
        "7" => "#039be5", // Peacock
        "8" => "#616161", // Graphite
        "9" => "#3f51b5", // Blueberry
        "10" => "#0b8043", // Basil
        "11" => "#d50000", // Tomato
        _ => "",
    }
}

/// Turns Google's event into ours. Skips cancelled events and declined invitations.
pub const ANSWERS: [&str; 3] = ["accepted", "tentative", "declined"];

/// The guest list with the user's own answer changed, ready to send. None when the user isn't a guest.
fn with_answer(event: &Value, answer: &str) -> Option<Value> {
    let mut guests = event["attendees"].as_array()?.clone();
    let me = guests.iter_mut().find(|g| g["self"] == true)?;
    me["responseStatus"] = json!(answer);
    Some(json!({ "attendees": guests }))
}

fn read_event(calendar: &Calendar, item: &Value) -> Option<Event> {
    let guests = item["attendees"].as_array();
    let me = guests.and_then(|guests| guests.iter().find(|g| g["self"] == true));
    let response = me.and_then(|g| g["responseStatus"].as_str());
    let declined = response == Some("declined");
    if item["status"] == "cancelled" || declined {
        return None;
    }
    let all_day = item["start"]["date"].is_string();
    let field = if all_day { "date" } else { "dateTime" };
    // Birthdays, working locations and similar can't be changed like normal events.
    let is_normal = matches!(item["eventType"].as_str(), None | Some("default"));
    let is_mine = item["organizer"].is_null()
        || item["organizer"]["self"] == true
        || item["guestsCanModify"] == true;
    Some(Event {
        calendar_id: calendar.id.clone(),
        id: item["id"].as_str()?.into(),
        title: text(&item["summary"]),
        starts: item["start"][field].as_str()?.into(),
        ends: item["end"][field].as_str()?.into(),
        all_day,
        location: text(&item["location"]),
        link: text(&item["htmlLink"]),
        etag: text(&item["etag"]),
        repeats: item["recurringEventId"].is_string(),
        has_guests: guests.is_some_and(|guests| !guests.is_empty()),
        can_edit: calendar.can_edit && is_normal && is_mine,
        // The organizer's own event is no invitation, whatever the guest list says.
        response: if item["organizer"]["self"] == true { None } else { response.map(Into::into) },
        color: event_color(item["colorId"].as_str().unwrap_or("")).into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answering_changes_only_my_own_answer() {
        let event = json!({ "attendees": [
            { "email": "boss@example.com", "responseStatus": "accepted", "organizer": true },
            { "email": "me@example.com", "self": true, "responseStatus": "needsAction" },
            { "email": "other@example.com", "responseStatus": "declined" }
        ]});
        let body = with_answer(&event, "tentative").unwrap();
        let guests = body["attendees"].as_array().unwrap();
        assert_eq!(guests.len(), 3);
        assert_eq!(guests[1]["responseStatus"], "tentative");
        assert_eq!(guests[0]["responseStatus"], "accepted");
        assert_eq!(guests[2]["responseStatus"], "declined");
        assert!(with_answer(&json!({ "attendees": [{ "email": "x@example.com" }] }), "accepted").is_none());
        assert!(with_answer(&json!({}), "accepted").is_none());
    }

    fn calendar() -> Calendar {
        read_calendar(&json!({
            "id": "me@example.com", "summary": "Me", "accessRole": "owner", "primary": true
        }))
        .unwrap()
    }

    #[test]
    fn only_accepts_the_answer_to_this_sign_in() {
        let read = |line| read_redirect(line, "abc");
        assert_eq!(read("GET /?state=abc&code=4%2Fxy HTTP/1.1\r\n"), Some(Ok("4/xy".into())));
        assert!(read("GET /?state=abc&error=access_denied HTTP/1.1").unwrap().is_err());
        for other in [
            "GET /?state=other&code=1 HTTP/1.1",
            "GET /?code=1 HTTP/1.1",
            "GET /favicon.ico HTTP/1.1",
            "POST /?state=abc&code=1 HTTP/1.1",
            "",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }

    #[test]
    fn reads_timed_all_day_and_skipped_events() {
        let timed = json!({
            "id": "1", "summary": "Call", "eventType": "default", "organizer": { "self": true },
            "start": { "dateTime": "2026-12-05T10:00:00+01:00" },
            "end": { "dateTime": "2026-12-05T11:00:00+01:00" }, "recurringEventId": "r"
        });
        let event = read_event(&calendar(), &timed).unwrap();
        assert!(event.can_edit && event.repeats && !event.all_day && !event.has_guests);

        let birthday = json!({
            "id": "2", "eventType": "birthday",
            "start": { "date": "2026-12-05" }, "end": { "date": "2026-12-06" }
        });
        let event = read_event(&calendar(), &birthday).unwrap();
        assert!(event.all_day && !event.can_edit);

        let mut invited = timed.clone();
        invited["organizer"] = json!({ "email": "boss@example.com" });
        assert!(!read_event(&calendar(), &invited).unwrap().can_edit);
        invited["attendees"] = json!([{ "self": true, "responseStatus": "declined" }]);
        assert!(read_event(&calendar(), &invited).is_none());
        assert!(read_event(&calendar(), &json!({ "id": "3", "status": "cancelled" })).is_none());

        invited["attendees"] = json!([{ "email": "boss@example.com" }, { "self": true, "responseStatus": "needsAction" }]);
        invited["colorId"] = json!("11");
        let event = read_event(&calendar(), &invited).unwrap();
        assert_eq!((event.response.as_deref(), event.color.as_str()), (Some("needsAction"), "#d50000"));

        let mut own = timed.clone();
        own["attendees"] = json!([{ "self": true, "responseStatus": "needsAction", "organizer": true }]);
        own["colorId"] = json!("99");
        let event = read_event(&calendar(), &own).unwrap();
        assert_eq!((event.response, event.color.as_str()), (None, ""));
    }

    #[test]
    fn unchanged_times_are_not_sent() {
        let mut details = EventDetails { title: "A".into(), location: "".into(), times: None };
        assert!(event_body(&details).get("start").is_none());
        details.times = Some(Times {
            all_day: true,
            start: "2026-12-05".into(),
            end: "2026-12-06".into(),
            time_zone: "Europe/Rome".into(),
        });
        let body = event_body(&details);
        assert_eq!(body["start"]["date"], "2026-12-05");
        assert!(body["start"]["dateTime"].is_null());
    }

    #[test]
    fn calendar_ids_are_escaped_in_addresses() {
        let url = api_url(&["calendars", "en#holiday/x@group", "events"], &[]).unwrap();
        assert!(url.as_str().ends_with("/calendars/en%23holiday%2Fx@group/events"), "{url}");
    }
}
