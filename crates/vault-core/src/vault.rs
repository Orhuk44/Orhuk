//! Format de fichier chiffré et coffre déverrouillé.
//!
//! Format v2 : le contenu est chiffré (XChaCha20-Poly1305) par une **clé de
//! données** aléatoire. Cette clé est elle-même chiffrée (« enveloppée ») :
//! - par une clé dérivée du mot de passe maître (Argon2id) ;
//! - et, si elle a été créée, par la **clé de récupération** (kit d'urgence).
//!
//! Changer de mot de passe ne fait donc que réenvelopper la clé de données, et
//! tous les appareils synchronisés partagent la même clé de données.
//! Le format v1 (clé dérivée directement du mot de passe) est lu puis converti.

use crate::crypto::{self, Key, KEY_LEN, SALT_LEN};
use crate::error::{Error, Result};
use crate::model::VaultData;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

pub const FORMAT: &str = "coffre-fort";
pub const VERSION: u32 = 2;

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

    fn fresh(&self) -> Self {
        Self::with_cost(self.m_kib, self.t, self.p)
    }

    pub fn derive(&self, secret: &str) -> Result<Key> {
        if self.alg != "argon2id" {
            return Err(Error::Format(format!("KDF inconnue {}", self.alg)));
        }
        if self.m_kib < 8 * 1024 && !cfg!(test) {
            return Err(Error::Format("paramètres KDF trop faibles".into()));
        }
        let salt = B64.decode(&self.salt).map_err(|_| Error::Format("sel".into()))?;
        crypto::derive_key(secret.as_bytes(), &salt, self.m_kib, self.t, self.p)
    }
}

/// Clé de données chiffrée par une autre clé.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WrappedKey {
    /// « password » ou « recovery ».
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kdf: Option<KdfParams>,
    pub nonce: String,
    pub ciphertext: String,
}

fn wrap(kek: &Key, data_key: &Key, kind: &str, kdf: Option<KdfParams>) -> Result<WrappedKey> {
    let (nonce, ct) = crypto::encrypt(kek, data_key.as_bytes(), kind.as_bytes())?;
    Ok(WrappedKey { kind: kind.into(), kdf, nonce: B64.encode(nonce), ciphertext: B64.encode(ct) })
}

fn unwrap(kek: &Key, w: &WrappedKey) -> Result<Key> {
    let nonce = B64.decode(&w.nonce).map_err(|_| Error::Format("nonce".into()))?;
    let ct = B64.decode(&w.ciphertext).map_err(|_| Error::Format("clé".into()))?;
    let mut raw = crypto::decrypt(kek, &nonce, &ct, w.kind.as_bytes())?;
    if raw.len() != KEY_LEN {
        raw.zeroize();
        return Err(Error::Format("clé de données".into()));
    }
    let mut k = [0u8; KEY_LEN];
    k.copy_from_slice(&raw);
    raw.zeroize();
    Ok(Key(k))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Header {
    pub format: String,
    pub version: u32,
    /// v1 seulement : paramètres de la clé dérivée du mot de passe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kdf: Option<KdfParams>,
    /// Vrai si un code TOTP est exigé au déverrouillage (affichage du champ).
    #[serde(default)]
    pub totp: bool,
    /// v2 : clé de données enveloppée par le mot de passe et la clé de récupération.
    #[serde(default)]
    pub keys: Vec<WrappedKey>,
    /// Date du dernier changement d'enveloppes (mot de passe, récupération).
    #[serde(default)]
    pub keys_changed: i64,
}

impl Header {
    /// Partie authentifiée de l'en-tête (les enveloppes changent sans toucher au contenu).
    fn aad(&self) -> Result<Vec<u8>> {
        if self.version == 1 {
            return Ok(serde_json::to_vec(self)?);
        }
        Ok(serde_json::to_vec(&(&self.format, self.version, self.totp))?)
    }

    pub fn has_recovery(&self) -> bool {
        self.keys.iter().any(|k| k.kind == "recovery")
    }

    pub fn has_emergency(&self) -> bool {
        self.keys.iter().any(|k| k.kind == "emergency")
    }

    /// Membres d'un coffre partagé (clé de données chiffrée pour leur identité).
    pub fn members(&self) -> Vec<Member> {
        self.keys
            .iter()
            .filter(|k| k.kind == "member")
            .filter_map(|k| B64.decode(&k.ciphertext).ok().and_then(|b| serde_json::from_slice(&b).ok()))
            .collect()
    }

    /// Accès d'urgence avec délai (un par proche).
    pub fn delayed(&self) -> Vec<Delayed> {
        self.keys
            .iter()
            .filter(|k| k.kind == "delayed")
            .filter_map(|k| B64.decode(&k.ciphertext).ok().and_then(|b| serde_json::from_slice(&b).ok()))
            .collect()
    }
}

/// Membre d'un coffre partagé. Rangé en JSON dans le champ `ciphertext` d'une
/// enveloppe « member », pour que les anciennes versions de l'app le conservent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub fingerprint: String,
    /// Code de partage du membre (pour lui rechiffrer la clé après un changement).
    pub public: String,
    pub sealed: crate::pki::Sealed,
    pub added: i64,
    /// HMAC par la clé de données : l'en-tête n'étant pas chiffré, il empêche
    /// quelqu'un qui peut écrire dans le dépôt (sans la clé) de remplacer le
    /// code d'un membre pour recevoir la prochaine clé.
    #[serde(default)]
    pub mac: String,
}

