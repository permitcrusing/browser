use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Publish a prepared record after all bytes have been written.
pub fn replace_record(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = path.with_extension(format!("{}-{unique}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[cfg(windows)]
const HEADER: &[u8] = b"ROUTE-DPAPI-AEAD-1\0";
#[cfg(windows)]
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};

pub fn seal_session(data: &[u8], profile: &Path) -> io::Result<Vec<u8>> {
    #[cfg(windows)]
    return seal(data, &session_scope(profile)?);
    #[cfg(not(windows))]
    {
        let _ = profile;
        Ok(data.to_vec())
    }
}

pub fn open_session(data: &[u8], profile: &Path) -> io::Result<Vec<u8>> {
    #[cfg(windows)]
    return open(data, &session_scope(profile)?);
    #[cfg(not(windows))]
    {
        let _ = profile;
        Ok(data.to_vec())
    }
}

pub fn seal_contact(data: &[u8], profile: &Path) -> io::Result<Vec<u8>> {
    #[cfg(windows)]
    return seal(data, &contact_scope(profile)?);
    #[cfg(not(windows))]
    {
        let _ = (data, profile);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Encrypted autofill is available on Windows",
        ))
    }
}

pub fn open_contact(data: &[u8], profile: &Path) -> io::Result<Vec<u8>> {
    #[cfg(windows)]
    return open(data, &contact_scope(profile)?);
    #[cfg(not(windows))]
    {
        let _ = (data, profile);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Encrypted autofill is available on Windows",
        ))
    }
}

#[cfg(windows)]
fn contact_scope(profile: &Path) -> io::Result<Vec<u8>> {
    let name = profile
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("Invalid Route Vault profile scope"))?;
    Ok(format!("ROUTE Browser Contact v1:{name}").into_bytes())
}

#[cfg(windows)]
fn cookie_scope(profile: &Path) -> io::Result<Vec<u8>> {
    let name = profile
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("Invalid Route Vault profile scope"))?;
    Ok(format!("ROUTE Browser Cookies v1:{name}").into_bytes())
}

#[cfg(windows)]
pub fn seal_cookies(data: &[u8], profile: &Path) -> io::Result<Vec<u8>> {
    seal(data, &cookie_scope(profile)?)
}

#[cfg(windows)]
pub fn open_cookies(data: &[u8], profile: &Path) -> io::Result<Vec<u8>> {
    open(data, &cookie_scope(profile)?)
}

#[cfg(windows)]
fn login_scope(profile: &Path, origin: &str) -> io::Result<Vec<u8>> {
    let name = profile
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("Invalid Route Vault profile scope"))?;
    Ok(format!("ROUTE Browser Login v1:{name}:{origin}").into_bytes())
}

#[cfg(windows)]
pub fn seal_login(data: &[u8], profile: &Path, origin: &str) -> io::Result<Vec<u8>> {
    seal(data, &login_scope(profile, origin)?)
}

#[cfg(windows)]
pub fn open_login(data: &[u8], profile: &Path, origin: &str) -> io::Result<Vec<u8>> {
    open(data, &login_scope(profile, origin)?)
}

#[cfg(windows)]
fn seal(data: &[u8], scope: &[u8]) -> io::Result<Vec<u8>> {
    {
        let random = SystemRandom::new();
        let mut secret = [0; 32];
        let mut nonce = [0; 12];
        random.fill(&mut secret).map_err(|_| vault_error())?;
        random.fill(&mut nonce).map_err(|_| vault_error())?;
        let wrapped = dpapi::transform(&secret, scope, true)?;
        let key =
            LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &secret).map_err(|_| vault_error())?);
        let wrapped_length = u16::try_from(wrapped.len()).map_err(|_| vault_error())?;
        let mut envelope = HEADER.to_vec();
        envelope.extend(wrapped_length.to_le_bytes());
        envelope.extend(wrapped);
        envelope.extend(nonce);
        let mut ciphertext = data.to_vec();
        key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(&envelope),
            &mut ciphertext,
        )
        .map_err(|_| vault_error())?;
        envelope.extend(ciphertext);
        Ok(envelope)
    }
}

#[cfg(windows)]
fn open(data: &[u8], scope: &[u8]) -> io::Result<Vec<u8>> {
    {
        let rest = data.strip_prefix(HEADER).ok_or_else(vault_error)?;
        let length = rest.get(..2).ok_or_else(vault_error)?;
        let length = usize::from(u16::from_le_bytes([length[0], length[1]]));
        let wrapped_end = HEADER.len() + 2 + length;
        let aad_end = wrapped_end + 12;
        let aad = data.get(..aad_end).ok_or_else(vault_error)?;
        let wrapped = data
            .get(HEADER.len() + 2..wrapped_end)
            .ok_or_else(vault_error)?;
        let nonce: [u8; 12] = data
            .get(wrapped_end..aad_end)
            .ok_or_else(vault_error)?
            .try_into()
            .map_err(|_| vault_error())?;
        let secret = dpapi::transform(wrapped, scope, false)?;
        let key =
            LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &secret).map_err(|_| vault_error())?);
        let mut ciphertext = data.get(aad_end..).ok_or_else(vault_error)?.to_vec();
        let clear = key
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(aad),
                &mut ciphertext,
            )
            .map_err(|_| vault_error())?;
        Ok(clear.to_vec())
    }
}

#[cfg(windows)]
fn vault_error() -> io::Error {
    io::Error::other("Route Vault authentication or encryption failed")
}

#[cfg(windows)]
fn session_scope(profile: &Path) -> io::Result<Vec<u8>> {
    let name = profile
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("Invalid Route Vault profile scope"))?;
    Ok(format!("ROUTE Browser Session v1:{name}").into_bytes())
}

#[cfg(windows)]
mod dpapi {
    use std::{io, ptr, slice};

    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };

    fn blob(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: bytes
                .len()
                .try_into()
                .map_err(|_| io::Error::other("Vault input is too large"))?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }

    pub fn transform(data: &[u8], scope: &[u8], seal: bool) -> io::Result<Vec<u8>> {
        let input = blob(data)?;
        let entropy = blob(scope)?;
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        // DPAPI reads the input blobs for the duration of this call. On success it owns
        // the allocation until the caller frees it with LocalFree.
        let success = unsafe {
            if seal {
                CryptProtectData(
                    &input,
                    ptr::null(),
                    &entropy,
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    ptr::null_mut(),
                    &entropy,
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            }
        };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        if output.pbData.is_null() {
            return Err(io::Error::other("DPAPI returned no vault data"));
        }
        // The successful call returned a readable allocation of cbData bytes. Copy
        // its contents before releasing it through the documented Win32 allocator.
        let bytes = unsafe {
            let bytes = slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            bytes
        };
        Ok(bytes)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn protects_session_data_and_rejects_modified_or_other_profile_ciphertext() {
        let profile = Path::new("profile-personal");
        let data = b"https://example.com/private";
        let mut encrypted = seal_session(data, profile).unwrap();
        assert!(!encrypted.windows(data.len()).any(|part| part == data));
        assert_eq!(open_session(&encrypted, profile).unwrap(), data);
        assert!(open_session(&encrypted, Path::new("profile-work")).is_err());
        assert!(open(&encrypted, b"ROUTE Browser Passwords v1:profile-personal").is_err());
        *encrypted.last_mut().unwrap() ^= 0x80;
        assert!(open_session(&encrypted, profile).is_err());
    }
}
