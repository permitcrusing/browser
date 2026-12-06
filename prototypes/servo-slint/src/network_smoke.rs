use std::{env, io, net::IpAddr};

use servo::{Opts, Preferences};
use url::Url;

/// Real network tests use only the fixture addresses supplied by the harness.
pub struct NetworkSmoke {
    pub url: Url,
    pub input: String,
    pub expect_failure: bool,
    pub save_session: bool,
    pub restore_session: bool,
    pub clear_cookies: bool,
}

impl NetworkSmoke {
    pub fn startup(
        address: &str,
        expect_failure: bool,
        opts: &mut Opts,
        prefs: &mut Preferences,
    ) -> io::Result<Self> {
        let url = crate::address::web_address(address)
            .ok_or_else(|| io::Error::other("Invalid network test address"))?;
        let url = require_loopback(url, "test origin")?;
        prefs.network_http_no_proxy.clear();
        prefs.network_http_proxy_uri.clear();
        prefs.network_https_proxy_uri.clear();

        if let Ok(proxy) = env::var("ROUTE_SMOKE_PROXY") {
            let proxy = Url::parse(&proxy)
                .map_err(|error| io::Error::other(format!("test proxy: {error}")))?;
            let proxy = require_loopback(proxy, "test proxy")?;
            if proxy.scheme() != "http" {
                return Err(io::Error::other("Test proxy must use HTTP CONNECT"));
            }
            prefs.network_http_proxy_uri = proxy.to_string();
            prefs.network_https_proxy_uri = proxy.to_string();
        }
        if let Ok(ca) = env::var("ROUTE_SMOKE_CA") {
            opts.certificate_path = Some(ca);
            prefs.network_use_webpki_roots = true;
        }

        Ok(Self {
            url,
            expect_failure,
            input: address.into(),
            save_session: env::var("ROUTE_SMOKE_SESSION").as_deref() == Ok("save"),
            restore_session: env::var("ROUTE_SMOKE_SESSION").as_deref() == Ok("restore"),
            clear_cookies: env::var("ROUTE_SMOKE_CLEAR_COOKIES").as_deref() == Ok("1"),
        })
    }
}

fn require_loopback(url: Url, description: &str) -> io::Result<Url> {
    let loopback = match url.host() {
        Some(url::Host::Ipv4(host)) => IpAddr::V4(host).is_loopback(),
        Some(url::Host::Ipv6(host)) => IpAddr::V6(host).is_loopback(),
        _ => false,
    };
    if !matches!(url.scheme(), "http" | "https")
        || !loopback
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(io::Error::other(format!(
            "{description} requires a loopback HTTP(S) URL"
        )));
    }
    Ok(url)
}