fn hmac(key: &Key, parts: &[&[u8]]) -> Vec<u8> {
    use hmac::Mac;
    let mut m = <hmac::Hmac<Sha256> as Mac>::new_from_slice(key.as_bytes()).expect("clé HMAC");
    for p in parts {
        m.update(&(p.len() as u64).to_be_bytes());
        m.update(p);
    }
    m.finalize().into_bytes().to_vec()
}

fn member_mac(key: &Key, m: &Member) -> String {
    B64.encode(hmac(key, &[b"coffre-fort/member-mac/v1", m.fingerprint.as_bytes(), m.public.as_bytes(), m.name.as_bytes()]))
}

/// Preuve qu'un changement de clé vient de quelqu'un qui connaissait l'ancienne.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Rotation {
    new_key: String,
    mac: String,
}

fn key_id(k: &Key) -> String {
    B64.encode(Sha256::digest([b"coffre-fort/key-id/v1:".as_slice(), k.as_bytes()].concat()))
}

/// Accès d'urgence avec délai pour un proche.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Delayed {
    pub name: String,
    /// Compte GitHub du proche (c'est lui qui ouvre la demande).
    pub login: String,
    pub fingerprint: String,
    pub days: u32,
    pub wrap: WrappedKey,
    pub added: i64,
}

fn member_aad(fp: &str) -> String {
    format!("coffre-fort/member/v1:{fp}")
}

fn delayed_aad(fp: &str) -> String {
    format!("coffre-fort/delayed/v1:{fp}")
}

fn delayed_kek(secret: &[u8]) -> Key {
    let mut h = Sha256::new();
    h.update(b"coffre-fort/delayed-kek/v1:");
    h.update(secret);
    Key(h.finalize().into())
}

