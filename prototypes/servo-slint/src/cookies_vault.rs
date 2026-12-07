use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

pub const ENCRYPTED: &str = "cookie_jar.dpapi";
const LEGACY: &str = "cookie_jar.json";
const MAX_CLEAR: u64 = 32 * 1024 * 1024;
const MAX_ENVELOPE: u64 = MAX_CLEAR + 65_536;

pub fn install() -> io::Result<()> {
    servo_base::install_cookie_storage(read_or_migrate, write)
}

fn read_or_migrate(directory: &Path) -> io::Result<Option<Vec<u8>>> {
    let legacy = directory.join(LEGACY);
    if let Some(encrypted) = read_limited(&directory.join(ENCRYPTED), MAX_ENVELOPE)? {
        let bytes = crate::vault::open_cookies(&encrypted, directory)?;
        if bytes.len() as u64 > MAX_CLEAR {
            return Err(io::Error::other(
                "Protected cookie jar exceeds its size limit",
            ));
        }
        remove_if_present(&legacy)?;
        return Ok(Some(bytes));
    }
    let Some(bytes) = read_limited(&legacy, MAX_CLEAR)? else {
        return Ok(None);
    };
    write(directory, &bytes)?;
    remove_if_present(&legacy)?;
    Ok(Some(bytes))
}

fn write(directory: &Path, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() as u64 > MAX_CLEAR {
        return Err(io::Error::other("Cookie jar exceeds its size limit"));
    }
    let encrypted = crate::vault::seal_cookies(bytes, directory)?;
    crate::vault::replace_record(&directory.join(ENCRYPTED), &encrypted)
}

fn read_limited(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let mut buffer = Vec::new();
    file.take(limit + 1).read_to_end(&mut buffer)?;
    if buffer.len() as u64 > limit {
        return Err(io::Error::other("Cookie jar exceeds its size limit"));
    }
    Ok(Some(buffer))
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_the_servo_json_file_and_reuses_the_encrypted_jar() -> io::Result<()> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("route-cookie-{}-{stamp}", std::process::id()));
        fs::create_dir(&directory)?;
        let result = (|| {
            let legacy = directory.join(LEGACY);
            fs::write(&legacy, b"[1,2,3]")?;
            install()?;
            let mut decoded = Vec::<u32>::new();
            servo_base::read_json_from_file(&mut decoded, &directory, LEGACY);
            assert_eq!(decoded, vec![1, 2, 3]);
            assert!(!legacy.exists());
            let encrypted = fs::read(directory.join(ENCRYPTED))?;
            assert!(!encrypted.windows(7).any(|window| window == b"[1,2,3]"));
            servo_base::write_json_to_file(&vec![4, 5], &directory, LEGACY);
            assert!(!legacy.exists());
            servo_base::read_json_from_file(&mut decoded, &directory, LEGACY);
            assert_eq!(decoded, vec![4, 5]);
            let location = directory.join(ENCRYPTED);
            let mut corrupted = fs::read(&location)?;
            *corrupted.last_mut().unwrap() ^= 1;
            fs::write(&location, &corrupted)?;
            decoded.clear();
            servo_base::read_json_from_file(&mut decoded, &directory, LEGACY);
            assert!(decoded.is_empty());
            servo_base::write_json_to_file(&vec![7], &directory, LEGACY);
            assert_eq!(fs::read(&location)?, corrupted);
            Ok(())
        })();
        let cleanup = fs::remove_dir_all(&directory);
        result.and(cleanup)
    }
}
