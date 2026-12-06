//! Copies of the database in a `backups` folder next to it: one a day, kept for
//! KEEP_DAILY days, plus copies made with "Back up now", before a restore, and before the
//! data moved online (kept for good). Once data is online, the copies are made from it
//! (see online_backup.rs) and look exactly like these.

use rusqlite::backup::Progress;
use rusqlite::{Connection, MAIN_DB, OpenFlags};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

const KEEP_DAILY: usize = 14;
const KEEP_MANUAL: usize = 10;
const KEEP_BEFORE_RESTORE: usize = 5;
const KINDS: [(&str, usize); 4] = [
    ("daily", KEEP_DAILY),
    ("manual", KEEP_MANUAL),
    ("before-restore", KEEP_BEFORE_RESTORE),
    // The starting point from before the move online is never cleared out.
    ("before-move", usize::MAX),
];

#[derive(Debug, Serialize)]
pub struct Backup {
    /// The file name, which is also how the screen names a backup to restore.
    pub name: String,
    /// "daily", "manual", "before-restore" or "before-move".
    pub kind: String,
    /// When it was made, in local time: YYYY-MM-DDTHH:MM:SS, or a day for daily copies.
    pub made: String,
    pub bytes: u64,
}

pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

/// The saved choice of a second folder, such as one that OneDrive or Google Drive keeps online.
pub const EXTRA_FOLDER_KEY: &str = "backup_extra_folder";

/// The copies go in a folder of their own inside the one the user picked.
pub fn extra_folder(picked: &Path) -> PathBuf {
    picked.join("Redflow backups")
}

/// Copies every backup that the second folder is missing, then removes old ones there the
/// same way. Returns how many were copied. Files that are not backups are left alone.
pub fn mirror(dir: &Path, extra: &Path) -> Result<usize, String> {
    let picked = extra.parent().unwrap_or(extra);
    if !picked.is_dir() {
        return Err(format!("The folder {} can't be found.", picked.display()));
    }
    fs::create_dir_all(extra).map_err(|e| e.to_string())?;
    let mut copied = 0;
    for backup in list(dir)? {
        let target = extra.join(&backup.name);
        let same = fs::metadata(&target).map(|m| m.len() == backup.bytes).unwrap_or(false);
        if same {
            continue;
        }
        let partial = extra.join(format!("{}.partial", backup.name));
        fs::copy(dir.join(&backup.name), &partial).map_err(|e| e.to_string())?;
        fs::rename(&partial, &target).map_err(|e| e.to_string())?;
        copied += 1;
    }
    prune(extra)?;
    Ok(copied)
}

/// Splits a backup's file name into its kind and time. Other files are not backups.
fn parse(name: &str) -> Option<(&'static str, String)> {
    let stem = name.strip_suffix(".db")?;
    for (kind, _) in KINDS {
        let Some(time) = stem.strip_prefix(kind).and_then(|rest| rest.strip_prefix('-')) else { continue };
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        let day_ok = time.len() >= 10
            && digits(&time[0..4]) && &time[4..5] == "-" && digits(&time[5..7]) && &time[7..8] == "-" && digits(&time[8..10]);
        return match (kind, time.len()) {
            ("daily", 10) if day_ok => Some((kind, time.to_string())),
            (_, 17) if kind != "daily" && day_ok && &time[10..11] == "-" && digits(&time[11..]) => Some((
                kind,
                format!("{}T{}:{}:{}", &time[0..10], &time[11..13], &time[13..15], &time[15..17]),
            )),
            _ => None,
        };
    }
    None
}

/// Every backup, newest first.
pub fn list(dir: &Path) -> Result<Vec<Backup>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut backups = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some((kind, made)) = parse(&name) {
            let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            backups.push(Backup { name, kind: kind.into(), made, bytes });
        }
    }
    backups.sort_by(|a, b| b.made.cmp(&a.made).then(b.name.cmp(&a.name)));
    Ok(backups)
}

