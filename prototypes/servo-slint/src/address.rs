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

#[cfg(test)]
mod tests {
    use super::web_address;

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
