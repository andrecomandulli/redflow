//! Phase 2e: backups of the signed-in person's online data. Each one is a file laid out like
//! the local one (see backup.rs), so the list, the second folder and Google Drive work as
//! before. Each is stamped with whose data it is, so it can't be restored into someone else's
//! account.

use crate::account::Account;
use crate::{backup, cloud, db, moving, settings};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

/// Saved in each online backup: the id of the person whose data it holds.
pub const OWNER_KEY: &str = "backup_owner";

const SOMEONE_ELSE: &str = "That backup holds someone else's data, so nothing was changed.";

fn sql_error(e: rusqlite::Error) -> String {
    e.to_string()
}

/// The person's online data as a copy in memory, laid out like the local file and stamped.
pub fn copy(online: &Account) -> Result<Connection, String> {
    let copy = cloud::snapshot(online, &cloud::ALL)?;
    let me: Vec<Value> = cloud::get(online, "profiles?select=user_id,name")?;
    let me = me.first().ok_or("Join Redflow first.")?;
    settings::set(&copy, OWNER_KEY, me["user_id"].as_str()).map_err(sql_error)?;
    let name = me["name"].as_str().unwrap_or_default();
    settings::set(&copy, db::NAME_KEY, (!name.is_empty()).then_some(name)).map_err(sql_error)?;
    Ok(copy)
}

/// Makes a backup of the online data. None when today's daily copy already exists.
pub fn make(online: &Account, dir: &Path, kind: &str) -> Result<Option<String>, String> {
    backup::make(&copy(online)?, dir, kind)
}

/// A backup ready to restore: whose it is (None for a computer's file from before the move)
/// and everything in it, as the database's move step expects it.
pub struct Wanted {
    pub owner: Option<String>,
    pub data: Value,
}

pub fn read(backup: &Connection) -> Result<Wanted, String> {
    Ok(Wanted { owner: settings::get(backup, OWNER_KEY).map_err(sql_error)?, data: moving::gather(backup)? })
}

/// Refuses a backup stamped with another person. Backups of a computer's file from before
/// the move carry no stamp; they hold this computer's own data and may be restored.
fn check_owner(theirs: Option<&str>, me: &Connection) -> Result<(), String> {
    let mine = settings::get(me, OWNER_KEY).map_err(sql_error)?;
    match theirs {
        Some(theirs) if Some(theirs) != mine.as_deref() => Err(SOMEONE_ELSE.into()),
        _ => Ok(()),
    }
}

/// Replaces the online data with the backup's, after backing up what is there now.
/// Returns the notes' new ids by their ids in the backup.
pub fn restore(online: &Account, dir: &Path, wanted: Wanted) -> Result<Value, String> {
    let now = copy(online)?;
    check_owner(wanted.owner.as_deref(), &now)?;
    backup::make(&now, dir, "before-restore")?;
    let answer: Value = cloud::call(online, "restore_everything", json!({ "p_data": wanted.data }))?;
    Ok(answer["notes"].clone())
}

/// Sticky windows are kept by note id on each computer. After a restore the notes have new
/// ids, so the windows follow; windows of notes the backup didn't have are dropped.
pub fn follow_windows(conn: &Connection, new_ids: &Value, same_notes: bool) -> Result<(), String> {
    let mut kept = Vec::new();
    for (old, new) in new_ids.as_object().into_iter().flatten() {
        let (Ok(old), Some(new)) = (old.parse::<i64>(), new.as_i64()) else { continue };
        // New ids are always above every old one, so nothing is overwritten on the way.
        if same_notes {
            conn.execute(
                "INSERT OR REPLACE INTO note_windows (id, is_sticky, on_top, sticky_x, sticky_y, sticky_width, sticky_height)
                 SELECT ?2, is_sticky, on_top, sticky_x, sticky_y, sticky_width, sticky_height FROM note_windows WHERE id = ?1",
                [old, new],
            )
            .map_err(sql_error)?;
        }
        kept.push(new);
    }
    let kept = kept.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    conn.execute(&format!("DELETE FROM note_windows WHERE id NOT IN ({kept})"), []).map_err(sql_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        conn
    }

    #[test]
    fn only_the_owner_or_a_computer_file_may_be_restored() {
        let me = file();
        settings::set(&me, OWNER_KEY, Some("a")).unwrap();
        assert!(check_owner(Some("a"), &me).is_ok());
        assert!(check_owner(None, &me).is_ok());
        assert_eq!(check_owner(Some("b"), &me).unwrap_err(), SOMEONE_ELSE);
    }

    #[test]
    fn an_online_copy_makes_a_backup_that_reads_back_the_same() {
        let dir = std::env::temp_dir().join(format!("redflow-test-online-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let copy = file();
        copy.execute_batch(
            "INSERT INTO tasks (title) VALUES ('Online task');
             INSERT INTO settings (key, value) VALUES ('backup_owner', 'a'), ('your_name', 'Red');",
        )
        .unwrap();
        let name = backup::make(&copy, &dir, "manual").unwrap().unwrap();
        let back = backup::open(&file(), &dir, &name).unwrap();
        let wanted = read(&back).unwrap();
        let data = &wanted.data;
        assert_eq!((data["tasks"][0]["title"].as_str(), data["name"].as_str()), (Some("Online task"), Some("Red")));
        assert_eq!(wanted.owner.as_deref(), Some("a"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sticky_windows_follow_their_notes() {
        let conn = file();
        conn.execute_batch(&format!(
            "{}; INSERT INTO note_windows (id, is_sticky, sticky_x) VALUES (3, 1, 40), (4, 1, 80);",
            crate::notes::WINDOWS_TABLE
        ))
        .unwrap();
        follow_windows(&conn, &json!({ "3": 10 }), true).unwrap();
        let rows: Vec<(i64, i64)> = conn
            .prepare("SELECT id, sticky_x FROM note_windows ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(rows, [(10, 40)]);
    }
}
