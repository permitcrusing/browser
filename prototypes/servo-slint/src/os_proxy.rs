use std::{io, path::Path};

use url::Url;

pub fn effective_proxy(directory: &Path, configured: Option<Url>) -> io::Result<Option<Url>> {
    if !directory.join("require-os-proxy").try_exists()? {
        #[cfg(windows)]
        reject_unmarked_protected_image()?;
        return Ok(configured);
    }
    let proxy =
        configured.ok_or_else(|| io::Error::other("OS proxy isolation requires proxy.txt"))?;
    isolated_relay(&proxy).map(Some)
}

#[cfg(target_os = "linux")]
fn isolated_relay(configured: &Url) -> io::Result<Url> {
    let unavailable =
        || io::Error::other("Launch this profile with the Linux required-proxy launcher");
    if std::env::var("ROUTE_ISOLATED_PROXY_UPSTREAM").as_deref() != Ok(configured.as_str()) {
        return Err(unavailable());
    }
    let interfaces = std::fs::read_to_string("/proc/net/dev")?;
    let mut names = interfaces
        .lines()
        .skip(2)
        .filter_map(|line| line.split_once(':'))
        .map(|(name, _)| name.trim());
    if names.next() != Some("lo") || names.next().is_some() {
        return Err(unavailable());
    }
    let port = std::env::var("ROUTE_ISOLATED_PROXY_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| *port != 0)
        .ok_or_else(unavailable)?;
    Url::parse(&format!("http://127.0.0.1:{port}/")).map_err(io::Error::other)
}

#[cfg(windows)]
pub fn reject_unmarked_protected_image() -> io::Result<()> {
    if crate::windows_proxy::is_protected_image() {
        return Err(io::Error::other(
            "route-protected.exe needs a profile marked require-os-proxy",
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn isolated_relay(proxy: &Url) -> io::Result<Url> {
    crate::windows_proxy::verify(proxy)?;
    Ok(proxy.clone())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn isolated_relay(_: &Url) -> io::Result<Url> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "OS proxy isolation is only available on Linux",
    ))
}
