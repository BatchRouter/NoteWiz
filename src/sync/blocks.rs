//! The small root document is the commit point. Every referenced part is immutable.
use super::{Remote, digest};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

const PART: usize = 512 * 1024;
const NONCE: usize = 24;

pub fn generate_key() -> String {
    let mut secret = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut *secret);
    STANDARD.encode(*secret)
}

pub(super) struct Cipher {
    vault: String,
    cipher: XChaCha20Poly1305,
}
impl Cipher {
    pub fn new(vault: &str, text: &str) -> Result<Self> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        ensure!(
            text.trim().len() == 44
                && STANDARD.decode_slice(text.trim(), &mut *bytes).ok() == Some(32),
            "Paste the complete recovery key for this vault."
        );
        Ok(Self {
            vault: vault.into(),
            cipher: XChaCha20Poly1305::new((&*bytes).into()),
        })
    }
    fn aad(&self, domain: &str) -> String {
        format!("NoteWiz/v2/{}/{domain}", self.vault)
    }
    pub fn seal(&self, domain: &str, data: &[u8]) -> Result<String> {
        let mut nonce = [0u8; NONCE];
        OsRng.fill_bytes(&mut nonce);
        let encrypted = self
            .cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: data,
                    aad: self.aad(domain).as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("Cannot encrypt vault data"))?;
        Ok(STANDARD.encode([nonce.as_slice(), &encrypted].concat()))
    }
    pub fn open(&self, domain: &str, text: &str) -> Result<Vec<u8>> {
        let bytes = STANDARD.decode(text).context("Damaged encrypted data")?;
        ensure!(bytes.len() >= NONCE + 16, "Incomplete encrypted data");
        let (nonce, encrypted) = bytes.split_at(NONCE);
        self.cipher
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: encrypted,
                    aad: self.aad(domain).as_bytes(),
                },
            )
            .map_err(|_| {
                anyhow::anyhow!(
                    "Check the recovery key. The encrypted vault could not be authenticated."
                )
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct File {
    pub hash: String,
    pub size: usize,
    parts: Vec<String>,
}

impl File {
    pub fn upload(remote: &impl Remote, cipher: &Cipher, data: &[u8]) -> Result<Self> {
        let mut parts = Vec::new();
        for part in data.chunks(PART) {
            let payload = cipher.seal("part", part)?;
            let id = digest(&payload);
            remote.put_object(&id, &payload)?;
            parts.push(id);
        }
        Ok(Self {
            hash: digest(data),
            size: data.len(),
            parts,
        })
    }

    pub fn download(&self, remote: &impl Remote, cipher: &Cipher) -> Result<Vec<u8>> {
        ensure!(
            self.size.div_ceil(PART) == self.parts.len(),
            "Damaged part list"
        );
        let mut data = Vec::new();
        for id in &self.parts {
            ensure!(
                id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid encrypted object name"
            );
            let payload = remote.get_object(id)?;
            ensure!(
                digest(&payload) == *id,
                "Cloud object changed during download"
            );
            let part = cipher.open("part", &payload)?;
            ensure!(
                part.len() == (self.size - data.len()).min(PART),
                "Incomplete encrypted object"
            );
            data.extend(part);
        }
        ensure!(
            data.len() == self.size && digest(&data) == self.hash,
            "Incomplete download"
        );
        Ok(data)
    }
}
