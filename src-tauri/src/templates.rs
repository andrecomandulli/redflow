//! Templates (PC only): text that replaces a short keyword typed in any app, like Beeftext.
//! They live online, private to each person (supabase/migrations/20261211000001_templates.sql);
//! the local tables here are the layout of snapshots and backups. This file holds the rules
//! for keywords and names, reading and writing template files, and the commands the
//! Templates page calls. Typing a keyword in other apps is in expander.rs and typing.rs.

use crate::cloud;
use rusqlite::{Connection, Result as Sql};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

const MAX_KEYWORD: usize = 40;
const MAX_NAME: usize = 80;
const MAX_GROUP_NAME: usize = 40;
const MAX_BODY: usize = 20_000;
const MAX_HTML: usize = 200_000;

/// The tables, added in layout version 15 (see db::migrate).
pub const TABLES: &str = "
    CREATE TABLE template_groups (
        id       INTEGER PRIMARY KEY,
        name     TEXT NOT NULL UNIQUE COLLATE NOCASE,
        position INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE templates (
        id         INTEGER PRIMARY KEY,
        group_id   INTEGER REFERENCES template_groups (id) ON DELETE SET NULL,
        keyword    TEXT NOT NULL UNIQUE COLLATE NOCASE,
        name       TEXT NOT NULL DEFAULT '',
        body       TEXT NOT NULL DEFAULT '',
        html       TEXT,
        loose      INTEGER NOT NULL DEFAULT 0,
        enabled    INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
        updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );";

// --- Reading ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct Group {
    pub id: i64,
    pub name: String,
    /// How many templates are in it.
    pub count: i64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct Template {
    pub id: i64,
    pub group_id: Option<i64>,
    pub keyword: String,
    pub name: String,
    pub body: String,
    pub html: Option<String>,
    pub loose: bool,
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct Library {
    pub groups: Vec<Group>,
    pub templates: Vec<Template>,
}

/// Every group in order, and every template by keyword.
pub fn library(conn: &Connection) -> Sql<Library> {
    let mut stmt = conn.prepare(
        "SELECT g.id, g.name, (SELECT count(*) FROM templates t WHERE t.group_id = g.id)
         FROM template_groups g ORDER BY g.position, g.name COLLATE NOCASE",
    )?;
    let groups = stmt
        .query_map([], |r| Ok(Group { id: r.get(0)?, name: r.get(1)?, count: r.get(2)? }))?
        .collect::<Sql<_>>()?;
    let mut stmt = conn.prepare(
        "SELECT id, group_id, keyword, name, body, html, loose, enabled FROM templates ORDER BY keyword COLLATE NOCASE",
    )?;
    let templates = stmt
        .query_map([], |r| {
            Ok(Template {
                id: r.get(0)?,
                group_id: r.get(1)?,
                keyword: r.get(2)?,
                name: r.get(3)?,
                body: r.get(4)?,
                html: r.get(5)?,
                loose: r.get(6)?,
                enabled: r.get(7)?,
            })
        })?
        .collect::<Sql<_>>()?;
    Ok(Library { groups, templates })
}

// --- Rules -----------------------------------------------------------------------------

/// A keyword: 1 to 40 characters with no spaces. Not case sensitive.
pub fn check_keyword(keyword: &str) -> Result<String, String> {
    let keyword = keyword.trim();
    if keyword.is_empty() {
        Err("Give the template a keyword.".into())
    } else if keyword.chars().any(char::is_whitespace) {
        Err("A keyword can't have spaces in it.".into())
    } else if keyword.chars().count() > MAX_KEYWORD {
        Err(format!("Keep the keyword to {MAX_KEYWORD} characters or fewer."))
    } else {
        Ok(keyword.into())
    }
}

/// An optional name, on one line, up to 80 characters.
pub fn check_name(name: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > MAX_NAME {
        Err(format!("Keep the name to {MAX_NAME} characters or fewer."))
    } else {
        Ok(name)
    }
}

pub fn check_group_name(name: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        Err("Give the group a name.".into())
    } else if name.chars().count() > MAX_GROUP_NAME {
        Err(format!("Keep the group name to {MAX_GROUP_NAME} characters or fewer."))
    } else {
        Ok(name)
    }
}

/// What the Templates page sends to add or change a template.
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub keyword: String,
    #[serde(default)]
    pub name: String,
    pub group_id: Option<i64>,
    #[serde(default)]
    pub body: String,
    /// The text with formatting, or None when it has none.
    pub html: Option<String>,
    #[serde(default)]
    pub loose: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// The row to save, once the details are checked.
pub fn checked(details: &Details) -> Result<Value, String> {
    if details.body.chars().count() > MAX_BODY {
        return Err(format!("Keep a template to {MAX_BODY} characters or fewer."));
    }
    let html = details.html.as_deref().filter(|h| !h.trim().is_empty());
    if html.is_some_and(|h| h.len() > MAX_HTML) {
        return Err("This template has too much formatting to save. Try making it shorter.".into());
    }
    Ok(json!({
        "keyword": check_keyword(&details.keyword)?,
        "name": check_name(&details.name)?,
        "group_id": details.group_id,
        "body": details.body,
        "html": html,
        "loose": details.loose,
        "enabled": details.enabled,
    }))
}

// --- Files -----------------------------------------------------------------------------

/// One template read from a file, ready to import.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct Row {
    pub keyword: String,
    pub name: String,
    pub body: String,
    pub html: Option<String>,
    pub loose: bool,
    pub enabled: bool,
    /// The group it was in, when the file says.
    pub group: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct FileContents {
    pub rows: Vec<Row>,
    /// Lines left out, and why.
    pub skipped: Vec<String>,
    /// Whether the file says which group each template is in.
    pub has_groups: bool,
}

/// Reads a template file: Redflow's own (.json), Beeftext's (.json), or a CSV of keyword,
/// text, name (Beeftext's and TextExpander's CSV, with no header row).
pub fn read_file(name: &str, text: &str) -> Result<FileContents, String> {
    let text = text.trim_start_matches('\u{feff}');
    let found = if name.to_lowercase().ends_with(".json") || text.trim_start().starts_with('{') {
        from_json(text)?
    } else {
        from_csv(text)?
    };
    let mut read = FileContents { rows: Vec::new(), skipped: Vec::new(), has_groups: false };
    for (place, row) in found {
        match check_row(row) {
            Ok(row) => {
                read.has_groups |= row.group.is_some();
                read.rows.push(row);
            }
            Err(why) => read.skipped.push(format!("{place}: {why}")),
        }
    }
    if read.rows.is_empty() && read.skipped.is_empty() {
        return Err("That file has no templates in it.".into());
    }
    Ok(read)
}

fn check_row(mut row: Row) -> Result<Row, String> {
    row.keyword = check_keyword(&row.keyword)?;
    row.name = row.name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect();
    if row.body.chars().count() > MAX_BODY {
        return Err("the text is too long".into());
    }
    if row.html.as_ref().is_some_and(|h| h.trim().is_empty() || h.len() > MAX_HTML) {
        row.html = None;
    }
    row.group = row.group.as_deref().and_then(|g| check_group_name(g).ok());
    Ok(row)
}

/// Rows of a CSV file: keyword, text, name. Quotes may wrap a field, and a quoted field may
/// have commas and line breaks in it.
fn from_csv(text: &str) -> Result<Vec<(String, Row)>, String> {
    let mut rows = Vec::new();
    for (line, fields) in csv_records(text)? {
        if fields.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        let place = format!("Line {line}");
        if line == 1 && fields.first().is_some_and(|f| f.trim().eq_ignore_ascii_case("keyword")) {
            continue; // a header row
        }
        if fields.len() < 2 {
            rows.push((place, Row { keyword: String::new(), ..blank() }));
            continue;
        }
        rows.push((
            place,
            Row {
                keyword: fields[0].clone(),
                body: fields[1].replace("\r\n", "\n"),
                name: fields.get(2).cloned().unwrap_or_default(),
                ..blank()
            },
        ));
    }
    Ok(rows)
}

fn blank() -> Row {
    Row { keyword: String::new(), name: String::new(), body: String::new(), html: None, loose: false, enabled: true, group: None }
}

/// Splits CSV text into records, each with the line it starts on.
fn csv_records(text: &str) -> Result<Vec<(usize, Vec<String>)>, String> {
    let mut records = Vec::new();
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut line = 1;
    let mut starts = 1;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                '\n' => {
                    line += 1;
                    field.push('\n');
                }
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => fields.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                fields.push(std::mem::take(&mut field));
                records.push((starts, std::mem::take(&mut fields)));
                line += 1;
                starts = line;
            }
            _ => field.push(c),
        }
    }
    if quoted {
        return Err(format!("Line {starts} opens a quote that never closes, so the file couldn't be read."));
    }
    if !field.is_empty() || !fields.is_empty() {
        fields.push(field);
        records.push((starts, fields));
    }
    Ok(records)
}

