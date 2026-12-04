use std::{
    env, fs,
    fs::{File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

/// Owns the exclusive lock for one persistent profile for the lifetime of the browser.
pub struct Profile {
    directory: PathBuf,
    _lock: File,
}

impl Profile {
    pub fn open(name: &str) -> io::Result<Self> {
        let local_data = data_directory()?;
        Self::open_under(&local_data.join("ROUTE Browser").join("profiles"), name)
    }

    fn open_under(root: &Path, name: &str) -> io::Result<Self> {
        if !valid_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Profile name must contain 1–32 lowercase ASCII letters, digits or hyphens",
            ));
        }
        let directory = root.join(format!("profile-{name}"));
        fs::create_dir_all(&directory)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("route.lock"))?;
        lock.try_lock().map_err(|error| {
            let error = io::Error::from(error);
            io::Error::new(
                error.kind(),
                format!("Cannot acquire profile {name}: {error}"),
            )
        })?;
        Ok(Self {
            directory,
            _lock: lock,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }
}

fn data_directory() -> io::Result<PathBuf> {
    let dir = if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    };
    dir.filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("No absolute user data directory is available"))
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn rejects_path_components_and_case_aliases() {
        for name in [
            "",
            "..",
            "a/b",
            "a\\b",
            "C:drive",
            "Work",
            "work ",
            "работа",
        ] {
            assert!(!valid_name(name), "{name:?}");
        }
        assert!(valid_name("work-2"));
    }

    #[test]
    fn locks_each_profile_independently_and_releases_on_drop() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir().join(format!(
            "route-profile-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();

        let personal = Profile::open_under(&root, "personal").unwrap();
        let work = Profile::open_under(&root, "work").unwrap();
        assert_ne!(personal.directory(), work.directory());
        assert!(Profile::open_under(&root, "personal").is_err());
        drop(personal);
        drop(Profile::open_under(&root, "personal").unwrap());
        drop(work);
        fs::remove_dir_all(root).unwrap();
    }
}
