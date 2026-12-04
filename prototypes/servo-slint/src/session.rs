use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use url::Url;

#[cfg(windows)]
const FILE: &str = "route-session.dpapi";
#[cfg(not(windows))]
const FILE: &str = "route-session-v1";
#[cfg(windows)]
const LEGACY_FILE: &str = "route-session-v1";
const HEADER: &str = "route-session-v1";
const MAX_TABS: usize = 32;
const MAX_URL: usize = 4096;
const MAX_FILE: u64 = ((MAX_URL + 1) * MAX_TABS + 64) as u64;

#[derive(Default)]
pub struct Session {
    pub active: usize,
    pub tabs: Vec<Option<Url>>,
}

impl Session {
    pub fn from_open_tabs(tabs: Vec<Option<Url>>, active: usize) -> Self {
        // Keep the active tab even when the open window exceeds the saved-tab limit.
        let active = active.min(tabs.len().saturating_sub(1));
        let start = active.saturating_sub(MAX_TABS - 1);
        let tabs: Vec<_> = tabs
            .into_iter()
            .skip(start)
            .take(MAX_TABS)
            .map(saved_url)
            .collect();
        Self {
            active: active
                .saturating_sub(start)
                .min(tabs.len().saturating_sub(1)),
            tabs,
        }
    }

    pub fn load(directory: &Path) -> io::Result<Option<Self>> {
        let Some(data) = read_session(&directory.join(FILE))? else {
            #[cfg(windows)]
            if let Some(legacy) = read_session(&directory.join(LEGACY_FILE))? {
                let session =
                    Self::decode(std::str::from_utf8(&legacy).map_err(io::Error::other)?)?;
                session.save(directory)?;
                remove_if_present(&directory.join(LEGACY_FILE))?;
                return Ok(Some(session));
            }
            return Ok(None);
        };
        let data = crate::vault::open(&data, directory)?;
        if data.len() as u64 > MAX_FILE {
            return Err(io::Error::other("Saved session is too large"));
        }
        Self::decode(std::str::from_utf8(&data).map_err(io::Error::other)?).map(Some)
    }

    fn decode(data: &str) -> io::Result<Self> {
        let mut lines = data.lines();
        if lines.next() != Some(HEADER) {
            return Err(io::Error::other("Unrecognized browser session format"));
        }
        let active = lines.next().and_then(|line| line.parse().ok()).unwrap_or(0);
        let tabs = lines
            .take(MAX_TABS)
            .map(|line| {
                if line == "-" {
                    None
                } else {
                    crate::address::web_address(line)
                }
            })
            .collect();
        Ok(Self::from_open_tabs(tabs, active))
    }

    pub fn save(&self, directory: &Path) -> io::Result<()> {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary = directory.join(format!(".session-{}-{unique}.tmp", std::process::id()));
        let mut data = format!("{HEADER}\n{}\n", self.active);
        for url in &self.tabs {
            data.push_str(url.as_ref().map_or("-", Url::as_str));
            data.push('\n');
        }
        let encrypted = crate::vault::seal(data.as_bytes(), directory)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let result = file.write_all(&encrypted).and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::rename(&temporary, directory.join(FILE)));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }

    pub fn clear(directory: &Path) -> io::Result<()> {
        #[cfg(windows)]
        remove_if_present(&directory.join(LEGACY_FILE))?;
        remove_if_present(&directory.join(FILE))
    }
}

fn read_session(path: &Path) -> io::Result<Option<Vec<u8>>> {
    const MAX_ENVELOPE: u64 = MAX_FILE + 65536;
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut buffer = Vec::new();
    file.take(MAX_ENVELOPE + 1).read_to_end(&mut buffer)?;
    if buffer.len() as u64 > MAX_ENVELOPE {
        return Err(io::Error::other("Saved session is too large"));
    }
    Ok(Some(buffer))
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn saved_url(url: Option<Url>) -> Option<Url> {
    let mut url = url?;
    crate::address::web_address(url.as_str())?;
    url.set_query(None);
    url.set_fragment(None);
    (url.as_str().len() <= MAX_URL).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_tab_order_without_query_or_fragment() {
        let session = Session::decode(
            "route-session-v1\n1\n-\nhttps://example.com/a?token=private#section\nfile:///private\n",
        ).unwrap();
        assert_eq!(session.active, 1);
        assert!(session.tabs[0].is_none());
        assert_eq!(
            session.tabs[1].as_ref().unwrap().as_str(),
            "https://example.com/a"
        );
        assert!(session.tabs[2].is_none());
    }

    #[test]
    fn keeps_active_tab_when_limiting_the_session() {
        let mut tabs = vec![None; 35];
        tabs[34] = Url::parse("https://example.com/active").ok();
        let session = Session::from_open_tabs(tabs, 34);
        assert_eq!(session.tabs.len(), MAX_TABS);
        assert_eq!(session.active, MAX_TABS - 1);
        assert_eq!(
            session.tabs[session.active].as_ref().unwrap().path(),
            "/active"
        );
    }

    #[test]
    fn saves_replaces_and_clears_a_profile_session() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("route-session-{}-{unique}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let first = Session::decode("route-session-v1\n0\nhttps://example.com/first\n").unwrap();
        first.save(&directory).unwrap();
        let second = Session::decode("route-session-v1\n0\nhttps://example.com/second\n").unwrap();
        second.save(&directory).unwrap();
        let restored = Session::load(&directory).unwrap().unwrap();
        assert_eq!(restored.tabs[0].as_ref().unwrap().path(), "/second");
        Session::clear(&directory).unwrap();
        assert!(Session::load(&directory).unwrap().is_none());
        fs::remove_dir(directory).unwrap();
    }
}
