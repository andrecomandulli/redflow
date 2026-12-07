//! Where sign-ins are kept between runs. On a PC that is the system password store (Windows
//! Credential Manager, the macOS keychain). A phone has no such store that Rust can reach, so
//! there each sign-in is a file in Redflow's private app storage, which other apps can't read;
//! the Android project also keeps that storage out of phone backups (`allowBackup="false"`).

pub struct Secret {
    #[cfg(desktop)]
    entry: Result<keyring::Entry, String>,
    #[cfg(mobile)]
    path: Option<std::path::PathBuf>,
}

#[cfg(mobile)]
static FOLDER: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Phones only: the private folder the files go in, set once at startup.
#[cfg(mobile)]
pub fn set_folder(folder: std::path::PathBuf) {
    let _ = FOLDER.set(folder);
}

impl Secret {
    /// `service` names the app and what it is for, such as "<identifier>.account".
    pub fn new(service: &str, name: &str) -> Self {
        #[cfg(desktop)]
        return Secret { entry: keyring::Entry::new(service, name).map_err(|e| e.to_string()) };
        #[cfg(mobile)]
        return Secret { path: FOLDER.get().map(|folder| folder.join(format!("{service}.{name}"))) };
    }

    /// The saved value, or None when nothing is saved.
    pub fn get(&self) -> Result<Option<String>, String> {
        let unreadable = |e: String| format!("Could not read the saved sign-in. {e}");
        #[cfg(desktop)]
        return match self.entry.as_ref().map_err(|e| unreadable(e.clone()))?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(unreadable(e.to_string())),
        };
        #[cfg(mobile)]
        return match std::fs::read_to_string(self.path()?) {
            Ok(value) => Ok(Some(value)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(unreadable(e.to_string())),
        };
    }

    pub fn set(&self, value: &str) -> Result<(), String> {
        let unsaved = |e: String| format!("Could not save the sign-in. {e}");
        #[cfg(desktop)]
        return self.entry.as_ref().map_err(|e| unsaved(e.clone()))?.set_password(value).map_err(|e| unsaved(e.to_string()));
        #[cfg(mobile)]
        {
            let path = self.path()?;
            // Written under another name first, so a half-written file is never read back.
            let partial = path.with_extension("partial");
            std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(|e| unsaved(e.to_string()))?;
            std::fs::write(&partial, value).map_err(|e| unsaved(e.to_string()))?;
            std::fs::rename(&partial, &path).map_err(|e| unsaved(e.to_string()))
        }
    }

    /// Removes the saved value; nothing saved is fine too.
    pub fn delete(&self) -> Result<(), String> {
        let stuck = |e: String| format!("Could not remove the saved sign-in. {e}");
        #[cfg(desktop)]
        return match self.entry.as_ref().map_err(|e| stuck(e.clone()))?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(stuck(e.to_string())),
        };
        #[cfg(mobile)]
        return match std::fs::remove_file(self.path()?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(stuck(e.to_string())),
        };
    }

    #[cfg(mobile)]
    fn path(&self) -> Result<&std::path::Path, String> {
        self.path.as_deref().ok_or_else(|| "Redflow's storage isn't ready yet.".to_string())
    }
}
