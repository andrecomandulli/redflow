//! Typing templates, the part that needs no Windows: finding a keyword at the end of what
//! was typed, and turning a template into steps (paste this, press that key, wait), with
//! every variable worked out. `typing.rs` watches the keyboard and carries the steps out.

use std::cell::RefCell;
use std::collections::HashMap;

/// One template, as the typing watcher keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub keyword: String,
    pub body: String,
    pub html: Option<String>,
    pub loose: bool,
    pub enabled: bool,
}

/// The template whose keyword was just typed, if any. Strict keywords count only when typed
/// on their own (after a space, a new line, or nothing); loose ones also at the end of a
/// longer word. The longest keyword wins.
pub fn find<'a>(typed: &str, entries: &'a [Entry]) -> Option<&'a Entry> {
    entries
        .iter()
        .filter(|e| e.enabled && !e.keyword.is_empty() && typed.ends_with(&e.keyword))
        .filter(|e| {
            e.loose || typed[..typed.len() - e.keyword.len()].chars().last().is_none_or(char::is_whitespace)
        })
        .max_by_key(|e| e.keyword.chars().count())
}

/// The keys that can put a template in after its keyword, by the name the settings keep:
/// the Windows key code, and whether Ctrl and Shift are held. "instant" has none: a template
/// goes in as soon as its keyword is typed.
pub const TRIGGERS: [(&str, Option<(u16, bool, bool)>); 5] = [
    ("instant", None),
    ("ctrl+space", Some((0x20, true, false))),
    ("shift+space", Some((0x20, false, true))),
    ("space", Some((0x20, false, false))),
    ("tab", Some((0x09, false, false))),
];

/// The key for a trigger's name, or None for a name Redflow doesn't know.
pub fn trigger_key(name: &str) -> Option<Option<(u16, bool, bool)>> {
    TRIGGERS.iter().find(|(n, _)| *n == name).map(|(_, key)| *key)
}

/// What to do to put a template in.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Paste this text; `html` is the same with formatting, for apps that take it.
    Paste { text: String, html: Option<String> },
    /// Press these keys together (Windows key codes), this many times.
    Keys { keys: Vec<u16>, times: u32 },
    /// Wait this many thousandths of a second.
    Wait(u64),
    /// Move the cursor back this many characters, to where #{cursor} was.
    Back(usize),
}

/// A local date and time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Time {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub millis: u32,
}

/// What the computer gives the variables.
pub trait Machine {
    fn now(&self) -> Time;
    /// The date and the time as Windows writes them for this person.
    fn system_date(&self, time: &Time) -> String;
    fn system_time(&self, time: &Time) -> String;
    fn clipboard(&self) -> String;
    fn env(&self, name: &str) -> String;
    fn powershell(&self, path: &str) -> String;
    /// Asks the person for a word (#{input}); None if they cancel.
    fn ask(&self, question: &str) -> Option<String>;
}

/// How deep templates may use other templates, so two that use each other stop.
const MAX_DEPTH: usize = 8;
const MAX_WAIT: u64 = 60_000;

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Text(String),
    Keys(Vec<u16>, u32),
    Wait(u64),
    Cursor,
}

struct Cancelled;

struct Run<'a> {
    entries: &'a [Entry],
    machine: &'a dyn Machine,
    now: Time,
    /// Values already worked out, so the plain and formatted text agree and nothing is
    /// asked or run twice.
    known: RefCell<HashMap<String, String>>,
}

/// Turns a template into steps. None when the person cancelled a question.
pub fn steps(entry: &Entry, entries: &[Entry], machine: &dyn Machine) -> Option<Vec<Step>> {
    let run = Run { entries, machine, now: machine.now(), known: RefCell::new(HashMap::new()) };
    let plain = run.render(&entry.body, false, 0).ok()?;
    let html = match &entry.html {
        Some(html) => Some(run.render(html, true, 0).ok()?),
        None => None,
    };
    Some(assemble(&plain, html.as_deref()))
}

