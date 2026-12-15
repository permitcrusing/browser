use std::{
    cell::RefCell,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use url::Url;

use crate::{FavoritesWindow, Preview, SharedTabs, address::web_address, vault};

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

fn refresh(window: &FavoritesWindow, urls: &[Url]) {
    let labels: Vec<SharedString> = urls.iter().map(|url| url.as_str().into()).collect();
    window.set_favorites(ModelRc::new(VecModel::from(labels)));
}

struct Favorites {
    urls: Vec<Url>,
    directory: Option<PathBuf>,
}

impl Favorites {
    fn add(&mut self, input: &str) -> io::Result<()> {
        let url =
            web_address(input).ok_or_else(|| io::Error::other("Enter an HTTP(S) address."))?;
        if self.urls.contains(&url) {
            return Err(io::Error::other("Already in favorites."));
        }
        if self.urls.len() >= LIMIT || url.as_str().len() > MAX_URL {
            return Err(io::Error::other(
                "Favorites limit reached or address is too long.",
            ));
        }
        let mut next = self.urls.clone();
        next.insert(0, url);
        self.replace(next)
    }

    fn replace(&mut self, next: Vec<Url>) -> io::Result<()> {
        save(self.directory.as_deref(), &next)?;
        self.urls = next;
        Ok(())
    }
}

fn display_result(window: &FavoritesWindow, favorites: &Favorites, result: io::Result<()>) -> bool {
    match result {
        Ok(()) => {
            refresh(window, &favorites.urls);
            window.set_message("".into());
            true
        }
        Err(error) => {
            window.set_message(error.to_string().into());
            false
        }
    }
}

pub fn connect(
    window: &Preview,
    tabs: &SharedTabs,
    directory: Option<PathBuf>,
) -> Result<(), slint::PlatformError> {
    if window.get_private_window() {
        return Ok(());
    }

    let panel = FavoritesWindow::new()?;
    let main_window = window.as_weak();
    let show_panel = panel.clone_strong();
    window.on_open_favorites(move || {
        if let Some(window) = main_window.upgrade() {
            show_panel.set_dark(window.get_dark());
            if let Err(error) = show_panel.show() {
                window.set_navigation_error(format!("Could not open Favorites: {error}").into());
            }
        }
    });

    let main_window = window.as_weak();
    let theme_panel = panel.as_weak();
    window.on_update_favorites_theme(move || {
        if let (Some(window), Some(panel)) = (main_window.upgrade(), theme_panel.upgrade()) {
            panel.set_dark(window.get_dark());
        }
    });

    let initial = match directory.as_deref().map(load).transpose() {
        Ok(urls) => urls.unwrap_or_default(),
        Err(error) => {
            panel.set_message(format!("Could not open favorites: {error}").into());
            return Ok(());
        }
    };
    refresh(&panel, &initial);
    let favorites = Rc::new(RefCell::new(Favorites {
        urls: initial,
        directory,
    }));

    let add_panel = panel.as_weak();
    let add_favorites = favorites.clone();
    panel.on_add_link(move |input| {
        let Some(panel) = add_panel.upgrade() else {
            return false;
        };
        let mut favorites = add_favorites.borrow_mut();
        let result = favorites.add(input.as_str());
        display_result(&panel, &favorites, result)
    });

    let main_window = window.as_weak();
    let star_tabs = tabs.clone();
    let star_panel = panel.as_weak();
    window.on_add_favorite(move || {
        let Some(url) = star_tabs.borrow().active().and_then(|view| view.url()) else {
            return;
        };
        if let (Some(window), Some(panel)) = (main_window.upgrade(), star_panel.upgrade()) {
            panel.invoke_add_link(url.as_str().into());
            window.invoke_open_favorites();
        }
    });

    let remove_panel = panel.as_weak();
    let remove_favorites = favorites.clone();
    panel.on_remove_link(move |index| {
        let Some(panel) = remove_panel.upgrade() else {
            return;
        };
        let mut favorites = remove_favorites.borrow_mut();
        if index < 0 || index as usize >= favorites.urls.len() {
            return;
        }
        let mut next = favorites.urls.clone();
        next.remove(index as usize);
        let result = favorites.replace(next);
        display_result(&panel, &favorites, result);
    });

    let main_window = window.as_weak();
    let open_tabs = tabs.clone();
    panel.on_open_link(move |index| {
        let Some(window) = main_window.upgrade() else {
            return;
        };
        let Some(url) = favorites.borrow().urls.get(index as usize).cloned() else {
            return;
        };
        let before = open_tabs.borrow().views.len();
        window.invoke_new_tab();
        if open_tabs.borrow().views.len() > before {
            window.invoke_navigate(url.as_str().into());
            window.window().request_redraw();
        }
    });
    Ok(())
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
