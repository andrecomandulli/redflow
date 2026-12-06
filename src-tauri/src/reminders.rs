//! Windows notifications for today's tasks, once a day, and shortly before calendar events.
//! A thread checks every REMINDER_CHECK seconds, so they come even when the window is closed.

use crate::settings;
use rusqlite::{Connection, Result, params};
use serde::{Deserialize, Serialize};

pub const TASK_TIME_KEY: &str = "remind_tasks_at";
pub const EVENT_MINUTES_KEY: &str = "remind_events_before";
const TASKS_SENT_KEY: &str = "reminded_tasks_on";
const EVENTS_CHECKED_KEY: &str = "reminded_events_until";
const DEFAULT_TASK_TIME: &str = "09:00";
const DEFAULT_EVENT_MINUTES: i64 = 10;
pub const EVENT_MINUTES: [i64; 5] = [5, 10, 15, 30, 60];

/// What the user chose. None means that reminder is off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// HH:MM, local time.
    pub task_time: Option<String>,
    pub event_minutes: Option<i64>,
}

#[derive(Debug, PartialEq)]
pub struct Reminder {
    pub title: String,
    pub body: String,
}

pub fn choices(conn: &Connection) -> Result<Choices> {
    let task_time = match settings::get(conn, TASK_TIME_KEY)?.as_deref() {
        None => Some(DEFAULT_TASK_TIME.into()),
        Some("off") => None,
        Some(time) => Some(time.into()),
    };
    let event_minutes = match settings::get(conn, EVENT_MINUTES_KEY)?.as_deref() {
        None => Some(DEFAULT_EVENT_MINUTES),
        Some("off") => None,
        Some(minutes) => minutes.parse().ok(),
    };
    Ok(Choices { task_time, event_minutes })
}

/// True for a time written as HH:MM.
pub fn is_valid_time(time: &str) -> bool {
    let b = time.as_bytes();
    b.len() == 5 && b[2] == b':' && time[..2].parse::<u8>().is_ok_and(|h| h < 24) && time[3..].parse::<u8>().is_ok_and(|m| m < 60)
        && b.iter().enumerate().all(|(i, c)| i == 2 || c.is_ascii_digit())
}

pub fn save_choices(conn: &Connection, choices: &Choices) -> Result<()> {
    let minutes = choices.event_minutes.map(|m| m.to_string());
    settings::set(conn, TASK_TIME_KEY, Some(choices.task_time.as_deref().unwrap_or("off")))?;
    settings::set(conn, EVENT_MINUTES_KEY, Some(minutes.as_deref().unwrap_or("off")))
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// "A, B, C and 2 more".
fn name_some(names: &[String]) -> String {
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        2 | 3 => format!("{} and {}", names[..names.len() - 1].join(", "), names[names.len() - 1]),
        n => format!("{} and {} more", names[..3].join(", "), n - 3),
    }
}

/// Unfinished tasks due today or earlier, as one reminder. None when there are none.
pub fn tasks_reminder(conn: &Connection, today: &str) -> Result<Option<Reminder>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT title, coalesce(due_date < ?1, 0) FROM tasks
         WHERE completed_at IS NULL AND NOT {PAUSED} AND (due_date <= ?1 OR (
                   due_date IS NULL AND (repeat_until IS NULL OR repeat_until >= ?1)
                   AND (repeat = 'daily' OR (repeat = 'weekdays' AND strftime('%w', ?1) NOT IN ('0', '6')))))
         ORDER BY due_date, priority, id",
        PAUSED = crate::db::PAUSED
    ))?;
    let rows: Vec<(String, bool)> = stmt.query_map([today], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<Result<_>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    let overdue = rows.iter().filter(|(_, late)| *late).count();
    let mut title = format!("{} for today", plural(rows.len(), "task"));
    if overdue > 0 {
        title.push_str(&format!(", {overdue} overdue"));
    }
    let names: Vec<String> = rows.into_iter().map(|(name, _)| name).collect();
    Ok(Some(Reminder { title, body: name_some(&names) }))
}