/// Joins the parts into steps. Keys and waits split the text; the formatted text is used
/// only when it splits the same way as the plain text.
fn assemble(plain: &[Part], html: Option<&[Part]>) -> Vec<Step> {
    let plain_pieces = pieces(plain);
    let html_pieces = html.map(pieces).filter(|h| h.len() == plain_pieces.len());
    let mut steps = Vec::new();
    let last = plain_pieces.len().saturating_sub(1);
    let mut back = 0;
    for (i, piece) in plain_pieces.iter().enumerate() {
        match piece {
            Piece::Text(text) => {
                let (text, after) = take_cursor(text);
                if i == last {
                    back = after;
                }
                let html = html_pieces.as_ref().and_then(|h| match &h[i] {
                    Piece::Text(h) => Some(tidy_html(&take_cursor(h).0)),
                    _ => None,
                });
                if !text.is_empty() || html.as_deref().is_some_and(|h| !h.is_empty()) {
                    steps.push(Step::Paste { text, html });
                }
            }
            Piece::Keys(keys, times) => steps.push(Step::Keys { keys: keys.clone(), times: *times }),
            Piece::Wait(ms) => steps.push(Step::Wait(*ms)),
        }
    }
    if back > 0 {
        steps.push(Step::Back(back));
    }
    steps
}

const CURSOR: char = '\u{E000}';

enum Piece {
    Text(String),
    Keys(Vec<u16>, u32),
    Wait(u64),
}

fn pieces(parts: &[Part]) -> Vec<Piece> {
    let mut out = Vec::new();
    for part in parts {
        let text = match part {
            Part::Text(t) => t.clone(),
            Part::Cursor => CURSOR.to_string(),
            Part::Keys(keys, times) => {
                out.push(Piece::Keys(keys.clone(), *times));
                continue;
            }
            Part::Wait(ms) => {
                out.push(Piece::Wait(*ms));
                continue;
            }
        };
        match out.last_mut() {
            Some(Piece::Text(s)) => s.push_str(&text),
            _ => out.push(Piece::Text(text)),
        }
    }
    out
}

/// Takes the cursor mark out, and says how many characters come after it (a new line is one).
fn take_cursor(text: &str) -> (String, usize) {
    match text.find(CURSOR) {
        Some(at) => {
            let after = text[at + CURSOR.len_utf8()..].replace(CURSOR, "");
            (format!("{}{}", &text[..at], after), after.chars().filter(|c| *c != '\r').count())
        }
        None => (text.to_string(), 0),
    }
}