fn json_wrap<T: Serialize>(kind: &str, v: &T) -> Result<WrappedKey> {
    Ok(WrappedKey { kind: kind.into(), kdf: None, nonce: String::new(), ciphertext: B64.encode(serde_json::to_vec(v)?) })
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
            return Err(Error::Format("version de coffre trop récente : mets l'application à jour".into()));
        }
        Ok(v)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    fn decrypt_payload(&self, data_key: &Key) -> Result<VaultData> {
        let nonce = B64.decode(&self.nonce).map_err(|_| Error::Format("nonce".into()))?;
        let ct = B64.decode(&self.ciphertext).map_err(|_| Error::Format("contenu".into()))?;
        let mut plain = crypto::decrypt(data_key, &nonce, &ct, &self.header.aad()?)?;
        let data: std::result::Result<VaultData, _> = serde_json::from_slice(&plain);
        plain.zeroize();
        Ok(data?)
    }

    /// Déchiffre avec le mot de passe maître.
    pub fn unlock(&self, password: &str) -> Result<UnlockedVault> {
        if self.header.version == 1 {
            let kdf = self.header.kdf.clone().ok_or_else(|| Error::Format("en-tête v1".into()))?;
            let key = kdf.derive(password)?;
            let data = self.decrypt_payload(&key)?;
            // Conversion en v2 : la clé dérivée devient la clé de données.
            let header = Header {
                format: FORMAT.into(),
                version: VERSION,
                kdf: None,
                totp: self.header.totp,
                keys: vec![],
                keys_changed: 0,
            };
            let mut v = UnlockedVault { header, data_key: key, data };
            v.set_password(password, kdf.fresh())?;
            return Ok(v);
        }
        let w = self.header.keys.iter().find(|k| k.kind == "password").ok_or_else(|| Error::Format("aucune clé".into()))?;
        let kdf = w.kdf.as_ref().ok_or_else(|| Error::Format("KDF".into()))?;
        let data_key = unwrap(&kdf.derive(password)?, w)?;
        let data = self.decrypt_payload(&data_key)?;
        Ok(UnlockedVault { header: self.header.clone(), data_key, data })
    }

    /// Déchiffre avec la clé de récupération du kit d'urgence.
    pub fn unlock_with_recovery(&self, code: &str) -> Result<UnlockedVault> {
        let w = self
            .header
            .keys
            .iter()
            .find(|k| k.kind == "recovery")
            .ok_or_else(|| Error::Invalid("ce coffre n'a pas de clé de récupération".into()))?;
        let data_key = unwrap(&recovery_kek(code), w).map_err(|_| Error::Invalid("clé de récupération incorrecte".into()))?;
        let data = self.decrypt_payload(&data_key)?;
        Ok(UnlockedVault { header: self.header.clone(), data_key, data })
    }

    /// Déchiffre avec les parts d'accès d'urgence remises aux proches.
    pub fn unlock_with_emergency(&self, shares: &[String]) -> Result<UnlockedVault> {
        let w = self
            .header
            .keys
            .iter()
            .find(|k| k.kind == "emergency")
            .ok_or_else(|| Error::Invalid("ce coffre n'a pas d'accès d'urgence".into()))?;
        let mut secret = crate::shamir::combine_text(shares)?;
        let kek = emergency_kek(&secret);
        secret.zeroize();
        let data_key = unwrap(&kek, w).map_err(|_| Error::Invalid("ces parts ne correspondent pas à ce coffre (ou ne sont pas assez nombreuses)".into()))?;
        let data = self.decrypt_payload(&data_key)?;
        Ok(UnlockedVault { header: self.header.clone(), data_key, data })
    }

    /// Déchiffre avec l'identité personnelle d'un membre (coffre partagé).
    pub fn unlock_with_identity(&self, id: &crate::pki::Identity) -> Result<UnlockedVault> {
        let me = id.public()?.fingerprint();
        let m = self
            .header
            .members()
            .into_iter()
            .find(|m| m.fingerprint == me)
            .ok_or_else(|| Error::Invalid("tu n'es pas membre de ce coffre partagé".into()))?;
        let mut raw = id.open(&m.sealed, member_aad(&m.fingerprint).as_bytes())?;
        let data_key = Key::from_slice(&raw).ok_or_else(|| Error::Format("clé de données".into()));
        raw.zeroize();
        let data_key = data_key?;
        let data = self.decrypt_payload(&data_key)?;
        Ok(UnlockedVault { header: self.header.clone(), data_key, data })
    }

    /// Accès d'urgence avec délai : `released` est le secret publié par GitHub
    /// Actions après le délai, chiffré pour l'identité du proche.
    pub fn unlock_with_delayed(&self, id: &crate::pki::Identity, released: &str) -> Result<UnlockedVault> {
        let sealed: crate::pki::Sealed = serde_json::from_slice(
            &B64.decode(released.trim()).map_err(|_| Error::Invalid("texte de déblocage invalide (copie-le en entier)".into()))?,
        )
        .map_err(|_| Error::Invalid("texte de déblocage invalide".into()))?;
        let me = id.public()?.fingerprint();
        let mut secret = id.open(&sealed, delayed_aad(&me).as_bytes())?;
        let kek = delayed_kek(&secret);
        secret.zeroize();
        let w = self
            .header
            .delayed()
            .into_iter()
            .find(|d| d.fingerprint == me)
            .ok_or_else(|| Error::Invalid("aucun accès d'urgence pour toi dans ce coffre (il a peut-être été retiré)".into()))?;
        let data_key = unwrap(&kek, &w.wrap).map_err(|_| Error::Invalid("ce texte ne correspond pas à ce coffre".into()))?;
        let data = self.decrypt_payload(&data_key)?;
        Ok(UnlockedVault { header: self.header.clone(), data_key, data })
    }

    /// Déchiffre avec une clé de données déjà connue (déverrouillage par PIN, synchro).
    pub fn unlock_with_data_key(&self, data_key: &Key) -> Result<UnlockedVault> {
        let data = self.decrypt_payload(data_key)?;
        Ok(UnlockedVault { header: self.header.clone(), data_key: data_key.clone(), data })
    }
}

