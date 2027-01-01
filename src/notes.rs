//! Notes. Without a passphrase they live in memory and vanish on quit.
//! With one, they are saved in a single file encrypted with XChaCha20-Poly1305,
//! using a key made from the passphrase by Argon2id. There is no way to recover
//! a forgotten passphrase.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce, aead::{Aead, Payload}};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

const MAGIC: &[u8] = b"NILKU-NOTES-1\n";
const SALT: usize = 16;
const NONCE: usize = 24;

#[derive(Serialize, Deserialize, Clone)]
pub struct Note {
    pub id: u32,
    /// Key of the space it belongs to.
    pub space: String,
    pub text: String,
}

pub struct Notes {
    file: Option<PathBuf>,
    key: Option<([u8; 32], [u8; SALT])>,
    pub list: Vec<Note>,
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b)
}

fn derive(passphrase: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| e.to_string())?;
    let mut key = [0; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

impl Notes {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self { file, key: None, list: vec![] }
    }

    /// "locked", "saved" (unlocked and encrypted on disk) or "temporary".
    pub fn state(&self) -> &'static str {
        match (&self.key, &self.file) {
            (Some(_), _) => "saved",
            (None, Some(f)) if f.exists() => "locked",
            _ => "temporary",
        }
    }

    /// Unlocks saved notes, or protects the current ones with a new passphrase.
    pub fn unlock(&mut self, passphrase: &str) -> Result<(), String> {
        if self.state() == "locked" {
            let data = fs::read(self.file.as_ref().ok_or("No place to save notes")?).map_err(|e| e.to_string())?;
            let head = MAGIC.len() + SALT + NONCE;
            if data.len() < head || !data.starts_with(MAGIC) {
                return Err("The notes file is damaged".into());
            }
            let salt: [u8; SALT] = data[MAGIC.len()..MAGIC.len() + SALT].try_into().map_err(|_| "damaged")?;
            let nonce: [u8; NONCE] = data[MAGIC.len() + SALT..head].try_into().map_err(|_| "damaged")?;
            let key = derive(passphrase, &salt)?;
            let plain = XChaCha20Poly1305::new(&key.into())
                .decrypt(&XNonce::from(nonce), Payload { msg: &data[head..], aad: MAGIC })
                .map_err(|_| "That passphrase does not open these notes")?;
            self.list = serde_json::from_slice(&plain).map_err(|e| e.to_string())?;
            self.key = Some((key, salt));
            return Ok(());
        }
        if passphrase.chars().count() < 10 {
            return Err("Use at least 10 characters".into());
        }
        let salt = random()?;
        self.key = Some((derive(passphrase, &salt)?, salt));
        self.save()
    }

    pub fn lock(&mut self) {
        if self.key.take().is_some() {
            self.list.clear();
        }
    }

    /// Deletes every note, and the file.
    pub fn erase(&mut self) {
        self.key = None;
        self.list.clear();
        if let Some(f) = &self.file {
            let _ = fs::remove_file(f);
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let (Some((key, salt)), Some(file)) = (&self.key, &self.file) else { return Ok(()) };
        let plain = serde_json::to_vec(&self.list).map_err(|e| e.to_string())?;
        let nonce: [u8; NONCE] = random()?;
        let sealed = XChaCha20Poly1305::new(key.into())
            .encrypt(&XNonce::from(nonce), Payload { msg: &plain, aad: MAGIC })
            .map_err(|e| e.to_string())?;
        crate::store::write(file, &[MAGIC, salt, &nonce, &sealed].concat()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let file = std::env::temp_dir().join(format!("nilku-notes-test-{}", std::process::id()));
        let mut n = Notes::new(Some(file.clone()));
        n.list.push(Note { id: 1, space: "a".into(), text: "buy green paint".into() });
        assert!(n.unlock("short").is_err());
        n.unlock("correct horse battery").unwrap();
        let raw = fs::read(&file).unwrap();
        assert!(!raw.windows(5).any(|w| w == b"green"), "must not be readable on disk");

        let mut m = Notes::new(Some(file.clone()));
        assert_eq!(m.state(), "locked");
        assert!(m.unlock("wrong horse battery").is_err());
        assert!(m.list.is_empty());
        m.unlock("correct horse battery").unwrap();
        assert_eq!(m.list[0].text, "buy green paint");
        m.lock();
        assert!(m.list.is_empty());

        let mut bad = raw.clone();
        *bad.last_mut().unwrap() ^= 1;
        fs::write(&file, bad).unwrap();
        assert!(m.unlock("correct horse battery").is_err(), "tampering must be noticed");
        m.erase();
        assert!(!file.exists());
    }
}
