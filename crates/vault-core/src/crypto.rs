//! Primitives : Argon2id pour dériver la clé, XChaCha20-Poly1305 pour chiffrer.

use crate::error::{Error, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const KEY_LEN: usize = 32;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;

/// Clé symétrique effacée de la mémoire à la destruction.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Key(pub(crate) [u8; KEY_LEN]);

impl Key {
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Reconstruit une clé (déverrouillage rapide protégé par le système).
    pub fn from_slice(b: &[u8]) -> Option<Key> {
        <[u8; KEY_LEN]>::try_from(b).ok().map(Key)
    }
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).expect("générateur aléatoire du système indisponible");
    b
}

/// Entier aléatoire uniforme dans [0, n) sans biais modulo.
pub fn random_below(n: u32) -> u32 {
    assert!(n > 0);
    let zone = u32::MAX - (u32::MAX % n);
    loop {
        let v = u32::from_le_bytes(random_bytes::<4>());
        if v < zone {
            return v % n;
        }
    }
}

pub fn derive_key(password: &[u8], salt: &[u8], m_kib: u32, t: u32, p: u32) -> Result<Key> {
    let params = Params::new(m_kib, t, p, Some(KEY_LEN))
        .map_err(|e| Error::Format(format!("paramètres Argon2 : {e}")))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    argon
        .hash_password_into(password, salt, &mut out)
        .map_err(|_| Error::Crypto)?;
    Ok(Key(out))
}

pub fn encrypt(key: &Key, plaintext: &[u8], aad: &[u8]) -> Result<([u8; NONCE_LEN], Vec<u8>)> {
    let cipher = XChaCha20Poly1305::new(key.as_bytes().into());
    let nonce = random_bytes::<NONCE_LEN>();
    let ct = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plaintext, aad })
        .map_err(|_| Error::Crypto)?;
    Ok((nonce, ct))
}

pub fn decrypt(key: &Key, nonce: &[u8], ciphertext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    if nonce.len() != NONCE_LEN {
        return Err(Error::Format("nonce".into()));
    }
    let cipher = XChaCha20Poly1305::new(key.as_bytes().into());
    cipher
        .decrypt(XNonce::from_slice(nonce), Payload { msg: ciphertext, aad })
        .map_err(|_| Error::BadPassword)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper() {
        let k = derive_key(b"secret", &[7u8; SALT_LEN], 1024, 1, 1).unwrap();
        let (n, ct) = encrypt(&k, b"bonjour", b"hdr").unwrap();
        assert_eq!(decrypt(&k, &n, &ct, b"hdr").unwrap(), b"bonjour");
        assert!(decrypt(&k, &n, &ct, b"autre").is_err());
        let k2 = derive_key(b"Secret", &[7u8; SALT_LEN], 1024, 1, 1).unwrap();
        assert!(decrypt(&k2, &n, &ct, b"hdr").is_err());
    }

    #[test]
    fn random_below_in_range() {
        for _ in 0..1000 {
            assert!(random_below(7) < 7);
        }
    }
}
