use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use servo::WebViewId;
use url::Url;

const LIMIT: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Other,
    HttpError,
    NoResponse,
    Redirect,
    Blocked,
}

impl Outcome {
    fn from_status(status: Option<u16>) -> Self {
        match status {
            None => Self::NoResponse,
            Some(400..=599) => Self::HttpError,
            Some(301 | 302 | 303 | 307 | 308) => Self::Redirect,
            Some(_) => Self::Other,
        }
    }

    pub fn from_filter(index: i32) -> Option<Self> {
        match index {
            1 => Some(Self::HttpError),
            2 => Some(Self::NoResponse),
            3 => Some(Self::Redirect),
            4 => Some(Self::Blocked),
            _ => None,
        }
    }
}

struct Entry {
    origin: String,
    label: String,
    outcome: Outcome,
    elapsed: Option<Duration>,
}

#[derive(Default)]
pub struct NetworkJournal(HashMap<WebViewId, VecDeque<Entry>>);

impl NetworkJournal {
    pub fn record_blocked(&mut self, tab: WebViewId, method: &str, url: &Url) {
        if let Some(origin) = http_origin(url) {
            let method: String = method.chars().take(16).collect();
            let label = format!("{method}  {origin}  · Blocked");
            self.push(tab, origin, label, Outcome::Blocked, None);
        }
    }

    pub fn record_fetch(&mut self, fetch: net::route_observer::CompletedFetch) {
        let kind = if fetch.page { "Page" } else { "Resource" };
        let outcome = Outcome::from_status(fetch.status);
        let redirect = if outcome == Outcome::Redirect {
            " · Redirect"
        } else {
            ""
        };
        let status = fetch
            .status
            .map_or_else(|| "No HTTP response".into(), |code| format!("HTTP {code}"));
        let row = format!(
            "{}  {}  · {kind}{redirect} · {status} · {} ms",
            fetch.method,
            fetch.origin,
            fetch.elapsed.as_millis()
        );
        self.push(fetch.tab, fetch.origin, row, outcome, Some(fetch.elapsed));
    }

    pub fn record_download(&mut self, tab: WebViewId, update: &crate::downloads::Update) {
        let details = &update.details;
        let status = details
            .status
            .map_or_else(|| "No HTTP response".into(), |code| format!("HTTP {code}"));
        let redirects = if details.redirects == 0 {
            String::new()
        } else {
            format!(" · Redirects {}", details.redirects)
        };
        let row = format!(
            "GET  {}  · Download · {status} · {} ms · {}{redirects}",
            details.origin,
            details.elapsed.as_millis(),
            update.result.journal_label()
        );
        self.push(
            tab,
            details.origin.clone(),
            row,
            Outcome::from_status(details.status),
            Some(details.elapsed),
        );
    }

    fn push(
        &mut self,
        tab: WebViewId,
        origin: String,
        label: String,
        outcome: Outcome,
        elapsed: Option<Duration>,
    ) {
        push_entry(
            self.0.entry(tab).or_default(),
            Entry {
                origin,
                label,
                outcome,
                elapsed,
            },
        );
    }

    pub fn has_entries(&self, tab: WebViewId) -> bool {
        self.0.get(&tab).is_some_and(|entries| !entries.is_empty())
    }

    pub fn entries<'a>(
        &'a self,
        tab: WebViewId,
        outcome: Option<Outcome>,
        search: &str,
        slowest_first: bool,
    ) -> impl Iterator<Item = &'a str> + use<'a> {
        let entries = self.0.get(&tab).into_iter().flatten().filter(move |entry| {
            outcome.is_none_or(|outcome| entry.outcome == outcome) && entry.origin.contains(search)
        });
        let mut entries: Vec<_> = entries.collect();
        if slowest_first {
            entries.sort_by_key(|entry| Reverse(entry.elapsed));
        }
        entries.into_iter().map(|entry| entry.label.as_str())
    }

    pub fn clear(&mut self, tab: WebViewId) {
        self.0.remove(&tab);
    }
}

fn push_entry<T>(entries: &mut VecDeque<T>, entry: T) {
    if entries.len() == LIMIT {
        entries.pop_back();
    }
    entries.push_front(entry);
}

fn http_origin(url: &Url) -> Option<String> {
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_origin_and_drops_other_schemes() {
        let url = Url::parse("https://name:secret@example.com:8443/private?token=value#fragment")
            .unwrap();
        assert_eq!(
            http_origin(&url).as_deref(),
            Some("https://example.com:8443")
        );
        let data = Url::parse("data:text/html,private").unwrap();
        assert!(http_origin(&data).is_none());
    }

    #[test]
    fn distinguishes_response_categories() {
        assert!(Outcome::from_status(Some(404)) == Outcome::HttpError);
        assert!(Outcome::from_status(Some(503)) == Outcome::HttpError);
        assert!(Outcome::from_status(Some(302)) == Outcome::Redirect);
        assert!(Outcome::from_status(Some(304)) == Outcome::Other);
        assert!(Outcome::from_status(None) == Outcome::NoResponse);
    }

    #[test]
    fn keeps_only_the_latest_hundred_entries() {
        let mut entries = VecDeque::new();
        for index in 0..=LIMIT {
            push_entry(&mut entries, index.to_string());
        }
        assert_eq!(entries.len(), LIMIT);
        assert_eq!(entries.front().map(String::as_str), Some("100"));
        assert_eq!(entries.back().map(String::as_str), Some("1"));
    }
}
