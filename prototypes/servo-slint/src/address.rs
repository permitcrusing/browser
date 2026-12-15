use url::{Host, Url};

/// Parse an HTTP(S) address, defaulting to HTTPS when the user omits the scheme.
pub fn web_address(input: &str) -> Option<Url> {
    let input = input.trim();
    if input.contains('\\') || input.chars().any(char::is_control) {
        return None;
    }

    let explicit = input
        .split_once("://")
        .filter(|(scheme, _)| !scheme.contains(['/', '?', '#']));
    let authority = match explicit {
        Some((scheme, rest))
            if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") =>
        {
            rest
        }
        Some(_) => return None,
        None => input,
    }
    .split(['/', '?', '#'])
    .next()?;
    if authority.is_empty() || authority.contains('@') || authority.ends_with(':') {
        return None;
    }

    let url = if explicit.is_some() {
        Url::parse(input).ok()?
    } else {
        Url::parse(&format!("https://{input}")).ok()?
    };
    match url.host()? {
        Host::Domain(domain)
            if explicit.is_some()
                || domain.eq_ignore_ascii_case("localhost")
                || domain.trim_end_matches('.').contains('.') =>
        {
            Some(url)
        }
        Host::Ipv4(_) | Host::Ipv6(_) => Some(url),
        _ => None,
    }
}

/// Search is sent only after the user submits a query. Preserve rejected URL-like input.
pub const SEARCH_ENGINES: [(&str, &str, &str); 3] = [
    ("duckduckgo", "https://duckduckgo.com/", "q"),
    ("google", "https://www.google.com/search", "q"),
    ("bing", "https://www.bing.com/search", "q"),
];

pub fn address_or_search(input: &str, engine: usize) -> Option<Url> {
    if let Some(url) = web_address(input) {
        return Some(url);
    }
    let input = input.trim();
    if input.is_empty()
        || input.len() > 2048
        || input.chars().any(char::is_control)
        || input.contains([':', '/', '\\', '@'])
    {
        return None;
    }
    let (_, endpoint, key) = SEARCH_ENGINES.get(engine).unwrap_or(&SEARCH_ENGINES[0]);
    let mut url = Url::parse(endpoint).expect("fixed search URL");
    url.query_pairs_mut().append_pair(key, input);
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::{address_or_search, web_address};

    #[test]
    fn search_encodes_the_query_and_keeps_urls_out_of_search() {
        let query = address_or_search("Rust & Servo", 0).unwrap();
        for (engine, host) in [(1, "www.google.com"), (2, "www.bing.com")] {
            let query = address_or_search("Rust & Servo", engine).unwrap();
            assert_eq!(query.host_str(), Some(host));
            assert_eq!(query.query_pairs().next().unwrap().1, "Rust & Servo");
        }
        assert_eq!(query.host_str(), Some("duckduckgo.com"));
        assert_eq!(query.query_pairs().next().unwrap().1, "Rust & Servo");
        assert_eq!(
            address_or_search("example.org", 0).unwrap().as_str(),
            "https://example.org/"
        );
        assert!(address_or_search("https://user:pass@example.org/", 0).is_none());
        assert!(address_or_search("file:///private", 0).is_none());
    }

    #[test]
    fn keeps_an_explicit_http_or_https_scheme() {
        assert_eq!(
            web_address("  HtTpS://example.com/a  ").unwrap().as_str(),
            "https://example.com/a"
        );
        assert_eq!(
            web_address("http://127.0.0.1:8080/").unwrap().as_str(),
            "http://127.0.0.1:8080/"
        );
    }

    #[test]
    fn defaults_bare_domains_and_ips_to_https() {
        for (input, expected) in [
            ("example.com", "https://example.com/"),
            (
                "www.example.com/a?next=https://example.net#top",
                "https://www.example.com/a?next=https://example.net#top",
            ),
            ("пример.рф", "https://xn--e1afmkfd.xn--p1ai/"),
            ("localhost:8443", "https://localhost:8443/"),
            ("127.0.0.1:4443/a", "https://127.0.0.1:4443/a"),
            ("[::1]:4443/a", "https://[::1]:4443/a"),
        ] {
            assert_eq!(web_address(input).unwrap().as_str(), expected, "{input}");
        }
    }

    #[test]
    fn rejects_non_web_addresses_credentials_and_malformed_input() {
        for input in [
            "",
            "search words",
            "file:///test",
            "ftp://example.com",
            "javascript:alert(1)",
            "data:text/html,test",
            "https://user:password@example.com/",
            "user@example.com",
            "https://@example.com/",
            "https:///example.com",
            "//example.com",
            "https:example.com",
            "examp\nle.com",
            "example.com\\evil.test",
        ] {
            assert!(web_address(input).is_none(), "{input}");
        }
    }
}
