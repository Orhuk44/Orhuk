//! Clés publiques personnelles, pour les coffres partagés et l'accès d'urgence
//! avec délai.
//!
//! Chaque personne a une **identité** : une paire X25519 (classique) et une
//! paire ML-KEM-768 (résistante aux ordinateurs quantiques, FIPS 203). Sa partie
//! publique s'échange sous forme d'un « code de partage » texte. Chiffrer pour
//! quelqu'un combine les deux (hybride) : il faudrait casser X25519 ET ML-KEM.
//!
//! Secret commun = SHA-256(étiquette ‖ secret X25519 ‖ secret ML-KEM ‖
//! clé éphémère ‖ clé X25519 du destinataire ‖ chiffré ML-KEM).

use crate::crypto::{self, Key};
use crate::error::{Error, Result};
use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64U};
use base64::Engine;
use ml_kem::kem::{Decapsulate, Encapsulate};
use ml_kem::{EncodedSizeUser, KemCore, MlKem768};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

const CODE_PREFIX: &str = "CF1-";
const X_LEN: usize = 32;
const KEM_PUB_LEN: usize = 1184;

type Ek = <MlKem768 as KemCore>::EncapsulationKey;
type Dk = <MlKem768 as KemCore>::DecapsulationKey;

/// Identité privée (rangée dans le coffre personnel, donc chiffrée).
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Identity {
    pub x25519: String,
    pub mlkem: String,
    pub created: i64,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity({})", self.public().map(|p| p.fingerprint()).unwrap_or_default())
    }
}

/// Partie publique : ce qu'on donne aux autres.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicIdentity {
    pub x25519: [u8; X_LEN],
    pub mlkem: Vec<u8>,
}

/// Petit secret chiffré pour une identité.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Sealed {
    pub eph: String,
    pub kem: String,
    pub nonce: String,
    pub ct: String,
}

impl Identity {
    pub fn generate() -> Self {
        let mut rng = rand_core::OsRng;
        let x = x25519_dalek::StaticSecret::random_from_rng(&mut rng);
        let (dk, _ek) = MlKem768::generate(&mut rng);
        Identity { x25519: B64.encode(x.to_bytes()), mlkem: B64.encode(dk.as_bytes()), created: crate::now_ms() }
    }

    fn x_secret(&self) -> Result<x25519_dalek::StaticSecret> {
        let mut raw = B64.decode(&self.x25519).map_err(|_| Error::Format("identité".into()))?;
        let arr: [u8; X_LEN] = raw.as_slice().try_into().map_err(|_| Error::Format("identité".into()))?;
        raw.zeroize();
        Ok(x25519_dalek::StaticSecret::from(arr))
    }

    fn dk(&self) -> Result<Dk> {
        let mut raw = B64.decode(&self.mlkem).map_err(|_| Error::Format("identité".into()))?;
        let enc = ml_kem::Encoded::<Dk>::try_from(raw.as_slice()).map_err(|_| Error::Format("identité".into()))?;
        raw.zeroize();
        Ok(Dk::from_bytes(&enc))
    }

    pub fn public(&self) -> Result<PublicIdentity> {
        let x = x25519_dalek::PublicKey::from(&self.x_secret()?);
        let ek = self.dk()?.encapsulation_key().clone();
        Ok(PublicIdentity { x25519: *x.as_bytes(), mlkem: ek.as_bytes().to_vec() })
    }

    /// Ouvre un secret chiffré pour cette identité.
    pub fn open(&self, s: &Sealed, aad: &[u8]) -> Result<Vec<u8>> {
        let bad = || Error::Invalid("ce secret n'est pas destiné à cette identité".into());
        let eph: [u8; X_LEN] = B64.decode(&s.eph).ok().and_then(|e| e.try_into().ok()).ok_or_else(bad)?;
        let kem_ct = B64.decode(&s.kem).map_err(|_| bad())?;
        let ct_arr = ml_kem::Ciphertext::<MlKem768>::try_from(kem_ct.as_slice()).map_err(|_| bad())?;
        let ss_k = self.dk()?.decapsulate(&ct_arr).map_err(|_| bad())?;
        let x = self.x_secret()?;
        let ss_x = x.diffie_hellman(&x25519_dalek::PublicKey::from(eph));
        let me = x25519_dalek::PublicKey::from(&x);
        let key = kek(ss_x.as_bytes(), ss_k.as_slice(), &eph, me.as_bytes(), &kem_ct);
        let nonce = B64.decode(&s.nonce).map_err(|_| bad())?;
        let ct = B64.decode(&s.ct).map_err(|_| bad())?;
        crypto::decrypt(&key, &nonce, &ct, aad).map_err(|_| bad())
    }
}