/// One paragraph goes in as part of the line it's typed in, not as a paragraph of its own;
/// empty paragraphs keep their height.
fn tidy_html(html: &str) -> String {
    let html = html.replace("<p></p>", "<p><br></p>");
    let inner = html.strip_prefix("<p>").and_then(|h| h.strip_suffix("</p>"));
    match inner {
        Some(inner) if !inner.contains("<p") && !inner.contains("</p>") => inner.to_string(),
        _ => html,
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\n', "<br>")
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

impl Run<'_> {
    fn render(&self, text: &str, html: bool, depth: usize) -> Result<Vec<Part>, Cancelled> {
        let mut parts = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find("#{") {
            let Some(len) = rest[start..].find('}') else { break };
            if start > 0 {
                parts.push(Part::Text(rest[..start].to_string()));
            }
            let raw = &rest[start..start + len + 1];
            let inside = &rest[start + 2..start + len];
            let inside = if html { unescape(inside) } else { inside.to_string() };
            match self.variable(&inside, html, depth)? {
                Some(found) => parts.extend(found),
                None => parts.push(Part::Text(raw.to_string())),
            }
            rest = &rest[start + len + 1..];
        }
        if !rest.is_empty() {
            parts.push(Part::Text(rest.to_string()));
        }
        Ok(parts)
    }

    /// Text found once and kept, so it's the same in the plain and formatted versions.
    fn remember(&self, key: &str, work: impl FnOnce() -> Option<String>) -> Result<String, Cancelled> {
        if let Some(known) = self.known.borrow().get(key) {
            return Ok(known.clone());
        }
        let value = work().ok_or(Cancelled)?;
        self.known.borrow_mut().insert(key.to_string(), value.clone());
        Ok(value)
    }

    /// What one variable turns into, or None to leave it as typed.
    fn variable(&self, inside: &str, html: bool, depth: usize) -> Result<Option<Vec<Part>>, Cancelled> {
        let (name, arg) = match inside.split_once(':') {
            Some((name, arg)) => (name, Some(arg)),
            None => (inside, None),
        };
        let text = |value: String| Ok(Some(vec![Part::Text(if html { escape(&value) } else { value })]));
        let m = self.machine;
        match (name, arg) {
            ("date", None) => text(self.remember(inside, || Some(m.system_date(&self.now)))?),
            ("time", None) => text(self.remember(inside, || Some(m.system_time(&self.now)))?),
            ("dateTime", _) => text(self.remember(inside, || Some(self.date_time(arg.unwrap_or(""))))?),
            ("clipboard", None) => text(self.remember(inside, || Some(m.clipboard()))?),
            ("cursor", None) => Ok(Some(vec![Part::Cursor])),
            ("input", _) => text(self.remember(inside, || m.ask(arg.unwrap_or("")))?),
            ("envVar", Some(var)) => text(self.remember(inside, || Some(m.env(var.trim())))?),
            ("powershell", Some(path)) => text(self.remember(inside, || Some(m.powershell(path.trim())))?),
            ("delay", Some(ms)) => Ok(ms.trim().parse::<u64>().ok().map(|ms| vec![Part::Wait(ms.min(MAX_WAIT))])),
            ("key", Some(arg)) => {
                let (key, times) = match arg.rsplit_once(':') {
                    Some((key, n)) if n.trim().parse::<u32>().is_ok() => (key, n.trim().parse().unwrap_or(1)),
                    _ => (arg, 1),
                };
                Ok(key_code(key).map(|code| vec![Part::Keys(vec![code], times.clamp(1, 100))]))
            }
            ("shortcut", Some(keys)) => Ok(shortcut(keys).map(|codes| vec![Part::Keys(codes, 1)])),
            ("combo" | "upper" | "lower" | "trim", Some(keyword)) => {
                let Some(other) = self.lookup(keyword.trim()) else { return Ok(None) };
                if depth >= MAX_DEPTH {
                    return Ok(None);
                }
                if name == "combo" {
                    return Ok(Some(match (&other.html, html) {
                        (Some(other_html), true) => self.render(&tidy_html(other_html), true, depth + 1)?,
                        (None, true) => self.render(&escape(&other.body), true, depth + 1)?,
                        _ => self.render(&other.body, false, depth + 1)?,
                    }));
                }
                // Changed text loses its formatting.
                let plain: String = self
                    .render(&other.body, false, depth + 1)?
                    .into_iter()
                    .filter_map(|p| if let Part::Text(t) = p { Some(t) } else { None })
                    .collect();
                text(match name {
                    "upper" => plain.to_uppercase(),
                    "lower" => plain.to_lowercase(),
                    _ => plain.trim().to_string(),
                })
            }
            _ => Ok(None),
        }
    }

    fn lookup(&self, keyword: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|e| e.keyword == keyword)
            .or_else(|| self.entries.iter().find(|e| e.keyword.eq_ignore_ascii_case(keyword)))
    }

    /// #{dateTime}, #{dateTime:format} or #{dateTime:+1d-2h:format}.
    fn date_time(&self, arg: &str) -> String {
        let (shift, format) = if arg.starts_with(['+', '-']) {
            match arg.split_once(':') {
                Some((shift, format)) => (shift, format),
                None => (arg, ""),
            }
        } else {
            ("", arg)
        };
        let time = shifted(self.now, shift);
        if format.is_empty() {
            format!("{} {}", self.machine.system_date(&time), self.machine.system_time(&time))
        } else {
            format_time(&time, format)
        }
    }
}

