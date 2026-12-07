use std::collections::{HashMap, VecDeque};

use servo::WebViewId;
use url::Url;

const LIMIT: usize = 100;

#[derive(Default)]
pub struct NetworkJournal(HashMap<WebViewId, VecDeque<String>>);

impl NetworkJournal {
    pub fn record(
        &mut self,
        tab: WebViewId,
        method: &str,
        url: &Url,
        page: bool,
        redirect: bool,
        blocked: bool,
    ) {
        if let Some(entry) = request_entry(method, url, page, redirect, blocked) {
            push_entry(self.0.entry(tab).or_default(), entry);
        }
    }

    pub fn record_fetch(&mut self, fetch: net::route_observer::CompletedFetch) {
        let kind = if fetch.page { "Page" } else { "Resource" };
        let redirect = if matches!(fetch.status, Some(301 | 302 | 303 | 307 | 308)) {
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
        push_entry(self.0.entry(fetch.tab).or_default(), row);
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
        push_entry(self.0.entry(tab).or_default(), row);
    }

    pub fn entries(&self, tab: WebViewId) -> impl Iterator<Item = &str> {
        self.0.get(&tab).into_iter().flatten().map(String::as_str)
    }

    pub fn clear(&mut self, tab: WebViewId) {
        self.0.remove(&tab);
    }
}

fn push_entry(entries: &mut VecDeque<String>, entry: String) {
    if entries.len() == LIMIT {
        entries.pop_back();
    }
    entries.push_front(entry);
}

fn request_entry(
    method: &str,
    url: &Url,
    page: bool,
    redirect: bool,
    blocked: bool,
) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let kind = match (page, redirect, blocked) {
        (_, _, true) => "Blocked",
        (_, true, false) => "Redirect",
        (true, false, false) => "Page",
        (false, false, false) => "Resource",
    };
    let method: String = method.chars().take(16).collect();
    Some(format!(
        "{method}  {}  · {kind}",
        url.origin().ascii_serialization()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_origin_and_drops_other_schemes() {
        let url = Url::parse("https://name:secret@example.com:8443/private?token=value#fragment")
            .unwrap();
        assert_eq!(
            request_entry("GET", &url, true, false, false).as_deref(),
            Some("GET  https://example.com:8443  · Page")
        );
        let data = Url::parse("data:text/html,private").unwrap();
        assert!(request_entry("GET", &data, true, false, false).is_none());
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