fn kek(ss_x: &[u8], ss_k: &[u8], eph: &[u8], recipient_x: &[u8], kem_ct: &[u8]) -> Key {
    let mut h = Sha256::new();
    h.update(b"coffre-fort/hybrid-x25519-mlkem768/v1");
    h.update(ss_x);
    h.update(ss_k);
    h.update(eph);
    h.update(recipient_x);
    h.update(kem_ct);
    Key::from_slice(&h.finalize()).expect("32 octets")
}

impl PublicIdentity {
    /// Code de partage à donner (texte, ~1,6 Ko).
    pub fn code(&self) -> String {
        let mut b = self.x25519.to_vec();
        b.extend_from_slice(&self.mlkem);
        format!("{CODE_PREFIX}{}", B64U.encode(b))
    }

    pub fn from_code(code: &str) -> Result<Self> {
        let bad = || Error::Invalid("code de partage invalide (copie-le en entier)".into());
        let t: String = code.trim().chars().filter(|c| !c.is_whitespace()).collect();
        let body = t.strip_prefix(CODE_PREFIX).ok_or_else(bad)?;
        let b = B64U.decode(body).map_err(|_| bad())?;
        if b.len() != X_LEN + KEM_PUB_LEN {
            return Err(bad());
        }
        let mut x = [0u8; X_LEN];
        x.copy_from_slice(&b[..X_LEN]);
        Ok(PublicIdentity { x25519: x, mlkem: b[X_LEN..].to_vec() })
    }

    /// Empreinte courte à comparer de vive voix (ex. « 3F2A-91C0-7B4D-E812 »).
    pub fn fingerprint(&self) -> String {
        let mut h = Sha256::new();
        h.update(self.x25519);
        h.update(&self.mlkem);
        let d = h.finalize();
        d[..8].chunks(2).map(|c| format!("{:02X}{:02X}", c[0], c[1])).collect::<Vec<_>>().join("-")
    }

    /// Chiffre un petit secret pour cette identité.
    pub fn seal(&self, plain: &[u8], aad: &[u8]) -> Result<Sealed> {
        let mut rng = rand_core::OsRng;
        let enc = ml_kem::Encoded::<Ek>::try_from(self.mlkem.as_slice()).map_err(|_| Error::Invalid("code de partage invalide".into()))?;
        let ek = Ek::from_bytes(&enc);
        let (kem_ct, ss_k) = ek.encapsulate(&mut rng).map_err(|_| Error::Invalid("ML-KEM".into()))?;
        let eph = x25519_dalek::EphemeralSecret::random_from_rng(&mut rng);
        let eph_pub = x25519_dalek::PublicKey::from(&eph);
        let ss_x = eph.diffie_hellman(&x25519_dalek::PublicKey::from(self.x25519));
        let key = kek(ss_x.as_bytes(), ss_k.as_slice(), eph_pub.as_bytes(), &self.x25519, kem_ct.as_slice());
        let (nonce, ct) = crypto::encrypt(&key, plain, aad)?;
        Ok(Sealed { eph: B64.encode(eph_pub.as_bytes()), kem: B64.encode(kem_ct.as_slice()), nonce: B64.encode(nonce), ct: B64.encode(ct) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_roundtrip() {
        let alice = Identity::generate();
        let bob = Identity::generate();
        let code = bob.public().unwrap().code();
        let pb = PublicIdentity::from_code(&code).unwrap();
        assert_eq!(pb, bob.public().unwrap());
        assert_eq!(pb.fingerprint().len(), 19);
        let s = pb.seal(b"cle-de-donnees", b"ctx").unwrap();
        assert_eq!(bob.open(&s, b"ctx").unwrap(), b"cle-de-donnees");
        assert!(bob.open(&s, b"autre").is_err(), "contexte différent");
        assert!(alice.open(&s, b"ctx").is_err(), "pas pour Alice");
        assert!(PublicIdentity::from_code("CF1-abc").is_err());
        // Sérialisation de l'identité (rangée dans le coffre).
        let j = serde_json::to_string(&bob).unwrap();
        let bob2: Identity = serde_json::from_str(&j).unwrap();
        assert_eq!(bob2.open(&s, b"ctx").unwrap(), b"cle-de-donnees");
    }
}
