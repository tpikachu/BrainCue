//! The OpenAI API key (PLAN §5 `secrets`), encrypted with Windows DPAPI.
//!
//! - **Scope: current user.** `CryptProtectData` ties the ciphertext to this
//!   Windows user account's master key, plus app-specific entropy, so another
//!   user on the same PC — or another app — cannot decrypt it by calling DPAPI.
//! - **The ciphertext lives in the app's SQLite DB** (`secrets` table). Copying
//!   the DB to another machine or another Windows profile gives ciphertext
//!   that does not decrypt there: [`api_key`] reports [`KeyState::Unreadable`]
//!   and the user re-enters the key. A Windows password reset done by an admin
//!   (not a normal password change) can have the same effect.
//! - The key never leaves the Rust core: commands return [`KeyState`], never
//!   the key. It is never logged.

use crate::store::Store;
use crate::{CoreError, Result};
use serde::Serialize;
use ts_rs::TS;

const NAME: &str = "openai_api_key";
/// App-specific DPAPI entropy: another app calling DPAPI as the same user
/// still can't decrypt our blob without it.
const ENTROPY: &[u8] = b"BrainCue3/openai_api_key/v1";

/// What the UI may know about the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../ui/src/ipc/generated/")]
pub enum KeyState {
    /// No key stored.
    Missing,
    /// A key is stored and decrypts on this machine/profile.
    Stored,
    /// Ciphertext is present but doesn't decrypt here (DB copied, profile changed).
    Unreadable,
}

pub fn save_api_key(store: &Store, key: &str) -> Result<()> {
    let key = key.trim();
    if key.is_empty() {
        return Err(CoreError::Secret("empty key".into()));
    }
    let blob = dpapi::protect(key.as_bytes())?;
    store.put_secret(NAME, &blob)
}

pub fn clear_api_key(store: &Store) -> Result<()> {
    store.delete_secret(NAME)
}

pub fn key_state(store: &Store) -> Result<KeyState> {
    Ok(match store.get_secret(NAME)? {
        None => KeyState::Missing,
        Some(blob) => match dpapi::unprotect(&blob) {
            Ok(_) => KeyState::Stored,
            Err(_) => KeyState::Unreadable,
        },
    })
}

/// The key itself — for the provider only, inside the core.
pub fn api_key(store: &Store) -> Result<Option<String>> {
    match store.get_secret(NAME)? {
        None => Ok(None),
        Some(blob) => {
            let plain = dpapi::unprotect(&blob)?;
            String::from_utf8(plain)
                .map(Some)
                .map_err(|_| CoreError::Secret("stored key is not text".into()))
        }
    }
}

#[cfg(windows)]
pub mod dpapi {
    use super::ENTROPY;
    use crate::{CoreError, Result};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        }
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe {
            let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        }
        v
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let input = blob(plain);
        let entropy = blob(ENTROPY);
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .map_err(|e| CoreError::Secret(format!("DPAPI protect failed: {e}")))?;
        Ok(take(out))
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
        let input = blob(cipher);
        let entropy = blob(ENTROPY);
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &input,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .map_err(|e| CoreError::Secret(format!("DPAPI unprotect failed: {e}")))?;
        Ok(take(out))
    }
}

#[cfg(not(windows))]
pub mod dpapi {
    use crate::{CoreError, Result};
    pub fn protect(_: &[u8]) -> Result<Vec<u8>> {
        Err(CoreError::Secret(
            "DPAPI is Windows-only (v3.0 is Windows first)".into(),
        ))
    }
    pub fn unprotect(_: &[u8]) -> Result<Vec<u8>> {
        Err(CoreError::Secret("DPAPI is Windows-only".into()))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    const FAKE: &str = "sk-test-not-a-real-key-0123456789";

    #[test]
    fn round_trip_and_the_db_never_holds_the_plaintext() {
        let s = Store::memory().unwrap();
        assert_eq!(key_state(&s).unwrap(), KeyState::Missing);
        save_api_key(&s, &format!("  {FAKE}\n")).unwrap();
        assert_eq!(key_state(&s).unwrap(), KeyState::Stored);
        assert_eq!(api_key(&s).unwrap().as_deref(), Some(FAKE));
        let blob = s.get_secret("openai_api_key").unwrap().unwrap();
        assert!(
            !blob.windows(FAKE.len()).any(|w| w == FAKE.as_bytes()),
            "plaintext found in the stored blob"
        );
        clear_api_key(&s).unwrap();
        assert_eq!(key_state(&s).unwrap(), KeyState::Missing);
    }

    #[test]
    fn a_blob_that_does_not_decrypt_here_reads_as_unreadable() {
        // Stands in for a DB copied from another machine / Windows profile.
        let s = Store::memory().unwrap();
        s.put_secret("openai_api_key", b"\x01\x00\x00\x00garbage-from-elsewhere")
            .unwrap();
        assert_eq!(key_state(&s).unwrap(), KeyState::Unreadable);
        assert!(api_key(&s).is_err());
    }

    #[test]
    fn a_tampered_blob_cannot_decrypt() {
        let blob = dpapi::protect(FAKE.as_bytes()).unwrap();
        assert_eq!(dpapi::unprotect(&blob).unwrap(), FAKE.as_bytes());
        let mut tampered = blob.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert!(dpapi::unprotect(&tampered).is_err());
    }

    #[test]
    fn empty_key_is_refused() {
        let s = Store::memory().unwrap();
        assert!(save_api_key(&s, "   ").is_err());
    }
}