/// Keeps the newest copies of each kind and deletes the older ones.
fn prune(dir: &Path) -> Result<(), String> {
    let backups = list(dir)?;
    for (kind, keep) in KINDS {
        for old in backups.iter().filter(|b| b.kind == kind).skip(keep) {
            fs::remove_file(dir.join(&old.name)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn now(conn: &Connection, format: &str) -> Result<String, String> {
    conn.query_row("SELECT strftime(?1, 'now', 'localtime')", [format], |row| row.get(0))
        .map_err(|e| e.to_string())
}

/// True when today's daily copy is already there.
pub fn made_today(conn: &Connection, dir: &Path) -> Result<bool, String> {
    Ok(dir.join(format!("daily-{}.db", now(conn, "%Y-%m-%d")?)).exists())
}

/// Copies the database to the folder. Returns the new file's name, or None when a
/// daily copy for today already exists.
pub fn make(conn: &Connection, dir: &Path, kind: &str) -> Result<Option<String>, String> {
    let time = now(conn, if kind == "daily" { "%Y-%m-%d" } else { "%Y-%m-%d-%H%M%S" })?;
    let name = format!("{kind}-{time}.db");
    let path = dir.join(&name);
    if path.exists() {
        return Ok(None);
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Written under another name first, so a half-written copy never looks like a backup.
    let partial = dir.join(format!("{name}.partial"));
    conn.backup(MAIN_DB, &partial, None::<fn(Progress)>).map_err(|e| e.to_string())?;
    fs::rename(&partial, &path).map_err(|e| e.to_string())?;
    prune(dir)?;
    Ok(Some(name))
}

/// Replaces the open database with a backup, after saving the current data as a
/// "before-restore" copy. The backup is checked first, so a broken file changes nothing.
pub fn restore(conn: &mut Connection, dir: &Path, name: &str) -> Result<(), String> {
    let path = checked(conn, dir, name)?;
    make(conn, dir, "before-restore")?;
    conn.restore(MAIN_DB, &path, None::<fn(Progress)>).map_err(|e| e.to_string())?;
    // An older backup is brought up to date.
    crate::db::migrate(conn).map_err(|e| e.to_string())
}

/// The backup's path, once it is known to be whole and readable by this version of Redflow.
fn checked(conn: &Connection, dir: &Path, name: &str) -> Result<PathBuf, String> {
    if parse(name).is_none() || !dir.join(name).is_file() {
        return Err("That backup no longer exists.".into());
    }
    let path = dir.join(name);
    let copy = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ok: String = copy.query_row("PRAGMA integrity_check", [], |row| row.get(0)).map_err(|e| e.to_string())?;
    let has_tasks: bool = copy
        .query_row("SELECT count(*) > 0 FROM sqlite_master WHERE name = 'tasks'", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if ok != "ok" || !has_tasks {
        return Err("That backup is damaged, so nothing was changed.".into());
    }
    let theirs: i64 = copy.query_row("PRAGMA user_version", [], |row| row.get(0)).map_err(|e| e.to_string())?;
    let ours: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0)).map_err(|e| e.to_string())?;
    if theirs > ours {
        return Err("That backup comes from a newer version of Redflow.".into());
    }
    Ok(path)
}

/// A backup read into memory and brought up to date, without touching the open database
/// (`conn` only says which version of Redflow this is).
pub fn open(conn: &Connection, dir: &Path, name: &str) -> Result<Connection, String> {
    let path = checked(conn, dir, name)?;
    let mut copy = Connection::open_in_memory().map_err(|e| e.to_string())?;
    copy.restore(MAIN_DB, &path, None::<fn(Progress)>).map_err(|e| e.to_string())?;
    crate::db::migrate(&copy).map_err(|e| e.to_string())?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("redflow-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn titles(conn: &Connection) -> Vec<String> {
        crate::db::list(conn).unwrap().into_iter().map(|t| t.title).collect()
    }

    fn add(conn: &Connection, title: &str) {
        conn.execute("INSERT INTO tasks (title) VALUES (?1)", [title]).unwrap();
    }

    #[test]
    fn names_are_read_and_others_ignored() {
        assert_eq!(parse("daily-2026-12-04.db"), Some(("daily", "2026-12-04".into())));
        assert_eq!(parse("manual-2026-12-04-153005.db"), Some(("manual", "2026-12-04T15:30:05".into())));
        assert_eq!(parse("before-restore-2026-12-04-153005.db"), Some(("before-restore", "2026-12-04T15:30:05".into())));
        assert_eq!(parse("before-move-2026-12-04-153005.db"), Some(("before-move", "2026-12-04T15:30:05".into())));
        for other in ["daily-2026-12-04.db.partial", "tasks.db", "daily-2026-12-04-153005.db", "manual-2026-12-04.db",
                      "daily-../x.db", "daily-2026-1a-04.db", "manual-2026-12-04-15300x.db"] {
            assert_eq!(parse(other), None, "{other}");
        }
    }

    #[test]
    fn one_daily_copy_a_day_and_old_ones_are_pruned() {
        let dir = temp_dir("prune");
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        for day in 1..=20 {
            fs::write(dir.join(format!("daily-2020-01-{day:02}.db")), "").unwrap();
        }
        fs::write(dir.join("notes.txt"), "keep").unwrap();
        fs::write(dir.join("before-move-2019-01-01-090000.db"), "").unwrap();
        assert!(!made_today(&conn, &dir).unwrap());
        assert!(make(&conn, &dir, "daily").unwrap().is_some());
        assert!(made_today(&conn, &dir).unwrap());
        assert!(make(&conn, &dir, "daily").unwrap().is_none());
        let backups = list(&dir).unwrap();
        // The copy from before the move online is never cleared out, however old.
        assert_eq!(backups.len(), KEEP_DAILY + 1);
        assert!(backups[0].bytes > 0);
        assert_eq!(backups.last().unwrap().name, "before-move-2019-01-01-090000.db");
        assert_eq!(backups[backups.len() - 2].name, "daily-2020-01-08.db");
        assert!(dir.join("notes.txt").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restoring_brings_back_the_copy_and_saves_what_was_there() {
        let dir = temp_dir("restore");
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        add(&conn, "Old task");
        let name = make(&conn, &dir, "manual").unwrap().unwrap();
        add(&conn, "New task");

        restore(&mut conn, &dir, &name).unwrap();
        assert_eq!(titles(&conn), ["Old task"]);
        let saved = list(&dir).unwrap().into_iter().find(|b| b.kind == "before-restore").unwrap();
        restore(&mut conn, &dir, &saved.name).unwrap();
        assert_eq!(titles(&conn).len(), 2);

        assert!(restore(&mut conn, &dir, "../tasks.db").is_err());
        assert!(restore(&mut conn, &dir, "manual-2000-01-01-000000.db").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_second_folder_gets_every_backup_once() {
        let dir = temp_dir("mirror-from");
        let picked = temp_dir("mirror-to");
        let extra = extra_folder(&picked);
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        make(&conn, &dir, "daily").unwrap();
        fs::write(dir.join("daily-2020-01-01.db"), "old").unwrap();
        assert_eq!(mirror(&dir, &extra).unwrap(), 2);
        assert_eq!(mirror(&dir, &extra).unwrap(), 0);
        fs::write(extra.join("mine.txt"), "keep").unwrap();
        for day in 2..=20 {
            fs::write(extra.join(format!("daily-2020-01-{day:02}.db")), "").unwrap();
        }
        mirror(&dir, &extra).unwrap();
        assert_eq!(list(&extra).unwrap().len(), KEEP_DAILY);
        assert!(extra.join("mine.txt").exists());
        assert!(mirror(&dir, &picked.join("gone").join("Redflow backups")).unwrap_err().contains("can't be found"));
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&picked).unwrap();
    }

    #[test]
    fn damaged_or_newer_backups_change_nothing() {
        let dir = temp_dir("damaged");
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        add(&conn, "Keep me");

        fs::write(dir.join("manual-2026-01-01-000000.db"), "not a database").unwrap();
        assert!(restore(&mut conn, &dir, "manual-2026-01-01-000000.db").is_err());

        let newer = Connection::open(dir.join("manual-2026-01-02-000000.db")).unwrap();
        crate::db::migrate(&newer).unwrap();
        newer.execute_batch("PRAGMA user_version = 999").unwrap();
        drop(newer);
        let refused = restore(&mut conn, &dir, "manual-2026-01-02-000000.db").unwrap_err();
        assert!(refused.contains("newer"));

        assert_eq!(titles(&conn), ["Keep me"]);
        assert!(list(&dir).unwrap().iter().all(|b| b.kind != "before-restore"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
