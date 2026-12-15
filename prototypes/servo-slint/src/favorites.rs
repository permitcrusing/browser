use std::{
    cell::RefCell,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use url::Url;

use crate::{Preview, SharedTabs, address::web_address, vault};

const FILE: &str = "route-favorites-v1";
const HEADER: &str = "route-favorites-v1";
const LIMIT: usize = 200;
const MAX_URL: usize = 4096;
const MAX_RECORD: u64 = ((MAX_URL + 1) * LIMIT + 4096) as u64;

fn load(directory: &Path) -> io::Result<Vec<Url>> {
    let file = match File::open(directory.join(FILE)) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(MAX_RECORD + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RECORD {
        return Err(io::Error::other("Favorites file is too large"));
    }
    let bytes = vault::open_session(&bytes, directory)?;
    let value = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let mut lines = value.lines();
    if lines.next() != Some(HEADER) {
        return Err(io::Error::other("Invalid Favorites file"));
    }
    let urls: Vec<_> = lines
        .take(LIMIT + 1)
        .map(|line| {
            (line.len() <= MAX_URL)
                .then(|| web_address(line))
                .flatten()
                .ok_or_else(|| io::Error::other("Invalid Favorites address"))
        })
        .collect::<Result<_, _>>()?;
    if urls.len() > LIMIT {
        return Err(io::Error::other("Too many stored favorites"));
    }
    Ok(urls)
}

fn save(directory: Option<&Path>, urls: &[Url]) -> io::Result<()> {
    let Some(directory) = directory else {
        return Ok(());
    };
    let mut value = format!("{HEADER}\n");
    for url in urls {
        value.push_str(url.as_str());
        value.push('\n');
    }
    let bytes = vault::seal_session(value.as_bytes(), directory)?;
    vault::replace_record(&directory.join(FILE), &bytes)
}

fn refresh(window: &Preview, urls: &[Url]) {
    let labels: Vec<SharedString> = urls.iter().map(|url| url.as_str().into()).collect();
    window.set_favorites(ModelRc::new(VecModel::from(labels)));
}

pub fn connect(window: &Preview, tabs: &SharedTabs, directory: Option<PathBuf>) {
    if window.get_private_window() {
        return;
    }
    let initial = match directory.as_deref().map(load).transpose() {
        Ok(urls) => urls.unwrap_or_default(),
        Err(error) => {
            window.set_favorites_message(format!("Could not open favorites: {error}").into());
            return;
        }
    };
    refresh(window, &initial);
    let urls = Rc::new(RefCell::new(initial));

    let add_window = window.as_weak();
    let add_urls = urls.clone();
    let add_tabs = tabs.clone();
    let add_directory = directory.clone();
    window.on_add_favorite(move || {
        let Some(window) = add_window.upgrade() else {
            return;
        };
        let Some(url) = add_tabs.borrow().active().and_then(|view| view.url()) else {
            return;
        };
        let Some(url) = web_address(url.as_str()) else {
            return;
        };
        let mut current = add_urls.borrow_mut();
        if current.contains(&url) {
            window.set_favorites_message("Already in favorites.".into());
        } else if current.len() >= LIMIT || url.as_str().len() > MAX_URL {
            window.set_favorites_message("Favorites limit reached or address is too long.".into());
        } else {
            let mut next = current.clone();
            next.insert(0, url);
            match save(add_directory.as_deref(), &next) {
                Ok(()) => {
                    *current = next;
                    refresh(&window, &current);
                    window.set_favorites_message("".into());
                }
                Err(error) => {
                    window.set_favorites_message(format!("Could not save favorite: {error}").into())
                }
            }
        }
        window.invoke_open_browser_page(2);
    });

    let remove_window = window.as_weak();
    let remove_urls = urls.clone();
    window.on_remove_favorite(move |index| {
        let Some(window) = remove_window.upgrade() else {
            return;
        };
        let mut current = remove_urls.borrow_mut();
        if index < 0 || index as usize >= current.len() {
            return;
        }
        let mut next = current.clone();
        next.remove(index as usize);
        match save(directory.as_deref(), &next) {
            Ok(()) => {
                *current = next;
                refresh(&window, &current);
                window.set_favorites_message("".into());
            }
            Err(error) => {
                window.set_favorites_message(format!("Could not remove favorite: {error}").into())
            }
        }
    });

    let open_window = window.as_weak();
    window.on_open_favorite(move |index| {
        let Some(window) = open_window.upgrade() else {
            return;
        };
        let Some(url) = urls.borrow().get(index as usize).cloned() else {
            return;
        };
        window.invoke_new_tab();
        if window.get_browser_page() == 0 {
            window.invoke_navigate(url.as_str().into());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn favorites_round_trip_and_replace_existing_record() -> io::Result<()> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("route-favorites-{stamp}"));
        fs::create_dir(&directory)?;
        let result = (|| {
            let url = Url::parse("https://example.test/books?q=rust").unwrap();
            save(Some(&directory), std::slice::from_ref(&url))?;
            assert_eq!(load(&directory)?, [url]);
            save(Some(&directory), &[])?;
            assert!(load(&directory)?.is_empty());
            Ok(())
        })();
        fs::remove_dir_all(&directory)?;
        result
    }
}

