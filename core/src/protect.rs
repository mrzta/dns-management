//! Encrypts what is stored on this device, and rejects anything that was altered. On Windows that is Windows
//! Data Protection, which only the same Windows user can open. On Android and Ubuntu it is a key that only
//! this app gets, from the phone's keystore or the person's keyring.
use base64::{Engine, engine::general_purpose::STANDARD};

#[cfg(windows)]
pub const FAILED: &str = "Windows couldn't encrypt it.";
#[cfg(not(windows))]
pub const FAILED: &str = "This device couldn't encrypt it.";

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

#[cfg(any(target_os = "android", target_os = "linux"))]
mod system {
    pub use super::with_key::{run, unlock};
}

#[cfg(not(any(windows, target_os = "android", target_os = "linux")))]
mod system {
    /// The app doesn't run here. Nothing is stored rather than storing it unprotected.
    pub fn run(_: &[u8], _: bool) -> Option<Vec<u8>> {
        None
    }
}

/// AES-256-GCM with a key the app unlocks when it starts. Until then nothing can be stored or read.
#[cfg(any(target_os = "android", target_os = "linux"))]
mod with_key {
    use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
    use aws_lc_rs::rand::{SecureRandom, SystemRandom};
    use std::sync::RwLock;

    static KEY: RwLock<Option<LessSafeKey>> = RwLock::new(None);
    /// Ties the data to its purpose, and leaves room for another format later.
    const PURPOSE: &[u8] = b"OpsDesk NS local data v1";
    const VERSION: u8 = 1;

    pub fn unlock(key: &[u8]) -> bool {
        let Ok(key) = UnboundKey::new(&AES_256_GCM, key) else { return false };
        *KEY.write().unwrap_or_else(|e| e.into_inner()) = Some(LessSafeKey::new(key));
        true
    }

    pub fn run(bytes: &[u8], protect: bool) -> Option<Vec<u8>> {
        let key = KEY.read().unwrap_or_else(|e| e.into_inner());
        let key = key.as_ref()?;
        if protect {
            let mut nonce = [0; NONCE_LEN];
            SystemRandom::new().fill(&mut nonce).ok()?;
            let mut text = bytes.to_vec();
            key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(PURPOSE), &mut text).ok()?;
            return Some([&[VERSION], nonce.as_slice(), &text].concat());
        }
        let (nonce, text) = bytes.strip_prefix(&[VERSION])?.split_at_checked(NONCE_LEN)?;
        let mut text = text.to_vec();
        let length = key.open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, Aad::from(PURPOSE), &mut text).ok()?.len();
        text.truncate(length);
        Some(text)
    }

    #[cfg(test)]
    #[test]
    fn only_the_same_key_opens_unaltered_data() {
        assert!(run(b"record", true).is_none(), "nothing is stored before the key is there");
        assert!(!unlock(b"too short"));
        assert!(unlock(&[7; 32]));
        let sealed = run(b"record", true).unwrap();
        assert!(!sealed.windows(6).any(|w| w == b"record"));
        assert_ne!(sealed, run(b"record", true).unwrap(), "the same text never looks the same twice");
        assert_eq!(run(&sealed, false).unwrap(), b"record");
        for at in 0..sealed.len() {
            let mut altered = sealed.clone();
            altered[at] ^= 1;
            assert!(run(&altered, false).is_none(), "byte {at} was altered");
        }
        assert!(run(&sealed[..5], false).is_none());
        assert!(unlock(&[8; 32]));
        assert!(run(&sealed, false).is_none(), "another key");
    }
}

/// Gives this app's own key for local data, which Android keeps for it.
#[cfg(target_os = "android")]
pub fn unlock(key: &str) -> bool {
    STANDARD.decode(key).is_ok_and(|key| system::unlock(&key))
}

/// Makes the key for local data from the secret that the person's keyring keeps for this app.
#[cfg(target_os = "linux")]
pub fn unlock(secret: &[u8]) -> bool {
    use aws_lc_rs::hkdf::{HKDF_SHA256, Salt};
    let mut key = [0; 32];
    let made = Salt::new(HKDF_SHA256, b"OpsDesk NS").extract(secret).expand(&[b"local data v1"], &aws_lc_rs::aead::AES_256_GCM).and_then(|k| k.fill(&mut key));
    secret.len() >= 32 && made.is_ok() && system::unlock(&key)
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
