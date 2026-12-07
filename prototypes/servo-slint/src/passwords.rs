use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use ring::digest::{SHA256, digest};
use windows::{
    Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier},
    Win32::{
        Foundation::HWND,
        System::WinRT::{
            IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
    },
    core::{HSTRING, factory},
};
use windows_future::IAsyncOperation;

pub struct Verification(());

pub fn verify(hwnd: isize) -> Option<Verification> {
    // This function runs on a newly spawned worker so the UI remains responsive.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // RoInitialize succeeded on this same thread.
            unsafe { RoUninitialize() };
        }
    }
    let _apartment = Apartment;
    let verifier = factory::<UserConsentVerifier, IUserConsentVerifierInterop>().ok()?;
    let message = HSTRING::from("Confirm your identity to use the ROUTE password manager.");
    // The HWND was obtained from the live browser window. Windows validates it.
    let operation = unsafe {
        verifier
            .RequestVerificationForWindowAsync::<IAsyncOperation<UserConsentVerificationResult>>(
                HWND(hwnd as *mut _),
                &message,
            )
    }
    .ok()?;
    (operation.join().ok()? == UserConsentVerificationResult::Verified).then_some(Verification(()))
}

pub struct Credential {
    username: String,
    password: String,
}

impl Credential {
    pub fn new(username: String, password: String) -> io::Result<Self> {
        if username.len() > 1024
            || password.is_empty()
            || password.len() > 4096
            || username
                .chars()
                .chain(password.chars())
                .any(char::is_control)
        {
            return Err(io::Error::other(
                "Enter a password and use single-line values",
            ));
        }
        Ok(Self { username, password })
    }

    fn file(profile: &Path, origin: &str) -> PathBuf {
        let hash = digest(&SHA256, origin.as_bytes());
        let hash: String = hash
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        profile.join(format!("login-{hash}.dpapi"))
    }

    pub fn save(&self, profile: &Path, origin: &str, _: &Verification) -> io::Result<()> {
        let value = format!("{}\n{}", self.username, self.password);
        let encrypted = crate::vault::seal_login(value.as_bytes(), profile, origin)?;
        crate::vault::replace_record(&Self::file(profile, origin), &encrypted)
    }

    pub fn load(profile: &Path, origin: &str, _: &Verification) -> io::Result<Self> {
        let file = File::open(Self::file(profile, origin))?;
        let mut contents = Vec::new();
        file.take(65_537).read_to_end(&mut contents)?;
        if contents.len() > 65_536 {
            return Err(io::Error::other("Saved login is too large"));
        }
        let clear = crate::vault::open_login(&contents, profile, origin)?;
        let clear = std::str::from_utf8(&clear).map_err(io::Error::other)?;
        let (username, password) = clear
            .split_once('\n')
            .ok_or_else(|| io::Error::other("Invalid saved login"))?;
        Self::new(username.into(), password.into())
    }

    pub fn remove(profile: &Path, origin: &str, _: &Verification) -> io::Result<()> {
        match fs::remove_file(Self::file(profile, origin)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub fn fill_script(&self, origin: &str) -> String {
        use crate::autofill::js_string;
        format!(
            r#"(() => {{
            if (self !== top || location.protocol !== "https:" || location.origin !== {}) return false;
            const password = document.activeElement;
            if (!(password instanceof HTMLInputElement) || password.type !== "password" ||
                password.disabled || password.readOnly || password.value ||
                password.getClientRects().length === 0 ||
                password.autocomplete.split(/\s+/).includes("new-password")) return false;
            const form = password.form;
            if (!(form instanceof HTMLFormElement) ||
                new URL(form.getAttribute("action") || location.href, document.baseURI).origin !== location.origin) return false;
            const username = form.querySelector('input[autocomplete~="username"]');
            if (username && !username.value && !username.readOnly && !username.disabled &&
                ["text", "email"].includes(username.type) && username.getClientRects().length > 0) {{
                username.value = {};
            }}
            password.value = {};
            if (username) username.dispatchEvent(new Event("input", {{ bubbles: true }}));
            password.dispatchEvent(new Event("input", {{ bubbles: true }}));
            return true;
        }})()"#,
            js_string(origin),
            js_string(&self.username),
            js_string(&self.password)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_password_records_are_bound_to_an_https_origin() -> io::Result<()> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("route-login-{}-{stamp}", std::process::id()));
        fs::create_dir(&directory)?;
        let result = (|| {
            let origin = "https://example.test";
            let other = "https://other.example.test";
            let verification = Verification(());
            let login = Credential::new("example".into(), "fixture-secret".into())?;
            login.save(&directory, origin, &verification)?;
            let raw = fs::read(Credential::file(&directory, origin))?;
            assert!(!raw.windows(14).any(|window| window == b"fixture-secret"));
            assert!(crate::vault::open_login(&raw, &directory, other).is_err());
            assert!(
                crate::vault::open_login(&raw, Path::new("different-profile"), origin).is_err()
            );
            assert_eq!(
                Credential::load(&directory, origin, &verification)?.password,
                "fixture-secret"
            );
            let script = login.fill_script(origin);
            assert!(!script.contains("fixture-secret"));
            assert!(script.contains("location.origin !=="));
            Credential::remove(&directory, origin, &verification)?;
            assert!(!Credential::file(&directory, origin).exists());
            Ok(())
        })();
        result.and(fs::remove_dir(&directory))
    }
}