// --- Keys --------------------------------------------------------------------------------

/// The Windows key code for a key's name, like "tab", "enter", "f5" or "a".
pub fn key_code(name: &str) -> Option<u16> {
    let name = name.trim().to_ascii_lowercase();
    let code = match name.as_str() {
        "backspace" | "back" => 0x08,
        "tab" => 0x09,
        "enter" | "return" => 0x0D,
        "shift" => 0x10,
        "ctrl" | "control" => 0x11,
        "alt" => 0x12,
        "pause" => 0x13,
        "capslock" => 0x14,
        "escape" | "esc" => 0x1B,
        "space" => 0x20,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "printscreen" => 0x2C,
        "insert" | "ins" => 0x2D,
        "delete" | "del" => 0x2E,
        "win" | "windows" | "meta" => 0x5B,
        "menu" | "apps" => 0x5D,
        _ => {
            let mut chars = name.chars();
            match (chars.next(), chars.as_str()) {
                (Some(c), "") if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u16,
                (Some('f'), n) => match n.parse::<u16>() {
                    Ok(n @ 1..=24) => 0x6F + n,
                    _ => return None,
                },
                _ => return None,
            }
        }
    };
    Some(code)
}

/// The key codes for a shortcut like "Ctrl+Shift+A".
pub fn shortcut(keys: &str) -> Option<Vec<u16>> {
    keys.split('+').map(key_code).collect::<Option<Vec<_>>>().filter(|k| !k.is_empty())
}

// --- Dates -------------------------------------------------------------------------------

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Days since 1970-01-01.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(if m <= 2 { y - 1 } else { y });
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y as i32, m, d)
}

fn days_in_month(y: i32, m: u32) -> u32 {
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    (next - days_from_civil(y, m, 1)) as u32
}

/// Moves a time by a shift like "+1d", "-2w" or "+1M-3h" (y, M, w, d, h, m, s).
pub fn shifted(time: Time, shift: &str) -> Time {
    let mut t = time;
    let mut seconds: i64 = 0;
    let mut rest = shift.trim();
    while let Some(sign) = rest.chars().next().filter(|c| matches!(c, '+' | '-')) {
        let digits: String = rest[1..].chars().take_while(char::is_ascii_digit).collect();
        let Some(unit) = rest[1 + digits.len()..].chars().next() else { break };
        let Ok(n) = digits.parse::<i64>() else { break };
        let n = if sign == '-' { -n } else { n };
        match unit {
            'y' | 'M' => {
                let months = i64::from(t.year) * 12 + i64::from(t.month) - 1 + if unit == 'y' { n * 12 } else { n };
                t.year = months.div_euclid(12) as i32;
                t.month = months.rem_euclid(12) as u32 + 1;
                t.day = t.day.min(days_in_month(t.year, t.month));
            }
            'w' => seconds += n * 7 * 86_400,
            'd' => seconds += n * 86_400,
            'h' => seconds += n * 3_600,
            'm' => seconds += n * 60,
            's' => seconds += n,
            _ => break,
        }
        rest = &rest[1 + digits.len() + unit.len_utf8()..];
    }
    let total = days_from_civil(t.year, t.month, t.day) * 86_400
        + i64::from(t.hour * 3_600 + t.minute * 60 + t.second)
        + seconds;
    let (year, month, day) = civil_from_days(total.div_euclid(86_400));
    let secs = total.rem_euclid(86_400) as u32;
    Time { year, month, day, hour: secs / 3_600, minute: secs / 60 % 60, second: secs % 60, millis: t.millis }
}

