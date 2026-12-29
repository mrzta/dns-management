//! Encrypts what is stored on this PC with Windows Data Protection. Only the same Windows user can read
//! it, and anything that was altered is rejected.
use base64::{Engine, engine::general_purpose::STANDARD};

#[cfg(windows)]
mod system {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

    /// Ties the data to this app, so another app's protected data isn't accepted by mistake.
    const PURPOSE: &[u8] = b"OpsDesk NS local data v1";

    fn blob(bytes: &[u8]) -> Option<CRYPT_INTEGER_BLOB> {
        Some(CRYPT_INTEGER_BLOB { cbData: u32::try_from(bytes.len()).ok()?, pbData: bytes.as_ptr().cast_mut() })
    }

    pub fn run(bytes: &[u8], protect: bool) -> Option<Vec<u8>> {
        let (input, purpose) = (blob(bytes)?, blob(PURPOSE)?);
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: the inputs outlive the call and are only read. On success Windows allocates `output`,
        // which is copied and then released exactly once.
        unsafe {
            if protect {
                CryptProtectData(&input, None, Some(&purpose), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
            } else {
                CryptUnprotectData(&input, None, Some(&purpose), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).ok()?;
            }
            let copy = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(output.pbData.cast())));
            Some(copy)
        }
    }
}

#[cfg(not(windows))]
mod system {
    /// The app only runs on Windows. Elsewhere nothing is stored rather than storing it unprotected.
    pub fn run(_: &[u8], _: bool) -> Option<Vec<u8>> {
        None
    }
}

pub fn seal(bytes: &[u8]) -> Option<Vec<u8>> {
    system::run(bytes, true)
}

pub fn open(bytes: &[u8]) -> Option<Vec<u8>> {
    system::run(bytes, false)
}

/// The same as one line of text, for files that are added to line by line.
pub fn seal_line(text: &str) -> Option<String> {
    Some(STANDARD.encode(seal(text.as_bytes())?))
}

pub fn open_line(line: &str) -> Option<String> {
    String::from_utf8(open(&STANDARD.decode(line.trim()).ok()?)?).ok()
}
