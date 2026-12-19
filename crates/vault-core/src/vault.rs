//! Format de fichier chiffré et coffre déverrouillé.
//!
//! Le fichier est un JSON : l'en-tête (format, version, paramètres KDF, sel,
//! indicateur 2FA) est en clair mais authentifié (AAD), le reste est chiffré
//! par XChaCha20-Poly1305 avec une clé dérivée du mot de passe maître (Argon2id).

use crate::crypto::{self, Key, SALT_LEN};
use crate::error::{Error, Result};
use crate::model::VaultData;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

pub const FORMAT: &str = "coffre-fort";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KdfParams {
    pub alg: String,
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
    pub salt: String,
}

impl KdfParams {
    /// Paramètres par défaut : 64 Mio, 3 passes (recommandation OWASP renforcée).
    pub fn new_default() -> Self {
        Self::with_cost(64 * 1024, 3, 1)
    }

    pub fn with_cost(m_kib: u32, t: u32, p: u32) -> Self {
        KdfParams {
            alg: "argon2id".into(),
            m_kib,
            t,
            p,
            salt: B64.encode(crypto::random_bytes::<SALT_LEN>()),
        }
    }

    fn derive(&self, password: &str) -> Result<Key> {
        if self.alg != "argon2id" {
            return Err(Error::Format(format!("KDF inconnue {}", self.alg)));
        }
        if self.m_kib < 8 * 1024 && !cfg!(test) {
            return Err(Error::Format("paramètres KDF trop faibles".into()));
        }
        let salt = B64.decode(&self.salt).map_err(|_| Error::Format("sel".into()))?;
        crypto::derive_key(password.as_bytes(), &salt, self.m_kib, self.t, self.p)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Header {
    pub format: String,
    pub version: u32,
    pub kdf: KdfParams,
    /// Vrai si un code TOTP est exigé au déverrouillage (affichage du champ).
    #[serde(default)]
    pub totp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EncryptedVault {
    pub header: Header,
    pub nonce: String,
    pub ciphertext: String,
    /// Horodatage de l'enregistrement (en clair, sert à la synchro).
    #[serde(default)]
    pub saved: i64,
}

impl EncryptedVault {
    pub fn from_json(s: &str) -> Result<Self> {
        let v: EncryptedVault = serde_json::from_str(s)?;
        if v.header.format != FORMAT {
            return Err(Error::Format("ce fichier n'est pas un coffre-fort".into()));
        }
        if v.header.version > VERSION {
            return Err(Error::Format("version de coffre trop récente".into()));
        }
        Ok(v)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    fn aad(header: &Header) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(header)?)
    }

    /// Déchiffre avec le mot de passe maître.
    pub fn unlock(&self, password: &str) -> Result<UnlockedVault> {
        let key = self.header.kdf.derive(password)?;
        let nonce = B64.decode(&self.nonce).map_err(|_| Error::Format("nonce".into()))?;
        let ct = B64.decode(&self.ciphertext).map_err(|_| Error::Format("contenu".into()))?;
        let mut plain = crypto::decrypt(&key, &nonce, &ct, &Self::aad(&self.header)?)?;
        let data: std::result::Result<VaultData, _> = serde_json::from_slice(&plain);
        plain.zeroize();
        Ok(UnlockedVault { header: self.header.clone(), key, data: data? })
    }
}

/// Coffre en mémoire, avec la clé dérivée pour pouvoir réenregistrer.
pub struct UnlockedVault {
    header: Header,
    key: Key,
    pub data: VaultData,
}

impl UnlockedVault {
    pub fn create(password: &str) -> Result<Self> {
        Self::create_with(password, KdfParams::new_default())
    }

    pub fn create_with(password: &str, kdf: KdfParams) -> Result<Self> {
        check_master_password(password)?;
        let key = kdf.derive(password)?;
        Ok(UnlockedVault {
            header: Header { format: FORMAT.into(), version: VERSION, kdf, totp: false },
            key,
            data: VaultData::default(),
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn seal(&mut self) -> Result<EncryptedVault> {
        self.header.totp = self.data.settings.unlock_totp_secret.is_some();
        let mut plain = serde_json::to_vec(&self.data)?;
        let res = crypto::encrypt(&self.key, &plain, &EncryptedVault::aad(&self.header)?);
        plain.zeroize();
        let (nonce, ct) = res?;
        Ok(EncryptedVault {
            header: self.header.clone(),
            nonce: B64.encode(nonce),
            ciphertext: B64.encode(ct),
            saved: crate::now_ms(),
        })
    }

    /// Vérifie le second facteur si la 2FA est activée.
    pub fn verify_totp(&self, code: Option<&str>) -> Result<()> {
        match &self.data.settings.unlock_totp_secret {
            None => Ok(()),
            Some(secret) => match code {
                Some(c) if crate::totp::verify(secret, c, crate::now_ms() / 1000)? => Ok(()),
                _ => Err(Error::BadTotp),
            },
        }
    }

    pub fn change_password(&mut self, new_password: &str) -> Result<()> {
        check_master_password(new_password)?;
        let kdf = KdfParams::with_cost(self.header.kdf.m_kib, self.header.kdf.t, self.header.kdf.p);
        self.key = kdf.derive(new_password)?;
        self.header.kdf = kdf;
        Ok(())
    }

    /// Clé courante (pour déchiffrer une copie distante partageant le même mot de passe).
    pub fn try_unlock_other(&self, other: &EncryptedVault, password_hint: Option<&str>) -> Result<VaultData> {
        if other.header.kdf == self.header.kdf {
            let nonce = B64.decode(&other.nonce).map_err(|_| Error::Format("nonce".into()))?;
            let ct = B64.decode(&other.ciphertext).map_err(|_| Error::Format("contenu".into()))?;
            let mut plain = crypto::decrypt(&self.key, &nonce, &ct, &EncryptedVault::aad(&other.header)?)?;
            let data = serde_json::from_slice(&plain);
            plain.zeroize();
            return Ok(data?);
        }
        match password_hint {
            Some(p) => Ok(other.unlock(p)?.data),
            None => Err(Error::BadPassword),
        }
    }
}

pub fn check_master_password(p: &str) -> Result<()> {
    if p.chars().count() < 10 {
        return Err(Error::Invalid("le mot de passe maître doit faire au moins 10 caractères".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EntryInput;

    fn fast() -> KdfParams {
        KdfParams::with_cost(1024, 1, 1)
    }

    #[test]
    fn create_seal_unlock() {
        let mut v = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        v.data.add(EntryInput { title: "Banque".into(), password: "p@ss".into(), ..Default::default() });
        let json = v.seal().unwrap().to_json().unwrap();
        assert!(!json.contains("Banque"));
        let enc = EncryptedVault::from_json(&json).unwrap();
        assert!(matches!(enc.unlock("mauvais mot de passe"), Err(Error::BadPassword)));
        let u = enc.unlock("correct horse battery").unwrap();
        assert_eq!(u.data.entries[0].title, "Banque");
    }

    #[test]
    fn header_is_authenticated() {
        let mut v = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        let mut enc = v.seal().unwrap();
        enc.header.totp = true;
        assert!(enc.unlock("correct horse battery").is_err());
    }

    #[test]
    fn change_password_works() {
        let mut v = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        v.change_password("nouveau mot de passe").unwrap();
        let enc = v.seal().unwrap();
        assert!(enc.unlock("correct horse battery").is_err());
        assert!(enc.unlock("nouveau mot de passe").is_ok());
    }

    #[test]
    fn short_master_refused() {
        assert!(UnlockedVault::create_with("court", fast()).is_err());
    }
}
