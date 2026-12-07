use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read},
    path::Path,
};

const FILE: &str = "clear-site-data-on-exit.txt";
const MAX_RULES: usize = 256;
const MAX_FILE: u64 = 65_536;

#[derive(Default)]
pub struct Retention(BTreeSet<String>);

impl Retention {
    pub fn load(directory: &Path) -> io::Result<Self> {
        let file = match File::open(directory.join(FILE)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut data = String::new();
        file.take(MAX_FILE + 1).read_to_string(&mut data)?;
        if data.len() as u64 > MAX_FILE {
            return Err(io::Error::other("Site retention rules file is too large"));
        }
        let sites: BTreeSet<_> = data.lines().map(str::to_owned).collect();
        if sites.len() > MAX_RULES || !sites.iter().all(|site| valid_site(site)) {
            return Err(io::Error::other("Invalid site retention rules"));
        }
        Ok(Self(sites))
    }

    pub fn contains(&self, site: &str) -> bool {
        self.0.contains(site)
    }

    pub fn sites(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    pub fn toggle(&mut self, directory: &Path, site: &str) -> io::Result<()> {
        if !valid_site(site) {
            return Err(io::Error::other("Invalid site for retention rule"));
        }
        let mut next = self.0.clone();
        if !next.remove(site) {
            if next.len() == MAX_RULES {
                return Err(io::Error::other("Too many site retention rules"));
            }
            next.insert(site.into());
        }
        let data = next
            .iter()
            .map(|site| format!("{site}\n"))
            .collect::<String>();
        crate::vault::replace_record(&directory.join(FILE), data.as_bytes())?;
        self.0 = next;
        Ok(())
    }
}

fn valid_site(site: &str) -> bool {
    !site.is_empty()
        && site.len() <= 253
        && (site.parse::<std::net::IpAddr>().is_ok()
            || matches!(url::Host::parse(site), Ok(url::Host::Domain(domain)) if domain == site))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_rules_do_not_accept_urls_or_credentials() {
        for site in ["example.org", "localhost", "127.0.0.1", "::1"] {
            assert!(valid_site(site), "{site}");
        }
        for site in ["", "http://example.org", "user@example.org", "one\ntwo"] {
            assert!(!valid_site(site), "{site}");
        }
    }
}
