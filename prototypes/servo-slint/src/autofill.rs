use std::{
    fs,
    io::{self, Read},
    path::Path,
};

const FILE: &str = "route-autofill.dpapi";
const MAX_FIELD: usize = 512;

#[derive(Default)]
pub struct Contact {
    pub name: String,
    pub email: String,
    pub telephone: String,
    pub street: String,
    pub city: String,
    pub postal_code: String,
}

impl Contact {
    pub fn save(&self, directory: &Path) -> io::Result<()> {
        let fields = [
            &self.name,
            &self.email,
            &self.telephone,
            &self.street,
            &self.city,
            &self.postal_code,
        ];
        for field in fields {
            if field.len() > MAX_FIELD || field.chars().any(char::is_control) {
                return Err(io::Error::other(
                    "Contact fields must be single-line and at most 512 bytes",
                ));
            }
        }
        if fields.iter().all(|field| field.is_empty()) {
            return Err(io::Error::other("Enter at least one contact detail"));
        }
        let bytes = fields.map(String::as_str).join("\n");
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
        Self::decode(clear)
    }

    fn decode(clear: &str) -> io::Result<Self> {
        let fields: Vec<_> = clear.split('\n').collect();
        match fields.as_slice() {
            [name, email] => Ok(Self {
                name: (*name).into(),
                email: (*email).into(),
                ..Self::default()
            }),
            [name, email, telephone, street, city, postal_code] => Ok(Self {
                name: (*name).into(),
                email: (*email).into(),
                telephone: (*telephone).into(),
                street: (*street).into(),
                city: (*city).into(),
                postal_code: (*postal_code).into(),
            }),
            _ => Err(io::Error::other("Invalid autofill record")),
        }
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
            const action = new URL(form.getAttribute("action") || location.href, document.baseURI);
            if (action.origin !== location.origin) return false;
            let filled = false;
            for (const [field, value] of [["name", {}], ["email", {}], ["tel", {}], ["address-line1", {}], ["address-level2", {}], ["postal-code", {}]]) {{
                if (!value) continue;
                const input = form.querySelector('input[autocomplete="' + field + '"]');
                if (!input || input.value || input.disabled || input.readOnly ||
                    input.getClientRects().length === 0 || !["text", "email", "tel"].includes(input.type)) continue;
                input.value = value;
                input.dispatchEvent(new Event("input", {{ bubbles: true }}));
                filled = true;
            }}
            return filled;
        }})()"#,
            js_string(origin),
            js_string(&self.name),
            js_string(&self.email),
            js_string(&self.telephone),
            js_string(&self.street),
            js_string(&self.city),
            js_string(&self.postal_code)
        )
    }
}

pub(crate) fn js_string(value: &str) -> String {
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
            ..Contact::default()
        };
        let script = contact.script("https://example.test");
        assert!(script.contains("location.origin !=="));
        assert!(script.contains("action.origin !== location.origin"));
        assert!(!script.contains("ROUTE test"));
    }

    #[test]
    fn reads_legacy_two_field_contacts() {
        let contact = Contact::decode("Name\nmail@example.test").unwrap();
        assert_eq!(contact.email, "mail@example.test");
        assert!(contact.telephone.is_empty());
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
                telephone: "555 0100".into(),
                ..Contact::default()
            };
            contact.save(&directory)?;
            let file = fs::read(directory.join(FILE))?;
            assert!(
                !file
                    .windows(contact.email.len())
                    .any(|part| part == contact.email.as_bytes())
            );
            assert!(crate::vault::open_session(&file, &directory).is_err());
            let restored = Contact::load(&directory)?;
            assert_eq!(restored.email, contact.email);
            assert_eq!(restored.telephone, contact.telephone);
            let updated = Contact {
                name: "Updated".into(),
                email: String::new(),
                ..Contact::default()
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
