//! Finds the folder that Google Drive for desktop keeps in step with Google Drive online.

use std::path::{Path, PathBuf};

/// The places Google Drive for desktop uses: its own drive letter ("G:\My Drive" by default),
/// or a "My Drive" / "Google Drive" folder in the home folder.
fn candidates(home: Option<&Path>) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = if cfg!(windows) {
        ('D'..='Z').map(|letter| PathBuf::from(format!(r"{letter}:\My Drive"))).collect()
    } else {
        Vec::new()
    };
    if let Some(home) = home {
        places.push(home.join("My Drive"));
        places.push(home.join("Google Drive"));
        // A Mac keeps it under ~/Library/CloudStorage/GoogleDrive-<account>/My Drive.
        if let Ok(entries) = std::fs::read_dir(home.join("Library").join("CloudStorage")) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().starts_with("GoogleDrive-") {
                    places.push(entry.path().join("My Drive"));
                }
            }
        }
    }
    places
}

/// The Google Drive folder, if Google Drive for desktop is set up and running.
pub fn folder() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    candidates(home.as_deref()).into_iter().find(|place| place.is_dir())
}

#[tauri::command]
pub fn find_google_drive() -> Option<String> {
    folder().map(|f| f.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_in_the_home_folder_too() {
        let home = std::env::temp_dir().join("redflow-drive-test");
        std::fs::create_dir_all(home.join("Google Drive")).unwrap();
        let places = candidates(Some(&home));
        assert!(places.contains(&home.join("My Drive")));
        assert!(places.iter().any(|p| p == &home.join("Google Drive") && p.is_dir()));
        std::fs::remove_dir_all(&home).ok();
    }
}