/// Writes a time in a format like BeefText's: yyyy yy MMMM MMM MM M dddd ddd dd d HH H hh h
/// mm m ss s zzz AP ap, with 'quoted' text kept as is.
pub fn format_time(t: &Time, format: &str) -> String {
    let twelve = format.contains("AP") || format.contains("ap") || format.contains('A') || format.contains('a');
    let weekday = (days_from_civil(t.year, t.month, t.day) + 4).rem_euclid(7) as usize;
    let hour12 = if t.hour % 12 == 0 { 12 } else { t.hour % 12 };
    let chars: Vec<char> = format.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            // 'text' is written as is; '' is a single quote.
            let mut j = i + 1;
            if chars.get(j) == Some(&'\'') {
                out.push('\'');
                i += 2;
                continue;
            }
            while j < chars.len() && chars[j] != '\'' {
                out.push(chars[j]);
                j += 1;
            }
            i = j + 1;
            continue;
        }
        let run = chars[i..].iter().take_while(|&&x| x == c).count();
        let pad = |n: u32, w: usize| format!("{n:0w$}");
        let (text, used) = match (c, run) {
            ('y', 4..) => (format!("{:04}", t.year), 4),
            ('y', 2..) => (pad(t.year.rem_euclid(100) as u32, 2), 2),
            ('M', 4..) => (MONTHS[t.month as usize - 1].to_string(), 4),
            ('M', 3) => (MONTHS[t.month as usize - 1][..3].to_string(), 3),
            ('M', n) => (pad(t.month, n.min(2)), n.min(2)),
            ('d', 4..) => (DAYS[weekday].to_string(), 4),
            ('d', 3) => (DAYS[weekday][..3].to_string(), 3),
            ('d', n) => (pad(t.day, n.min(2)), n.min(2)),
            ('H', n) => (pad(t.hour, n.min(2)), n.min(2)),
            ('h', n) => (pad(if twelve { hour12 } else { t.hour }, n.min(2)), n.min(2)),
            ('m', n) => (pad(t.minute, n.min(2)), n.min(2)),
            ('s', n) => (pad(t.second, n.min(2)), n.min(2)),
            ('z', 3..) => (pad(t.millis, 3), 3),
            ('z', _) => (t.millis.to_string(), 1),
            ('A', _) if chars.get(i + 1) == Some(&'P') => ((if t.hour < 12 { "AM" } else { "PM" }).into(), 2),
            ('a', _) if chars.get(i + 1) == Some(&'p') => ((if t.hour < 12 { "am" } else { "pm" }).into(), 2),
            ('A', _) => ((if t.hour < 12 { "AM" } else { "PM" }).into(), 1),
            ('a', _) => ((if t.hour < 12 { "am" } else { "pm" }).into(), 1),
            _ => (c.to_string(), 1),
        };
        out.push_str(&text);
        i += used;
    }
    out
}

/// Whether an app's file name (like `KeePass.exe`) matches a line of an app list: the same
/// name whatever the case, where `*` stands for any letters and `?` for one. A line
/// without ".exe" or a wildcard also matches the name with ".exe" after it.
pub fn app_matches(pattern: &str, app: &str) -> bool {
    let pattern = pattern.trim().to_lowercase();
    let app = app.to_lowercase();
    if pattern.is_empty() {
        return false;
    }
    let plain = !pattern.contains(['*', '?', '.']);
    wildcard(&pattern.chars().collect::<Vec<_>>(), &app.chars().collect::<Vec<_>>())
        || (plain && app == format!("{pattern}.exe"))
}