/// The daily task reminder, once its time has come and if it wasn't sent today.
/// `now` is the local time as YYYY-MM-DD HH:MM.
pub fn due_tasks_reminder(conn: &Connection, now: &str) -> Result<Option<Reminder>> {
    let Some(today) = tasks_reminder_day(conn, now)? else { return Ok(None) };
    mark_tasks_sent(conn, &today)?;
    tasks_reminder(conn, &today)
}

/// The day to send the daily task reminder for, once its time has come and if it wasn't
/// sent that day yet. The choices and what was sent belong to this computer.
pub fn tasks_reminder_day(conn: &Connection, now: &str) -> Result<Option<String>> {
    let Some(time) = choices(conn)?.task_time else { return Ok(None) };
    let (today, clock) = now.split_at(10);
    if clock.trim() < time.as_str() || settings::get(conn, TASKS_SENT_KEY)?.as_deref() == Some(today) {
        return Ok(None);
    }
    Ok(Some(today.to_string()))
}

/// Marked as sent even when nothing is due, so finishing everything early means no reminder later.
pub fn mark_tasks_sent(conn: &Connection, today: &str) -> Result<()> {
    settings::set(conn, TASKS_SENT_KEY, Some(today))
}

/// Events that start within the chosen minutes and haven't had a reminder yet.
/// `now` is a UTC time as YYYY-MM-DD HH:MM:SS.
pub fn due_event_reminders(conn: &Connection, now: &str) -> Result<Vec<Reminder>> {
    let Some(minutes) = choices(conn)?.event_minutes else { return Ok(Vec::new()) };
    let checked = settings::get(conn, EVENTS_CHECKED_KEY)?.unwrap_or_default();
    let before = format!("-{minutes} minutes");
    let mut stmt = conn.prepare(
        "SELECT e.title, e.location,
                CAST(round((julianday(e.starts) - julianday(?1)) * 1440) AS INTEGER),
                ltrim(strftime('%I:%M %p', e.starts, 'localtime'), '0')
         FROM events e JOIN calendars c ON c.id = e.calendar_id
         WHERE c.shown AND NOT e.all_day AND e.response IS NOT 'declined'
           AND datetime(e.starts) > ?1
           AND datetime(e.starts, ?2) <= ?1 AND datetime(e.starts, ?2) > ?3
         ORDER BY datetime(e.starts), e.title",
    )?;
    let reminders = stmt
        .query_map(params![now, before, checked], |row| {
            let (title, place, left, at): (String, String, i64, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            let soon = if left <= 1 { "Starting now".to_string() } else { format!("In {left} minutes") };
            let mut body = format!("{soon}, at {at}");
            if !place.is_empty() {
                body.push_str(&format!(" · {place}"));
            }
            Ok(Reminder { title: if title.is_empty() { "(No title)".into() } else { title }, body })
        })?
        .collect::<Result<Vec<_>>>()?;
    settings::set(conn, EVENTS_CHECKED_KEY, Some(now))?;
    Ok(reminders)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO calendars VALUES ('c', 'Work', '#000', 1, 1, 1), ('h', 'Hidden', '#000', 1, 0, 0);",
        )
        .unwrap();
        conn
    }

    fn event(conn: &Connection, calendar: &str, title: &str, starts: &str, all_day: bool, response: Option<&str>) {
        conn.execute(
            "INSERT INTO events (calendar_id, id, title, starts, ends, all_day, location, link, etag, repeats,
                                 has_guests, can_edit, response)
             VALUES (?1, ?2, ?2, ?3, ?3, ?4, '', '', '', 0, 0, 1, ?5)",
            params![calendar, title, starts, all_day, response],
        )
        .unwrap();
    }

    fn titles(reminders: &[Reminder]) -> Vec<&str> {
        reminders.iter().map(|r| r.title.as_str()).collect()
    }

    #[test]
    fn times_are_checked() {
        for good in ["00:00", "09:30", "23:59"] {
            assert!(is_valid_time(good), "{good}");
        }
        for bad in ["24:00", "9:30", "09:60", "0a:00", "09-30", ""] {
            assert!(!is_valid_time(bad), "{bad}");
        }
    }

    #[test]
    fn choices_default_to_on_and_can_be_turned_off() {
        let conn = setup();
        assert_eq!(choices(&conn).unwrap(), Choices { task_time: Some("09:00".into()), event_minutes: Some(10) });
        let off = Choices { task_time: None, event_minutes: None };
        save_choices(&conn, &off).unwrap();
        assert_eq!(choices(&conn).unwrap(), off);
    }

    #[test]
    fn the_task_reminder_comes_once_a_day_after_its_time() {
        let conn = setup();
        conn.execute_batch(
            "INSERT INTO tasks (title, due_date) VALUES ('Late', '2026-12-01'), ('Call', '2026-12-04'),
                    ('Later', '2026-12-05'), ('No date', NULL);
             INSERT INTO tasks (title, repeat) VALUES ('Stretch', 'daily'), ('Standup', 'weekdays');
             INSERT INTO tasks (title, repeat, repeat_until) VALUES ('Ended', 'daily', '2026-12-03');
             INSERT INTO tasks (title, due_date, completed_at) VALUES ('Done', '2026-12-04', CURRENT_TIMESTAMP);",
        )
        .unwrap();
        assert_eq!(due_tasks_reminder(&conn, "2026-12-04 08:59").unwrap(), None);
        let reminder = due_tasks_reminder(&conn, "2026-12-04 09:00").unwrap().unwrap();
        assert_eq!(reminder.title, "4 tasks for today, 1 overdue");
        assert_eq!(reminder.body, "Stretch, Standup, Late and 1 more");
        // Saturday: the weekday task rests.
        let saturday = tasks_reminder(&conn, "2026-12-05").unwrap().unwrap();
        assert_eq!(saturday.body, "Stretch, Late, Call and 1 more");
        assert_eq!(due_tasks_reminder(&conn, "2026-12-04 15:00").unwrap(), None);
        assert!(due_tasks_reminder(&conn, "2026-12-05 09:01").unwrap().is_some());
        // Off season: a seasonal task gets no reminder.
        conn.execute("UPDATE tasks SET seasonal = 1 WHERE title = 'Stretch'", []).unwrap();
        crate::db::set_off_season(&conn, true, "2026-12-05").unwrap();
        assert_eq!(tasks_reminder(&conn, "2026-12-05").unwrap().unwrap().body, "Late, Call and Later");
    }

    #[test]
    fn long_lists_are_shortened() {
        let names: Vec<String> = ["A", "B", "C", "D", "E"].map(String::from).to_vec();
        assert_eq!(name_some(&names[..1]), "A");
        assert_eq!(name_some(&names[..3]), "A, B and C");
        assert_eq!(name_some(&names), "A, B, C and 2 more");
    }

    #[test]
    fn each_event_gets_one_reminder_shortly_before() {
        let conn = setup();
        event(&conn, "c", "Standup", "2026-12-04T10:00:00Z", false, None);
        event(&conn, "c", "Review", "2026-12-04T10:30:00+00:00", false, Some("accepted"));
        event(&conn, "c", "Declined", "2026-12-04T10:00:00Z", false, Some("declined"));
        event(&conn, "c", "Holiday", "2026-12-04", true, None);
        event(&conn, "h", "Hidden calendar", "2026-12-04T10:00:00Z", false, None);
        event(&conn, "c", "Already started", "2026-12-04T09:00:00Z", false, None);

        assert!(due_event_reminders(&conn, "2026-12-04 09:49:00").unwrap().is_empty());
        let first = due_event_reminders(&conn, "2026-12-04 09:51:00").unwrap();
        assert_eq!(titles(&first), ["Standup"]);
        assert!(first[0].body.starts_with("In 9 minutes, at "), "{}", first[0].body);
        assert!(due_event_reminders(&conn, "2026-12-04 09:52:00").unwrap().is_empty());
        assert_eq!(titles(&due_event_reminders(&conn, "2026-12-04 10:25:00").unwrap()), ["Review"]);

        save_choices(&conn, &Choices { task_time: None, event_minutes: None }).unwrap();
        event(&conn, "c", "Off", "2026-12-04T11:00:00Z", false, None);
        assert!(due_event_reminders(&conn, "2026-12-04 10:55:00").unwrap().is_empty());
    }
}
