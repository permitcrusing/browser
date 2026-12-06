use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const FILE: &str = "route-autofill.dpapi";
const MAX_FIELD: usize = 512;

pub struct Contact {
    pub name: String,
    pub email: String,
}

impl Contact {
    pub fn save(&self, directory: &Path) -> io::Result<()> {
        for field in [&self.name, &self.email] {
            if field.len() > MAX_FIELD || field.chars().any(char::is_control) {
                return Err(io::Error::other(
                    "Contact fields must be single-line and at most 512 bytes",
                ));
            }
        }
        if self.name.is_empty() && self.email.is_empty() {
            return Err(io::Error::other("Enter a name or email address"));
        }
        let bytes = format!("{}\n{}", self.name, self.email);
        let encrypted = crate::vault::seal_contact(bytes.as_bytes(), directory)?;
        crate::vault::replace_record(&directory.join(FILE), &encrypted)
    }

    pub fn load(directory: &Path) -> io::Result<Self> {
        let file = fs::File::open(directory.join(FILE))?;
        let mut bytes = Vec::new();
        file.take(65_537).read_to_end(&mut bytes)?;
        if bytes.len() > 65_536 {
            return Err(io::Error::other("Autofill record is too large"));
        }
        let clear = crate::vault::open_contact(&bytes, directory)?;
        let clear = std::str::from_utf8(&clear).map_err(io::Error::other)?;
        let (name, email) = clear
            .split_once('\n')
            .ok_or_else(|| io::Error::other("Invalid autofill record"))?;
        Ok(Self {
            name: name.into(),
            email: email.into(),
        })
    }

    pub fn clear(directory: &Path) -> io::Result<()> {
        match fs::remove_file(directory.join(FILE)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub fn script(&self, origin: &str) -> String {
        format!(
            r#"(() => {{
            if (self !== top || location.origin !== {} || location.protocol !== "https:") return false;
            const form = document.activeElement?.form;
            if (!(form instanceof HTMLFormElement)) return false;
            const action = new URL(form.action, location.href);
            if (action.origin !== location.origin) return false;
            let filled = false;
            for (const [field, value] of [["name", {}], ["email", {}]]) {{
                if (!value) continue;
                const input = form.querySelector('input[autocomplete="' + field + '"]');
                if (!input || input.value || input.disabled || input.readOnly ||
                    input.getClientRects().length === 0 || !["text", "email"].includes(input.type)) continue;
                input.value = value;
                input.dispatchEvent(new Event("input", {{ bubbles: true }}));
                filled = true;
            }}
            return filled;
        }})()"#,
            js_string(origin),
            js_string(&self.name),
            js_string(&self.email)
        )
    }
}

fn js_string(value: &str) -> String {
    use std::fmt::Write as _;
    let mut quoted = String::from("\"");
    for code in value.encode_utf16() {
        write!(quoted, "\\u{code:04x}").expect("writing to a string");
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_quotes_and_source_text_as_data() {
        assert_eq!(js_string("\"😀"), r#""\u0022\ud83d\ude00""#);
        let contact = Contact {
            name: "ROUTE test".into(),
            email: "".into(),
        };
        let script = contact.script("https://example.test");
        assert!(script.contains("location.origin !=="));
        assert!(script.contains("action.origin !== location.origin"));
        assert!(!script.contains("ROUTE test"));
    }

    #[cfg(windows)]
    #[test]
    fn protects_replaces_and_removes_one_contact_per_profile() -> io::Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "route-contact-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&directory)?;
        let result = (|| {
            let contact = Contact {
                name: "Example Name".into(),
                email: "private@example.test".into(),
            };
            contact.save(&directory)?;
            let file = fs::read(directory.join(FILE))?;
            assert!(
                !file
                    .windows(contact.email.len())
                    .any(|part| part == contact.email.as_bytes())
            );
            assert!(crate::vault::open_session(&file, &directory).is_err());
            assert_eq!(Contact::load(&directory)?.email, contact.email);
            let updated = Contact {
                name: "Updated".into(),
                email: String::new(),
            };
            updated.save(&directory)?;
            assert_eq!(Contact::load(&directory)?.name, updated.name);
            Contact::clear(&directory)?;
            assert!(!directory.join(FILE).exists());
            Ok(())
        })();
        result.and(fs::remove_dir(&directory))
    }
}