/// La clé de récupération a 160 bits d'entropie : un simple hachage suffit.
fn recovery_kek(code: &str) -> Key {
    let norm: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
    let mut h = Sha256::new();
    h.update(b"coffre-fort/recovery/v1:");
    h.update(norm.as_bytes());
    Key(h.finalize().into())
}

fn emergency_kek(secret: &[u8]) -> Key {
    let mut h = Sha256::new();
    h.update(b"coffre-fort/emergency/v1:");
    h.update(secret);
    Key(h.finalize().into())
}

/// Coffre en mémoire, avec la clé de données pour pouvoir réenregistrer.
pub struct UnlockedVault {
    header: Header,
    data_key: Key,
    pub data: VaultData,
}

impl UnlockedVault {
    pub fn create(password: &str) -> Result<Self> {
        Self::create_with(password, KdfParams::new_default())
    }

    pub fn create_with(password: &str, kdf: KdfParams) -> Result<Self> {
        check_master_password(password)?;
        let mut v = UnlockedVault {
            header: Header { format: FORMAT.into(), version: VERSION, kdf: None, totp: false, keys: vec![], keys_changed: 0 },
            data_key: Key(crypto::random_bytes::<KEY_LEN>()),
            data: VaultData::default(),
        };
        v.set_password(password, kdf)?;
        Ok(v)
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn data_key(&self) -> &Key {
        &self.data_key
    }

    fn set_password(&mut self, password: &str, kdf: KdfParams) -> Result<()> {
        let w = wrap(&kdf.derive(password)?, &self.data_key, "password", Some(kdf))?;
        self.header.keys.retain(|k| k.kind != "password");
        self.header.keys.insert(0, w);
        self.header.keys_changed = crate::now_ms();
        Ok(())
    }

    pub fn seal(&mut self) -> Result<EncryptedVault> {
        self.header.totp = self.data.settings.unlock_totp_secret.is_some();
        let mut plain = serde_json::to_vec(&self.data)?;
        let res = crypto::encrypt(&self.data_key, &plain, &self.header.aad()?);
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
        let kdf = self
            .header
            .keys
            .iter()
            .find(|k| k.kind == "password")
            .and_then(|k| k.kdf.clone())
            .map(|k| k.fresh())
            .unwrap_or_else(KdfParams::new_default);
        self.set_password(new_password, kdf)
    }

    /// Crée (ou remplace) la clé de récupération et la renvoie, à imprimer.
    pub fn new_recovery_key(&mut self) -> Result<String> {
        let raw = data_encoding::BASE32_NOPAD.encode(&crypto::random_bytes::<20>());
        let code = raw.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-");
        let w = wrap(&recovery_kek(&code), &self.data_key, "recovery", None)?;
        self.header.keys.retain(|k| k.kind != "recovery");
        self.header.keys.push(w);
        self.header.keys_changed = crate::now_ms();
        Ok(code)
    }

    /// Crée (ou remplace) l'accès d'urgence : un secret aléatoire de 256 bits
    /// protège la clé de données, et il est découpé en parts pour des proches
    /// (`threshold` d'entre elles suffisent). Renvoie le texte des parts.
    pub fn new_emergency_access(&mut self, threshold: u8, holders: Vec<String>) -> Result<Vec<String>> {
        let n = u8::try_from(holders.len()).map_err(|_| Error::Invalid("trop de proches".into()))?;
        let mut secret = crypto::random_bytes::<32>();
        let shares = crate::shamir::split(&secret, threshold, n);
        let w = wrap(&emergency_kek(&secret), &self.data_key, "emergency", None);
        secret.zeroize();
        let (shares, w) = (shares?, w?);
        self.header.keys.retain(|k| k.kind != "emergency");
        self.header.keys.push(w);
        self.header.keys_changed = crate::now_ms();
        self.data.settings.emergency = Some(crate::model::EmergencyInfo { threshold, holders, created: crate::now_ms() });
        Ok(shares.iter().map(|(x, d)| crate::shamir::encode_share(threshold, *x, d)).collect())
    }

    pub fn remove_emergency_access(&mut self) {
        self.header.keys.retain(|k| k.kind != "emergency");
        self.header.keys_changed = crate::now_ms();
        self.data.settings.emergency = None;
    }

    pub fn remove_recovery_key(&mut self) {
        self.header.keys.retain(|k| k.kind != "recovery");
        self.header.keys_changed = crate::now_ms();
    }

    /// Ajoute (ou remplace) un membre à partir de son code de partage.
    /// Renvoie son empreinte, à comparer de vive voix.
    pub fn add_member(&mut self, name: &str, code: &str) -> Result<String> {
        let p = crate::pki::PublicIdentity::from_code(code)?;
        let fp = p.fingerprint();
        let sealed = p.seal(self.data_key.as_bytes(), member_aad(&fp).as_bytes())?;
        let mut m = Member { name: name.trim().to_string(), fingerprint: fp.clone(), public: p.code(), sealed, added: crate::now_ms(), mac: String::new() };
        m.mac = member_mac(&self.data_key, &m);
        self.drop_member_wrap(&fp);
        self.header.keys.push(json_wrap("member", &m)?);
        self.header.keys_changed = crate::now_ms();
        Ok(fp)
    }

    /// Membres dont l'enregistrement a bien été écrit par un détenteur de la clé.
    pub fn verified_members(&self) -> Vec<Member> {
        self.header.members().into_iter().filter(|m| !m.mac.is_empty() && member_mac(&self.data_key, m) == m.mac).collect()
    }

    fn drop_member_wrap(&mut self, fp: &str) {
        self.header.keys.retain(|k| {
            k.kind != "member"
                || B64.decode(&k.ciphertext).ok().and_then(|b| serde_json::from_slice::<Member>(&b).ok()).map(|m| m.fingerprint != fp).unwrap_or(true)
        });
    }

    /// Retire un membre puis change la clé de données : il ne pourra pas lire les
    /// versions suivantes. Le mot de passe du coffre (s'il en a un) est
    /// réenveloppé ; la clé de récupération, les parts d'urgence et les accès
    /// avec délai, qui protégeaient l'ancienne clé, sont supprimés.
    pub fn remove_member(&mut self, fp: &str, password: Option<&str>) -> Result<()> {
        if !self.verified_members().iter().any(|m| m.fingerprint == fp) {
            return Err(Error::Invalid("membre inconnu".into()));
        }
        self.check_password(password)?;
        self.drop_member_wrap(fp);
        self.rotate_data_key(password)
    }

    /// Vérifie le mot de passe du coffre, s'il en a un.
    fn check_password(&self, password: Option<&str>) -> Result<()> {
        if let Some(w) = self.header.keys.iter().find(|k| k.kind == "password") {
            let p = password.ok_or_else(|| Error::Invalid("le mot de passe de ce coffre est nécessaire".into()))?;
            let kdf = w.kdf.as_ref().ok_or_else(|| Error::Format("KDF".into()))?;
            unwrap(&kdf.derive(p)?, w).map_err(|_| Error::BadPassword)?;
        }
        Ok(())
    }

    /// Nouvelle clé de données, réenveloppée pour le mot de passe et les membres.
    pub fn rotate_data_key(&mut self, password: Option<&str>) -> Result<()> {
        self.check_password(password)?;
        let pw = self.header.keys.iter().find(|k| k.kind == "password").cloned();
        let members = self.verified_members();
        let old = self.data_key.clone();
        self.data_key = Key(crypto::random_bytes::<KEY_LEN>());
        self.header.keys.clear();
        let new_key = key_id(&self.data_key);
        let mac = B64.encode(hmac(&old, &[b"coffre-fort/rotation/v1", new_key.as_bytes()]));
        self.header.keys.push(json_wrap("rotation", &Rotation { new_key, mac })?);
        if let (Some(w), Some(p)) = (pw, password) {
            self.set_password(p, w.kdf.map(|k| k.fresh()).unwrap_or_else(KdfParams::new_default))?;
        }
        for m in members {
            self.add_member(&m.name, &m.public)?;
        }
        self.data.settings.emergency = None;
        self.header.keys_changed = crate::now_ms();
        Ok(())
    }

    /// Crée un accès d'urgence avec délai pour un proche (son code de partage).
    /// Renvoie le texte à confier à GitHub Actions (secret du dépôt), qui ne le
    /// publiera qu'après `days` jours sans refus.
    pub fn add_delayed(&mut self, name: &str, login: &str, code: &str, days: u32) -> Result<String> {
        let p = crate::pki::PublicIdentity::from_code(code)?;
        let fp = p.fingerprint();
        let mut secret = crypto::random_bytes::<32>();
        let wrap = wrap(&delayed_kek(&secret), &self.data_key, "delayed-inner", None);
        let sealed = p.seal(&secret, delayed_aad(&fp).as_bytes());
        secret.zeroize();
        let d = Delayed { name: name.trim().into(), login: login.trim().into(), fingerprint: fp.clone(), days, wrap: wrap?, added: crate::now_ms() };
        self.remove_delayed(&fp);
        self.header.keys.push(json_wrap("delayed", &d)?);
        self.header.keys_changed = crate::now_ms();
        Ok(B64.encode(serde_json::to_vec(&sealed?)?))
    }

    pub fn remove_delayed(&mut self, fp: &str) {
        self.header.keys.retain(|k| {
            k.kind != "delayed"
                || B64.decode(&k.ciphertext).ok().and_then(|b| serde_json::from_slice::<Delayed>(&b).ok()).map(|d| d.fingerprint != fp).unwrap_or(true)
        });
        self.header.keys_changed = crate::now_ms();
    }

    /// Reprend les enveloppes d'une copie distante plus récente (mot de passe
    /// changé sur un autre appareil), à condition qu'elle ait la même clé de données.
    /// Renvoie vrai si les enveloppes distantes ont été adoptées.
    pub fn adopt_keys_from(&mut self, other: &EncryptedVault) -> bool {
        if other.header.version >= 2 && other.header.keys_changed > self.header.keys_changed {
            // Vérifie que l'enveloppe distante protège bien NOTRE clé de données
            // n'est pas possible sans le mot de passe ; mais le contenu distant a
            // été déchiffré avec notre clé, donc la copie vient du même coffre.
            self.header.keys = other.header.keys.clone();
            self.header.keys_changed = other.header.keys_changed;
            return true;
        }
        false
    }

    /// Déchiffre une copie distante pour la fusionner. Si elle utilise une autre
    /// clé de données (membre retiré sur un autre appareil) et que ses enveloppes
    /// sont plus récentes, on adopte sa clé et ses enveloppes : l'enregistrement
    /// suivant sera chiffré avec la nouvelle clé.
    pub fn absorb(&mut self, other: &EncryptedVault, password: Option<&str>, identity: Option<&crate::pki::Identity>) -> Result<VaultData> {
        if let Ok(d) = other.decrypt_payload(&self.data_key) {
            return Ok(d);
        }
        let by_password = password.map(|p| other.unlock(p));
        let rv = match (by_password, identity) {
            (Some(Ok(rv)), _) => rv,
            (_, Some(id)) => {
                // Les codes de partage sont publics : n'importe qui pourrait
                // fabriquer un « coffre » ouvrable par ce membre. On exige la
                // preuve que la nouvelle clé a été choisie par un détenteur de l'ancienne.
                let rv = other.unlock_with_identity(id)?;
                let want = key_id(&rv.data_key);
                let proven = other.header.keys.iter().filter(|k| k.kind == "rotation").any(|k| {
                    B64.decode(&k.ciphertext).ok().and_then(|b| serde_json::from_slice::<Rotation>(&b).ok()).is_some_and(|r| {
                        r.new_key == want && B64.decode(&r.mac).is_ok_and(|m| m == hmac(&self.data_key, &[b"coffre-fort/rotation/v1", want.as_bytes()]))
                    })
                });
                if !proven {
                    return Err(Error::Invalid("la copie en ligne du coffre partagé a une clé inconnue : demande au propriétaire".into()));
                }
                rv
            }
            _ => return Err(Error::BadPassword),
        };
        if other.header.keys_changed > self.header.keys_changed {
            self.data_key = rv.data_key.clone();
            self.header.keys = other.header.keys.clone();
            self.header.keys_changed = other.header.keys_changed;
        }
        Ok(rv.data)
    }

    /// Déchiffre une copie distante (même clé de données, ou mot de passe fourni).
    pub fn try_unlock_other(&self, other: &EncryptedVault, password_hint: Option<&str>) -> Result<VaultData> {
        if let Ok(d) = other.decrypt_payload(&self.data_key) {
            return Ok(d);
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

/// Clé de données enveloppée par un code PIN, gardée seulement sur l'appareil.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinBlob {
    pub kdf: KdfParams,
    pub key: WrappedKey,
    /// Essais restants avant effacement.
    pub attempts_left: u32,
}

impl PinBlob {
    pub fn new(pin: &str, data_key: &Key) -> Result<Self> {
        if pin.chars().count() < 4 || !pin.chars().all(|c| c.is_ascii_digit()) {
            return Err(Error::Invalid("le code PIN doit comporter au moins 4 chiffres".into()));
        }
        let kdf = KdfParams::new_default();
        let key = wrap(&kdf.derive(pin)?, data_key, "pin", None)?;
        Ok(PinBlob { kdf, key, attempts_left: 3 })
    }

    pub fn open(&self, pin: &str) -> Result<Key> {
        unwrap(&self.kdf.derive(pin)?, &self.key).map_err(|_| Error::Invalid("code PIN incorrect".into()))
    }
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
    fn change_password_keeps_data_key() {
        let mut v = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        let before = *v.data_key().as_bytes();
        v.change_password("nouveau mot de passe").unwrap();
        let enc = v.seal().unwrap();
        assert!(enc.unlock("correct horse battery").is_err());
        let u = enc.unlock("nouveau mot de passe").unwrap();
        assert_eq!(*u.data_key().as_bytes(), before);
    }

    #[test]
    fn recovery_key_unlocks() {
        let mut v = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        let code = v.new_recovery_key().unwrap();
        assert_eq!(code.split('-').count(), 8);
        let enc = v.seal().unwrap();
        assert!(enc.header.has_recovery());
        assert!(enc.unlock_with_recovery("AAAA-BBBB").is_err());
        let u = enc.unlock_with_recovery(&code.to_lowercase().replace('-', " ")).unwrap();
        assert_eq!(u.data_key().as_bytes(), v.data_key().as_bytes());
    }

    #[test]
    fn emergency_access_unlocks_with_enough_shares() {
        let mut v = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        let holders = vec!["Alice".to_string(), "Bob".into(), "Chloé".into()];
        let shares = v.new_emergency_access(2, holders).unwrap();
        assert_eq!(shares.len(), 3);
        assert_eq!(v.data.settings.emergency.as_ref().unwrap().threshold, 2);
        let enc = v.seal().unwrap();
        assert!(enc.header.has_emergency());
        assert!(enc.unlock_with_emergency(&shares[..1]).is_err());
        let u = enc.unlock_with_emergency(&[shares[2].clone(), shares[0].clone()]).unwrap();
        assert_eq!(u.data_key().as_bytes(), v.data_key().as_bytes());
        // Parts d'un autre partage : refusées.
        let mut other = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        let foreign = other.new_emergency_access(2, vec!["A".into(), "B".into()]).unwrap();
        assert!(enc.unlock_with_emergency(&foreign).is_err());
        // Un nouveau partage remplace l'ancien.
        let fresh = v.new_emergency_access(2, vec!["A".into(), "B".into()]).unwrap();
        let enc = v.seal().unwrap();
        assert!(enc.unlock_with_emergency(&shares[..2]).is_err());
        assert!(enc.unlock_with_emergency(&fresh).is_ok());
        v.remove_emergency_access();
        assert!(!v.seal().unwrap().header.has_emergency());
    }

    #[test]
    fn v1_files_are_converted() {
        // Fabrique un fichier au format v1 (clé dérivée directement du mot de passe).
        let kdf = fast();
        let key = kdf.derive("correct horse battery").unwrap();
        let header = Header { format: FORMAT.into(), version: 1, kdf: Some(kdf), totp: false, keys: vec![], keys_changed: 0 };
        let data = VaultData::default();
        let plain = serde_json::to_vec(&data).unwrap();
        let (nonce, ct) = crypto::encrypt(&key, &plain, &header.aad().unwrap()).unwrap();
        let enc = EncryptedVault { header, nonce: B64.encode(nonce), ciphertext: B64.encode(ct), saved: 0 };
        let mut u = enc.unlock("correct horse battery").unwrap();
        let v2 = u.seal().unwrap();
        assert_eq!(v2.header.version, 2);
        assert!(v2.unlock("correct horse battery").is_ok());
    }

    #[test]
    fn pin_blob() {
        let v = UnlockedVault::create_with("correct horse battery", fast()).unwrap();
        assert!(PinBlob::new("12a4", v.data_key()).is_err());
        let mut b = PinBlob::new("1234", v.data_key()).unwrap();
        b.kdf = fast(); // re-enveloppe avec des paramètres rapides pour le test
        b.key = wrap(&b.kdf.derive("1234").unwrap(), v.data_key(), "pin", None).unwrap();
        assert!(b.open("0000").is_err());
        assert_eq!(b.open("1234").unwrap().as_bytes(), v.data_key().as_bytes());
    }

    #[test]
    fn short_master_refused() {
        assert!(UnlockedVault::create_with("court", fast()).is_err());
    }

    #[test]
    fn shared_vault_members_rotation_and_delayed_access() {
        use crate::pki::Identity;
        let fast = || KdfParams::with_cost(8 * 1024, 1, 1);
        let alice = Identity::generate();
        let bob = Identity::generate();
        let carol = Identity::generate();
        let mut v = UnlockedVault::create_with("mot-de-passe-partage", fast()).unwrap();
        v.data.add(crate::model::EntryInput { title: "Netflix".into(), password: "n1".into(), ..Default::default() });
        let fa = v.add_member("Alice", &alice.public().unwrap().code()).unwrap();
        let fb = v.add_member("Bob", &bob.public().unwrap().code()).unwrap();
        assert_eq!(v.header().members().len(), 2);
        let enc = v.seal().unwrap();
        // Une ancienne version relit et réenregistre le fichier sans perdre les membres.
        let json = enc.to_json().unwrap();
        let again = EncryptedVault::from_json(&json).unwrap();
        assert_eq!(again.header.members().len(), 2);
        assert_eq!(again.unlock_with_identity(&bob).unwrap().data.entries[0].title, "Netflix");
        assert!(again.unlock_with_identity(&carol).is_err());

        // Accès d'urgence avec délai pour Carol.
        let released = v.add_delayed("Carol", "carol-gh", &carol.public().unwrap().code(), 7).unwrap();
        let enc = v.seal().unwrap();
        assert!(enc.unlock_with_delayed(&bob, &released).is_err(), "seulement pour Carol");
        assert_eq!(enc.unlock_with_delayed(&carol, &released).unwrap().data.entries.len(), 1);

        // Retrait de Bob : nouvelle clé de données.
        assert!(v.remove_member(&fb, Some("mauvais-mot-de-passe")).is_err());
        v.remove_member(&fb, Some("mot-de-passe-partage")).unwrap();
        let enc = v.seal().unwrap();
        assert!(enc.unlock_with_identity(&bob).is_err(), "Bob retiré");
        assert!(enc.unlock_with_identity(&alice).is_ok());
        assert!(enc.unlock("mot-de-passe-partage").is_ok());
        assert!(enc.unlock_with_delayed(&carol, &released).is_err(), "accès avec délai supprimé à la rotation");
        assert_eq!(enc.header.members().iter().map(|m| m.fingerprint.clone()).collect::<Vec<_>>(), vec![fa]);
        // L'ancienne copie ne s'ouvre plus avec la nouvelle clé.
        assert!(again.unlock_with_data_key(v.data_key()).is_err());
        // L'appareil d'Alice (ancienne clé) fusionne la copie tournée avec son identité.
        let mut old = again.unlock_with_identity(&alice).unwrap();
        let rotated = v.seal().unwrap();
        old.absorb(&rotated, None, Some(&alice)).unwrap();
        assert_eq!(old.data_key().as_bytes(), v.data_key().as_bytes());
        assert!(old.seal().unwrap().unlock_with_identity(&alice).is_ok());
        // Un faux coffre fabriqué avec le code public d'Alice est refusé.
        let mut forged = UnlockedVault::create_with("mot-de-passe-pirate", fast()).unwrap();
        forged.add_member("Alice", &alice.public().unwrap().code()).unwrap();
        forged.header.keys_changed = crate::now_ms() + 10_000;
        let forged = forged.seal().unwrap();
        assert!(old.absorb(&forged, None, Some(&alice)).is_err());
        // Un code de membre remplacé dans l'en-tête (sans la clé) est ignoré.
        let mut tampered = v.seal().unwrap();
        for k in tampered.header.keys.iter_mut().filter(|k| k.kind == "member") {
            let mut m: Member = serde_json::from_slice(&B64.decode(&k.ciphertext).unwrap()).unwrap();
            m.public = carol.public().unwrap().code();
            k.ciphertext = B64.encode(serde_json::to_vec(&m).unwrap());
        }
        let t = tampered.unlock("mot-de-passe-partage").unwrap();
        assert!(t.verified_members().is_empty());
    }

}