/// Redflow's own file ({"templates": [...], "groups": [...]}) or Beeftext's ({"combos": [...]}).
fn from_json(text: &str) -> Result<Vec<(String, Row)>, String> {
    let file: Value = serde_json::from_str(text).map_err(|_| "That file isn't a template file Redflow can read.".to_string())?;
    if let Some(templates) = file["templates"].as_array() {
        return Ok(templates
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    format!("Template {}", i + 1),
                    Row {
                        keyword: text_of(&t["keyword"]),
                        name: text_of(&t["name"]),
                        body: text_of(&t["body"]),
                        html: t["html"].as_str().map(String::from),
                        loose: t["loose"].as_bool().unwrap_or(false),
                        enabled: t["enabled"].as_bool().unwrap_or(true),
                        group: t["group"].as_str().map(String::from),
                    },
                )
            })
            .collect());
    }
    if let Some(combos) = file["combos"].as_array() {
        // Beeftext's groups are named by an id in the backup file; its export has none.
        let groups: HashMap<String, String> = file["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| Some((g["uuid"].as_str()?.to_string(), g["name"].as_str()?.to_string())))
            .collect();
        return Ok(combos
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let loose = c["matchingMode"].as_i64() == Some(1) || c["matchingMode"].as_str() == Some("loose");
                (
                    format!("Combo {}", i + 1),
                    Row {
                        keyword: text_of(&c["keyword"]),
                        name: text_of(&c["name"]),
                        body: text_of(&c["snippet"]),
                        loose,
                        enabled: c["enabled"].as_bool().unwrap_or(true),
                        group: c["group"].as_str().and_then(|id| groups.get(id).cloned()),
                        ..blank()
                    },
                )
            })
            .collect());
    }
    Err("That file isn't a template file Redflow can read.".into())
}

