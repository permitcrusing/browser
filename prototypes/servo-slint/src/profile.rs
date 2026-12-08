use std::{
    env, fs,
    fs::{File, OpenOptions},
    io::{self, Read},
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

    pub fn http_proxy(&self) -> io::Result<Option<url::Url>> {
        const MAX_BYTES: u64 = 2048;
        let path = self.directory.join("proxy.txt");
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if !metadata.file_type().is_file() || metadata.len() > MAX_BYTES {
            return Err(io::Error::other(
                "proxy.txt must be a regular file of at most 2 KiB",
            ));
        }
        let mut value = String::new();
        File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_string(&mut value)?;
        if value.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("proxy.txt exceeds 2 KiB"));
        }
        parse_http_proxy(&value).map(Some)
    }

    pub fn clear_cookies_on_exit(&self) -> io::Result<bool> {
        self.directory.join("clear-cookies-on-exit").try_exists()
    }

    pub fn remove_persisted_cookies(&self) -> io::Result<()> {
        remove_if_present(&self.directory.join("cookie_jar.json"))?;
        #[cfg(windows)]
        remove_if_present(&self.directory.join(crate::cookies_vault::ENCRYPTED))?;
        Ok(())
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub fn set_clear_cookies_on_exit(directory: &Path, enabled: bool) -> io::Result<()> {
    set_marker(directory, "clear-cookies-on-exit", enabled)
}

pub(crate) fn set_marker(directory: &Path, name: &str, enabled: bool) -> io::Result<()> {
    let path = directory.join(name);
    if enabled {
        File::create(path).map(drop)
    } else {
        remove_if_present(&path)
    }
}

fn parse_http_proxy(value: &str) -> io::Result<url::Url> {
    crate::address::web_address(value)
        .filter(|url| {
            url.scheme() == "http"
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
                && url.port() != Some(0)
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "proxy.txt must contain one HTTP proxy address such as http://proxy.example:8080",
            )
        })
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
    fn accepts_only_an_http_proxy_endpoint() {
        for address in [
            "http://proxy.example:8080",
            "http://[::1]:3128",
            "HTTP://127.0.0.1:8080/\r\n",
        ] {
            assert!(parse_http_proxy(address).is_ok(), "{address}");
        }
        for address in [
            "",
            "proxy.example:8080",
            "https://proxy.example",
            "socks5://proxy.example",
            "http://user:pass@proxy.example",
            "http://proxy.example/path",
            "http://proxy.example?q=1",
            "http://proxy.example/#foo",
            "http://proxy.example:0",
            "http://a\nhttp://b",
        ] {
            assert!(parse_http_proxy(address).is_err(), "{address}");
        }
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
