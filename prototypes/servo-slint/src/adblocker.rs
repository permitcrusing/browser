use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use adblock::{Engine, FilterSet, lists::ParseOptions, request::Request};
use servo::WebResourceRequest;

const LIMIT: u64 = 8 * 1024 * 1024;
const BUILTIN: &str = "||doubleclick.net^$third-party\n||googlesyndication.com^$third-party\n||adnxs.com^$third-party\n";

pub struct AdBlocker(Engine);

impl AdBlocker {
    pub fn load(directory: Option<&Path>) -> io::Result<Self> {
        let custom = match directory {
            Some(directory) => profile_rules(directory)?,
            None => String::new(),
        };
        Ok(Self::with_rules(custom))
    }

    pub fn with_rules(custom: String) -> Self {
        let mut rules = FilterSet::new(false);
        rules.add_filter_list(BUILTIN.to_owned(), ParseOptions::default());
        if !custom.is_empty() {
            rules.add_filter_list(custom, ParseOptions::default());
        }
        Self(Engine::new_with_filter_set(rules))
    }

    pub fn blocks(&self, request: &WebResourceRequest, source: Option<&url::Url>) -> bool {
        if request.is_for_main_frame || !matches!(request.url.scheme(), "http" | "https") {
            return false;
        }
        let source = source.map_or("", url::Url::as_str);
        let kind = match format!("{:?}", request.destination).as_str() {
            "Script" => "script",
            "Style" => "stylesheet",
            "Image" => "image",
            "Font" => "font",
            "Audio" | "Video" | "Track" => "media",
            "Frame" | "Iframe" => "subdocument",
            "Empty" => "xmlhttprequest",
            _ => "other",
        };
        self.matches(request.url.as_str(), source, kind, request.method.as_str())
    }

    fn matches(&self, url: &str, source: &str, kind: &str, method: &str) -> bool {
        Request::new(url, source, kind, method)
            .is_ok_and(|request| self.0.check_network_request(&request).should_block())
    }
}

fn profile_rules(directory: &Path) -> io::Result<String> {
    let file = match File::open(directory.join("adblock.txt")) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(error),
    };
    let mut rules = String::new();
    file.take(LIMIT + 1).read_to_string(&mut rules)?;
    if rules.len() as u64 > LIMIT {
        return Err(io::Error::other("Profile filter list exceeds 8 MiB"));
    }
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_a_matching_request_and_applies_exceptions() {
        let blocker =
            AdBlocker::with_rules("||ads.example^$script\n@@||ads.example/ok.js$script".into());
        let source = "https://page.example/";
        assert!(blocker.matches("https://ads.example/ad.js", source, "script", "GET"));
        assert!(!blocker.matches("https://ads.example/ok.js", source, "script", "GET"));
        assert!(!blocker.matches("https://ads.example/photo", source, "image", "GET"));
    }
}