fn wildcard(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => (0..=text.len()).any(|skip| wildcard(rest, &text[skip..])),
        Some(('?', rest)) => !text.is_empty() && wildcard(rest, &text[1..]),
        Some((c, rest)) => text.first() == Some(c) && wildcard(rest, &text[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_lists_match_file_names() {
        assert!(app_matches("keepass.exe", "KeePass.exe"));
        assert!(app_matches("KeePass", "keepass.exe"));
        assert!(app_matches("*pass*", "KeePassXC.exe"));
        assert!(app_matches("note?ad.exe", "notepad.exe"));
        assert!(!app_matches("keepass", "keepassxc.exe"));
        assert!(!app_matches("", "notepad.exe"));
        assert!(!app_matches("word.exe", "winword.exe"));
    }

    fn entry(keyword: &str, body: &str, loose: bool) -> Entry {
        Entry { keyword: keyword.into(), body: body.into(), html: None, loose, enabled: true }
    }

    struct Fake;
    impl Machine for Fake {
        fn now(&self) -> Time {
            Time { year: 2026, month: 1, day: 31, hour: 14, minute: 5, second: 9, millis: 7 }
        }
        fn system_date(&self, t: &Time) -> String {
            format!("{}/{}/{}", t.month, t.day, t.year)
        }
        fn system_time(&self, t: &Time) -> String {
            format!("{}:{:02}", t.hour, t.minute)
        }
        fn clipboard(&self) -> String {
            "copied <b>".into()
        }
        fn env(&self, name: &str) -> String {
            format!("env-{name}")
        }
        fn powershell(&self, path: &str) -> String {
            format!("ran {path}")
        }
        fn ask(&self, question: &str) -> Option<String> {
            (question != "cancel").then(|| format!("answer to {question}"))
        }
    }

    fn paste(text: &str) -> Step {
        Step::Paste { text: text.into(), html: None }
    }

    #[test]
    fn strict_keywords_need_a_space_before_them_and_loose_ones_do_not() {
        let entries = [entry("/sig", "", false), entry("ty", "", true), entry("off", "", false)];
        assert_eq!(find("/sig", &entries).unwrap().keyword, "/sig");
        assert_eq!(find("hello /sig", &entries).unwrap().keyword, "/sig");
        assert_eq!(find("line\n/sig", &entries).unwrap().keyword, "/sig");
        assert!(find("x/sig", &entries).is_none());
        assert!(find("/SIG", &entries).is_none(), "case matters");
        assert_eq!(find("pretty", &entries).unwrap().keyword, "ty");
        let mut off = entries.clone();
        off[0].enabled = false;
        assert!(find("/sig", &off).is_none());
        // The longest keyword wins.
        let both = [entry("g", "", true), entry("sig", "", true)];
        assert_eq!(find("sig", &both).unwrap().keyword, "sig");
    }

    #[test]
    fn plain_text_and_simple_variables() {
        let e = entry("k", "On #{date} at #{time}, #{clipboard} for #{envVar:USERNAME}: #{powershell:C:\\a.ps1}", false);
        assert_eq!(
            steps(&e, &[], &Fake).unwrap(),
            [paste("On 1/31/2026 at 14:05, copied <b> for env-USERNAME: ran C:\\a.ps1")]
        );
        // Unknown or unfinished variables stay as typed.
        let e = entry("k", "#{nope} #{date", false);
        assert_eq!(steps(&e, &[], &Fake).unwrap(), [paste("#{nope} #{date")]);
    }

    #[test]
    fn dates_in_any_format_and_shifted() {
        let now = Fake.now();
        assert_eq!(format_time(&now, "yyyy-MM-dd HH:mm:ss.zzz"), "2026-01-31 14:05:09.007");
        assert_eq!(format_time(&now, "dddd, MMMM d, yy h:mm AP"), "Saturday, January 31, 26 2:05 PM");
        assert_eq!(format_time(&now, "ddd d MMM 'at' H'h'"), "Sat 31 Jan at 14h");
        assert_eq!(format_time(&now, "''yy''"), "'26'");
        let t = |s| format_time(&shifted(now, s), "yyyy-MM-dd HH:mm");
        assert_eq!(t("+1d"), "2026-02-01 14:05");
        assert_eq!(t("+1M"), "2026-02-28 14:05", "a month on from the 31st stops at the month's end");
        assert_eq!(t("-1y+2w"), "2025-02-14 14:05");
        assert_eq!(t("+10h"), "2026-02-01 00:05");
        assert_eq!(t("-31d"), "2025-12-31 14:05");
        let e = entry("k", "#{dateTime:+1d:yyyy-MM-dd}|#{dateTime:dd/MM}|#{dateTime}", false);
        assert_eq!(steps(&e, &[], &Fake).unwrap(), [paste("2026-02-01|31/01|1/31/2026 14:05")]);
    }

    #[test]
    fn other_templates_inside_and_changed_case() {
        let others = [entry("/name", " Red Flow ", false), entry("/a", "A#{combo:/b}", false), entry("/b", "B#{combo:/a}", false)];
        let e = entry("k", "[#{combo:/name}][#{upper:/name}][#{lower:/NAME}][#{trim:/name}][#{combo:/missing}]", false);
        assert_eq!(
            steps(&e, &others, &Fake).unwrap(),
            [paste("[ Red Flow ][ RED FLOW ][ red flow ][Red Flow][#{combo:/missing}]")]
        );
        // Two templates that use each other stop instead of going on forever.
        let looped = steps(&entry("k", "#{combo:/a}", false), &others, &Fake).unwrap();
        assert!(matches!(&looped[0], Step::Paste { text, .. } if text.starts_with("ABABABAB")));
    }

    #[test]
    fn keys_waits_and_the_cursor() {
        let e = entry("k", "Name:#{key:tab}#{delay:250}Hi #{cursor}there#{shortcut:Ctrl+Shift+A}#{key:enter:3}", false);
        assert_eq!(
            steps(&e, &[], &Fake).unwrap(),
            [
                paste("Name:"),
                Step::Keys { keys: vec![0x09], times: 1 },
                Step::Wait(250),
                paste("Hi there"),
                Step::Keys { keys: vec![0x11, 0x10, 0x41], times: 1 },
                Step::Keys { keys: vec![0x0D], times: 3 },
            ]
        );
        // The cursor counts back from the end, a new line being one step.
        let e = entry("k", "Dear #{cursor},\nThanks", false);
        assert_eq!(steps(&e, &[], &Fake).unwrap(), [paste("Dear ,\nThanks"), Step::Back(8)]);
        assert_eq!(key_code("F12"), Some(0x7B));
        assert_eq!(key_code("x"), Some(0x58));
        assert!(key_code("nope").is_none());
        assert!(shortcut("Ctrl+nope").is_none());
    }

    #[test]
    fn questions_are_asked_once_and_cancelling_stops_everything() {
        let e = Entry {
            html: Some("<p>Hi <strong>#{input:Name?}</strong> &amp; #{input:Name?}</p>".into()),
            ..entry("k", "Hi #{input:Name?} & #{input:Name?}", false)
        };
        assert_eq!(
            steps(&e, &[], &Fake).unwrap(),
            [Step::Paste {
                text: "Hi answer to Name? & answer to Name?".into(),
                html: Some("Hi <strong>answer to Name?</strong> &amp; answer to Name?".into()),
            }]
        );
        assert!(steps(&entry("k", "x #{input:cancel}", false), &[], &Fake).is_none());
    }

    #[test]
    fn formatted_text_is_escaped_and_tidied() {
        let e = Entry {
            html: Some("<p><em>#{clipboard}</em></p><p></p><p>#{combo:/n}</p>".into()),
            ..entry("k", "#{clipboard}\n\n#{combo:/n}", false)
        };
        let others = [entry("/n", "a<b", false)];
        assert_eq!(
            steps(&e, &others, &Fake).unwrap(),
            [Step::Paste {
                text: "copied <b>\n\na<b".into(),
                html: Some("<p><em>copied &lt;b&gt;</em></p><p><br></p><p>a&lt;b</p>".into()),
            }]
        );
        // A variable's words written with HTML escapes in the formatted text still work.
        let e = Entry { html: Some("<p>#{envVar:A&amp;B}</p>".into()), ..entry("k", "#{envVar:A&B}", false) };
        assert_eq!(
            steps(&e, &[], &Fake).unwrap(),
            [Step::Paste { text: "env-A&B".into(), html: Some("env-A&amp;B".into()) }]
        );
    }

    #[test]
    fn dates_round_trip() {
        for days in [-800_000, -1, 0, 59, 365, 10_957, 20_454, 800_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
    }
}