fn text_of(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Templates as a CSV file: keyword, text, name. Formatting isn't kept.
pub fn to_csv(templates: &[&Template]) -> String {
    let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    templates
        .iter()
        .map(|t| format!("{},{},{}\r\n", quote(&t.keyword), quote(&t.body.replace('\n', "\r\n")), quote(&t.name)))
        .collect()
}

/// Templates as Redflow's own file, formatting and groups kept.
pub fn to_json(library: &Library, templates: &[&Template]) -> String {
    let group_name = |id: Option<i64>| id.and_then(|id| library.groups.iter().find(|g| g.id == id)).map(|g| g.name.clone());
    let mut used: Vec<String> = templates.iter().filter_map(|t| group_name(t.group_id)).collect();
    used.dedup();
    let groups: Vec<Value> = library.groups.iter().filter(|g| used.contains(&g.name)).map(|g| json!({ "name": g.name })).collect();
    let file = json!({
        "format": "Redflow templates",
        "version": 1,
        "groups": groups,
        "templates": templates.iter().map(|t| json!({
            "keyword": t.keyword, "name": t.name, "group": group_name(t.group_id),
            "body": t.body, "html": t.html, "loose": t.loose, "enabled": t.enabled,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

// --- Commands --------------------------------------------------------------------------

/// Tells every window, so the Templates page loads them again, and gives the typing watcher
/// the new list.
fn changed(app: &AppHandle) {
    let _ = app.emit("templates-changed", ());
    #[cfg(windows)]
    {
        let app = app.clone();
        std::thread::spawn(move || ready::refresh(&app));
    }
}

// --- Settings, kept on each PC -----------------------------------------------------------

const SETTINGS_KEY: &str = "templates_settings";
const MAX_DELIMITER: usize = 5;
const MAX_APPS: usize = 100;

/// The on/off switch, emoji and the app lists, from the Templates page.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateSettings {
    pub on: bool,
    pub emoji: bool,
    pub left: String,
    pub right: String,
    /// Apps where nothing is swapped in.
    pub off_in: Vec<String>,
    /// Apps where emoji aren't swapped in.
    pub emoji_off_in: Vec<String>,
    /// When a typed keyword is swapped: "instant", or after a key like "ctrl+space"
    /// (expander::TRIGGERS). Emoji are always swapped as soon as they're typed.
    pub trigger: String,
}

impl Default for TemplateSettings {
    fn default() -> Self {
        Self {
            on: true,
            emoji: true,
            left: ":".into(),
            right: ":".into(),
            off_in: Vec::new(),
            emoji_off_in: Vec::new(),
            trigger: "instant".into(),
        }
    }
}

/// Trims the lists (one app per line, no repeats) and checks the emoji delimiters.
fn tidy_settings(mut settings: TemplateSettings) -> Result<TemplateSettings, String> {
    let tidy_list = |list: Vec<String>| -> Vec<String> {
        let mut kept: Vec<String> = Vec::new();
        for app in list.iter().map(|a| a.trim()).filter(|a| !a.is_empty()) {
            if !kept.iter().any(|k| k.eq_ignore_ascii_case(app)) {
                kept.push(app.to_string());
            }
        }
        kept.truncate(MAX_APPS);
        kept
    };
    settings.off_in = tidy_list(settings.off_in);
    settings.emoji_off_in = tidy_list(settings.emoji_off_in);
    if crate::expander::trigger_key(&settings.trigger).is_none() {
        return Err("Pick when a template goes in from the list.".into());
    }
    settings.left = settings.left.trim().to_string();
    settings.right = settings.right.trim().to_string();
    for delimiter in [&settings.left, &settings.right] {
        if delimiter.is_empty() || delimiter.chars().count() > MAX_DELIMITER {
            return Err(format!("Emoji need 1 to {MAX_DELIMITER} characters before and after the name."));
        }
        if delimiter.chars().any(|c| c.is_alphanumeric() || c == '_' || c.is_whitespace()) {
            return Err("Use symbols (like : or ;) before and after emoji names, not letters, numbers or spaces.".into());
        }
    }
    Ok(settings)
}

pub fn read_settings(app: &AppHandle) -> TemplateSettings {
    crate::local(app, |conn| crate::settings::get(conn, SETTINGS_KEY).map_err(|e| e.to_string()))
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Hands the settings to the keyboard watcher and the tray menu.
pub fn apply_settings(app: &AppHandle) {
    let settings = read_settings(app);
    #[cfg(windows)]
    crate::typing::set_rules(crate::typing::Rules {
        on: settings.on,
        emoji: settings.emoji,
        left: settings.left.clone(),
        right: settings.right.clone(),
        off_in: settings.off_in.clone(),
        emoji_off_in: settings.emoji_off_in.clone(),
        trigger: crate::expander::trigger_key(&settings.trigger).flatten(),
    });
    #[cfg(desktop)]
    crate::tray::templates_on(app, settings.on);
    let _ = app.emit("template-settings-changed", settings);
}

fn save_settings(app: &AppHandle, settings: TemplateSettings) -> Result<TemplateSettings, String> {
    let settings = tidy_settings(settings)?;
    let text = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    crate::local(app, |conn| crate::settings::set(conn, SETTINGS_KEY, Some(&text)).map_err(|e| e.to_string()))?;
    apply_settings(app);
    Ok(settings)
}

/// Turns templates on or off (the tray menu's item).
pub fn switch(app: &AppHandle) {
    let mut settings = read_settings(app);
    settings.on = !settings.on;
    let _ = save_settings(app, settings);
}

#[tauri::command]
pub fn template_settings(app: AppHandle) -> TemplateSettings {
    read_settings(&app)
}

#[tauri::command]
pub fn set_template_settings(app: AppHandle, settings: TemplateSettings) -> Result<TemplateSettings, String> {
    save_settings(&app, settings)
}


/// Keeps the typing watcher's templates ready on this PC: loaded at start, after each change
/// and every few minutes (for changes made on another PC), with a copy in the app's folder so
/// templates work at once, and offline. The copy is removed when the person signs out.
#[cfg(windows)]
pub mod ready {
    use super::{Library, load};
    use crate::expander::Entry;
    use std::path::PathBuf;
    use std::time::Duration;
    use tauri::{AppHandle, Manager};

    const EVERY: Duration = Duration::from_secs(5 * 60);

    /// The templates as last loaded, for the picker.
    static LIBRARY: std::sync::RwLock<Option<Library>> = std::sync::RwLock::new(None);

    /// One template in the picker.
    #[derive(serde::Serialize)]
    pub struct Pick {
        pub id: i64,
        pub keyword: String,
        pub name: String,
        pub body: String,
        pub group: Option<String>,
    }

    fn keep(library: Library) {
        crate::typing::set_entries(entries(&library));
        if let Ok(mut kept) = LIBRARY.write() {
            *kept = Some(library);
        }
    }

    /// The templates that are on, for the picker, without going online.
    pub fn picks() -> Vec<Pick> {
        let Ok(kept) = LIBRARY.read() else { return Vec::new() };
        let Some(library) = kept.as_ref() else { return Vec::new() };
        library
            .templates
            .iter()
            .filter(|t| t.enabled)
            .map(|t| Pick {
                id: t.id,
                keyword: t.keyword.clone(),
                name: t.name.clone(),
                body: t.body.clone(),
                group: t.group_id.and_then(|g| library.groups.iter().find(|x| x.id == g)).map(|g| g.name.clone()),
            })
            .collect()
    }

    pub fn entry(id: i64) -> Option<Entry> {
        let kept = LIBRARY.read().ok()?;
        let library = kept.as_ref()?;
        entries(library).into_iter().zip(&library.templates).find(|(_, t)| t.id == id).map(|(e, _)| e)
    }

    fn copy_path(app: &AppHandle) -> Option<PathBuf> {
        app.path().app_data_dir().ok().map(|dir| dir.join("templates-copy.json"))
    }

    pub fn entries(library: &Library) -> Vec<Entry> {
        library
            .templates
            .iter()
            .map(|t| Entry {
                keyword: t.keyword.clone(),
                body: t.body.clone(),
                html: t.html.clone(),
                loose: t.loose,
                enabled: t.enabled,
            })
            .collect()
    }

    pub fn start(app: AppHandle) {
        if let Some(saved) = copy_path(&app).and_then(|p| std::fs::read_to_string(p).ok()) {
            if let Ok(library) = serde_json::from_str::<Library>(&saved) {
                keep(library);
            }
        }
        super::apply_settings(&app);
        crate::typing::start(app.clone());
        std::thread::spawn(move || loop {
            refresh(&app);
            std::thread::sleep(EVERY);
        });
    }

    pub fn refresh(app: &AppHandle) {
        let Ok(library) = load(&app.state::<crate::account::Account>()) else { return };
        if let (Some(path), Ok(text)) = (copy_path(app), serde_json::to_string(&library)) {
            let _ = std::fs::write(path, text);
        }
        keep(library);
    }

    pub fn forget(app: &AppHandle) {
        crate::typing::set_entries(Vec::new());
        if let Ok(mut kept) = LIBRARY.write() {
            *kept = None;
        }
        if let Some(path) = copy_path(app) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn sql_error(e: rusqlite::Error) -> String {
    e.to_string()
}

fn load(online: &crate::account::Account) -> Result<Library, String> {
    library(&cloud::snapshot(online, &["template_groups", "templates"])?).map_err(sql_error)
}

#[tauri::command]
pub async fn list_templates(app: AppHandle) -> Result<Library, String> {
    cloud::run(&app, load).await
}

/// Adds a template and returns its id.
#[tauri::command]
pub async fn add_template(app: AppHandle, details: Details) -> Result<i64, String> {
    let row = checked(&details)?;
    let id = cloud::run(&app, move |online| cloud::insert_returning_id(online, "templates", row)).await?;
    changed(&app);
    Ok(id)
}

#[tauri::command]
pub async fn update_template(app: AppHandle, id: i64, details: Details) -> Result<(), String> {
    let row = checked(&details)?;
    cloud::run(&app, move |online| cloud::change(online, "templates", id, row)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn delete_template(app: AppHandle, id: i64) -> Result<(), String> {
    cloud::run(&app, move |online| cloud::remove(online, "templates", id)).await?;
    changed(&app);
    Ok(())
}

/// Adds a group at the end and returns its id.
#[tauri::command]
pub async fn add_template_group(app: AppHandle, name: String) -> Result<i64, String> {
    let name = check_group_name(&name)?;
    let id = cloud::run(&app, move |online| {
        let count = load(online)?.groups.len();
        cloud::insert_returning_id(online, "template_groups", json!({ "name": name, "position": count }))
    })
    .await?;
    changed(&app);
    Ok(id)
}

#[tauri::command]
pub async fn rename_template_group(app: AppHandle, id: i64, name: String) -> Result<(), String> {
    let name = check_group_name(&name)?;
    cloud::run(&app, move |online| cloud::change(online, "template_groups", id, json!({ "name": name }))).await?;
    changed(&app);
    Ok(())
}

/// Deletes a group; its templates stay, with no group.
#[tauri::command]
pub async fn delete_template_group(app: AppHandle, id: i64) -> Result<(), String> {
    cloud::run(&app, move |online| cloud::remove(online, "template_groups", id)).await?;
    changed(&app);
    Ok(())
}

/// Asks which file to import and reads it. None when the person cancels.
#[tauri::command]
pub async fn read_template_file(app: AppHandle) -> Result<Option<(String, FileContents)>, String> {
    let Some(path) = pick_file(&app)? else { return Ok(None) };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let text = std::fs::read(&path).map_err(|e| format!("Could not open that file. {e}"))?;
    let text = String::from_utf8(text).map_err(|_| "That file isn't saved as UTF-8 text, so it can't be read.".to_string())?;
    let contents = read_file(&name, &text)?;
    Ok(Some((name, contents)))
}

/// Where imported templates go: one group (or none), or the groups the file names.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    pub group_id: Option<i64>,
    #[serde(default)]
    pub keep_file_groups: bool,
    #[serde(default)]
    pub replace: bool,
}

#[derive(Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Imported {
    pub added: i64,
    pub replaced: i64,
    pub kept: i64,
}

#[tauri::command]
pub async fn import_templates(app: AppHandle, rows: Vec<Row>, into: Destination) -> Result<Imported, String> {
    let rows = rows.into_iter().map(check_row).collect::<Result<Vec<_>, _>>()?;
    let done = cloud::run(&app, move |online| {
        // Rows by the group they go into: one batch each, so each lands whole or not at all.
        let mut batches: Vec<(Option<i64>, Vec<Value>)> = Vec::new();
        if into.keep_file_groups {
            let mut groups: HashMap<String, i64> =
                load(online)?.groups.into_iter().map(|g| (g.name.to_lowercase(), g.id)).collect();
            for row in &rows {
                let id = match &row.group {
                    None => None,
                    Some(name) => match groups.get(&name.to_lowercase()) {
                        Some(id) => Some(*id),
                        None => {
                            let id = cloud::insert_returning_id(
                                online,
                                "template_groups",
                                json!({ "name": name, "position": groups.len() }),
                            )?;
                            groups.insert(name.to_lowercase(), id);
                            Some(id)
                        }
                    },
                };
                match batches.iter_mut().find(|(g, _)| *g == id) {
                    Some((_, batch)) => batch.push(json!(row)),
                    None => batches.push((id, vec![json!(row)])),
                }
            }
        } else {
            batches.push((into.group_id, rows.iter().map(|r| json!(r)).collect()));
        }
        let mut total = Imported::default();
        for (group, batch) in batches {
            let done: Imported = cloud::call(
                online,
                "templates_import",
                json!({ "p_rows": batch, "p_group_id": group, "p_replace": into.replace }),
            )?;
            total.added += done.added;
            total.replaced += done.replaced;
            total.kept += done.kept;
        }
        Ok(total)
    })
    .await?;
    changed(&app);
    Ok(done)
}

/// Saves templates to a file the person picks: .json keeps formatting and groups, .csv is
/// plain text. `ids` are the ones to save, or every template when empty. None when cancelled.
#[tauri::command]
pub async fn export_templates(app: AppHandle, ids: Vec<i64>) -> Result<Option<String>, String> {
    let library = cloud::run(&app, load).await?;
    let chosen: Vec<&Template> =
        library.templates.iter().filter(|t| ids.is_empty() || ids.contains(&t.id)).collect();
    if chosen.is_empty() {
        return Err("There are no templates to export.".into());
    }
    let Some(path) = pick_save_place(&app)? else { return Ok(None) };
    let csv = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    let text = if csv { to_csv(&chosen) } else { to_json(&library, &chosen) };
    write(&path, &text)?;
    Ok(Some(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
}

#[cfg(desktop)]
fn pick_file(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    match app.dialog().file().set_title("Import templates").add_filter("Template files", &["csv", "json", "txt"]).blocking_pick_file() {
        Some(picked) => picked.into_path().map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

#[cfg(desktop)]
fn pick_save_place(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app
        .dialog()
        .file()
        .set_title("Export templates")
        .set_file_name("Redflow templates.json")
        .add_filter("Redflow file, keeps formatting (.json)", &["json"])
        .add_filter("CSV, plain text (.csv)", &["csv"]);
    match dialog.blocking_save_file() {
        Some(picked) => picked.into_path().map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// Templates are only in Redflow for PC.
#[cfg(mobile)]
fn pick_file(_app: &AppHandle) -> Result<Option<PathBuf>, String> {
    Err(crate::phone::PC_ONLY.into())
}

#[cfg(mobile)]
fn pick_save_place(_app: &AppHandle) -> Result<Option<PathBuf>, String> {
    Err(crate::phone::PC_ONLY.into())
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("Could not save the file. {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_tidied_and_checked() {
        let given = TemplateSettings {
            off_in: vec![" KeePass.exe ".into(), "".into(), "keepass.exe".into(), "*bank*".into()],
            left: " : ".into(),
            ..Default::default()
        };
        let tidy = tidy_settings(given).unwrap();
        assert_eq!(tidy.off_in, vec!["KeePass.exe", "*bank*"]);
        assert_eq!(tidy.left, ":");
        for (left, right) in [("", ":"), (":", "abc"), ("::::::", ":"), (": :", ":")] {
            let settings = TemplateSettings { left: left.into(), right: right.into(), ..Default::default() };
            assert!(tidy_settings(settings).is_err(), "{left} {right}");
        }
        // Saved settings missing newer fields still load, with the defaults.
        let old: TemplateSettings = serde_json::from_str(r#"{"on":false}"#).unwrap();
        assert!(!old.on && old.emoji && old.left == ":");
        assert_eq!(old.trigger, "instant");
        // The trigger must be one Redflow knows.
        for trigger in ["ctrl+space", "shift+space", "space", "tab", "instant"] {
            assert!(tidy_settings(TemplateSettings { trigger: trigger.into(), ..Default::default() }).is_ok(), "{trigger}");
        }
        assert!(tidy_settings(TemplateSettings { trigger: "f13".into(), ..Default::default() }).is_err());
        assert_eq!(crate::expander::trigger_key("ctrl+space"), Some(Some((0x20, true, false))));
        assert_eq!(crate::expander::trigger_key("instant"), Some(None));
    }

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn
    }

    #[test]
    fn keywords_names_and_groups_follow_the_rules() {
        assert_eq!(check_keyword("  /sig "), Ok("/sig".into()));
        assert!(check_keyword("").is_err());
        assert!(check_keyword("two words").is_err());
        assert!(check_keyword("tab\there").is_err());
        assert!(check_keyword(&"x".repeat(41)).is_err());
        assert_eq!(check_keyword(&"é".repeat(40)).map(|k| k.chars().count()), Ok(40));
        assert_eq!(check_name("  Email \n signature "), Ok("Email signature".into()));
        assert!(check_name(&"n".repeat(81)).is_err());
        assert!(check_group_name("   ").is_err());
        assert_eq!(check_group_name(" Work  stuff "), Ok("Work stuff".into()));
    }

    #[test]
    fn details_are_checked_before_saving() {
        let details = Details {
            keyword: " /ty ".into(),
            name: "Thanks".into(),
            group_id: Some(3),
            body: "Thank you!".into(),
            html: Some("  ".into()),
            loose: true,
            enabled: false,
        };
        let row = checked(&details).unwrap();
        assert_eq!(row["keyword"], "/ty");
        assert_eq!(row["html"], Value::Null, "blank formatting is saved as none");
        assert_eq!((row["loose"].as_bool(), row["enabled"].as_bool()), (Some(true), Some(false)));
        let long = Details { body: "x".repeat(MAX_BODY + 1), ..details.clone() };
        assert!(checked(&long).is_err());
        let spaced = Details { keyword: "a b".into(), ..details };
        assert!(checked(&spaced).is_err());
    }

    #[test]
    fn the_library_reads_from_a_copy() {
        let conn = test_db();
        conn.execute_batch(
            "INSERT INTO template_groups (id, name, position) VALUES (1, 'Work', 1), (2, 'Emails', 0);
             INSERT INTO templates (id, group_id, keyword, name, body, html, loose, enabled)
             VALUES (10, 2, '/sig', 'Signature', 'Best', '<p>Best</p>', 0, 1),
                    (11, NULL, '/Addr', '', '12 Main St', NULL, 1, 0),
                    (12, 2, '/ty', 'Thanks', 'Thank you', NULL, 0, 1);",
        )
        .unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib.groups.iter().map(|g| (g.name.as_str(), g.count)).collect::<Vec<_>>(), [("Emails", 2), ("Work", 0)]);
        assert_eq!(lib.templates.iter().map(|t| t.keyword.as_str()).collect::<Vec<_>>(), ["/Addr", "/sig", "/ty"]);
        assert_eq!((lib.templates[0].loose, lib.templates[0].enabled), (true, false));
        // A deleted group leaves its templates without one.
        conn.execute("DELETE FROM template_groups WHERE id = 2", []).unwrap();
        assert!(library(&conn).unwrap().templates.iter().all(|t| t.group_id.is_none()));
        // Keywords are one of each, whatever the case.
        assert!(conn.execute("INSERT INTO templates (keyword) VALUES ('/SIG')", []).is_err());
    }

    #[test]
    fn reads_csv_like_beeftext_and_textexpander() {
        let text = "\u{feff}/sig,\"Best regards,\r\nRed\",Signature\r\n\r\n\"/q\",\"She said \"\"hi\"\"\",\n/bad key,x,y\n/one\n/ty,Thanks\n";
        let read = read_file("combos.csv", text).unwrap();
        assert_eq!(read.rows.len(), 3);
        assert_eq!(read.rows[0], Row { keyword: "/sig".into(), name: "Signature".into(), body: "Best regards,\nRed".into(), ..blank() });
        assert_eq!(read.rows[1].body, "She said \"hi\"");
        assert_eq!((read.rows[2].keyword.as_str(), read.rows[2].name.as_str()), ("/ty", ""));
        assert_eq!(read.skipped, ["Line 5: A keyword can't have spaces in it.", "Line 6: Give the template a keyword."]);
        assert!(!read.has_groups);
        // A header row is skipped; an unclosed quote is reported.
        assert_eq!(read_file("a.csv", "keyword,snippet,name\n/a,b,c").unwrap().rows.len(), 1);
        assert!(read_file("a.csv", "/a,\"never closed").is_err());
        assert!(read_file("a.csv", "\n\n").is_err());
    }

    #[test]
    fn reads_redflow_and_beeftext_json() {
        let ours = r#"{"format":"Redflow templates","version":1,"groups":[{"name":"Emails"}],
            "templates":[{"keyword":"/sig","name":"Sig","group":"Emails","body":"Best","html":"<p><b>Best</b></p>","loose":true,"enabled":false},
                         {"keyword":"/x","body":"x"}]}"#;
        let read = read_file("mine.json", ours).unwrap();
        assert!(read.has_groups);
        assert_eq!(read.rows[0].group.as_deref(), Some("Emails"));
        assert_eq!(read.rows[0].html.as_deref(), Some("<p><b>Best</b></p>"));
        assert_eq!((read.rows[0].loose, read.rows[0].enabled), (true, false));
        assert_eq!((read.rows[1].group.as_deref(), read.rows[1].enabled), (None, true));

        let beeftext = r#"{"fileFormatVersion":8,"groups":[{"uuid":"g1","name":"Work"}],
            "combos":[{"keyword":"/mtg","name":"Meeting","snippet":"Can we meet?","matchingMode":1,"group":"g1","enabled":true},
                      {"keyword":"/a","snippet":"A","matchingMode":0}]}"#;
        let read = read_file("export.json", beeftext).unwrap();
        assert_eq!(read.rows[0].group.as_deref(), Some("Work"));
        assert!(read.rows[0].loose && !read.rows[1].loose);
        assert_eq!(read.rows[0].body, "Can we meet?");
        assert!(read_file("x.json", "{\"other\":1}").is_err());
        assert!(read_file("x.json", "not json {").is_err());
    }

    #[test]
    fn files_written_read_back_the_same() {
        let conn = test_db();
        conn.execute_batch(
            "INSERT INTO template_groups (id, name) VALUES (1, 'Emails');
             INSERT INTO templates (id, group_id, keyword, name, body, html, loose)
             VALUES (10, 1, '/sig', 'Sig, \"main\"', 'Best,' || char(10) || 'Red', '<p>Best</p>', 1),
                    (11, NULL, '/x', '', 'x', NULL, 0);",
        )
        .unwrap();
        let lib = library(&conn).unwrap();
        let all: Vec<&Template> = lib.templates.iter().collect();

        let back = read_file("t.json", &to_json(&lib, &all)).unwrap();
        assert_eq!(back.rows.len(), 2);
        let sig = back.rows.iter().find(|r| r.keyword == "/sig").unwrap();
        assert_eq!((sig.group.as_deref(), sig.html.as_deref(), sig.loose), (Some("Emails"), Some("<p>Best</p>"), true));
        assert_eq!(sig.body, "Best,\nRed");

        let back = read_file("t.csv", &to_csv(&all)).unwrap();
        let sig = back.rows.iter().find(|r| r.keyword == "/sig").unwrap();
        assert_eq!((sig.name.as_str(), sig.body.as_str(), sig.html.as_deref()), ("Sig, \"main\"", "Best,\nRed", None));
    }
}
