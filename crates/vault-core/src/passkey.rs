//! Clés d'accès (passkeys WebAuthn), synchronisées avec le coffre.
//!
//! Coffre-fort joue le rôle d'un authentificateur logiciel : il crée une clé
//! P-256 par compte (algorithme ES256, -7), produit l'objet d'attestation
//! (format « none ») à l'inscription, puis signe les demandes de connexion.
//! Le navigateur (l'extension) fournit le `clientDataJSON` ; on vérifie ici que
//! son origine correspond bien au site (rpId) avant toute opération.

use crate::{now_ms, Error, Result};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64U};
use base64::Engine;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

/// AAGUID de Coffre-fort (identifie le modèle d'authentificateur, pas l'utilisateur).
pub const AAGUID: [u8; 16] = *b"CoffreFortOrhuk1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Passkey {
    /// Identifiant de la clé (base64url), choisi par l'authentificateur.
    pub credential_id: String,
    /// Domaine du site (relying party), par ex. `github.com`.
    pub rp_id: String,
    #[serde(default)]
    pub rp_name: String,
    /// Identifiant de l'utilisateur chez le site (base64url, opaque).
    pub user_handle: String,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub user_display_name: String,
    /// Clé privée P-256, PKCS#8 DER en base64.
    pub private_key: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub last_used: i64,
}

/// Données client vérifiées (extraites du clientDataJSON).
#[derive(Deserialize)]
struct ClientData {
    #[serde(rename = "type")]
    kind: String,
    origin: String,
    challenge: String,
}

/// L'origine `https://hote` doit appartenir au rpId (égal ou sous-domaine),
/// et le rpId ne doit pas être un suffixe public (`co.uk`, `github.io`).
pub fn origin_allowed(origin: &str, rp_id: &str) -> bool {
    let Ok(u) = url::Url::parse(origin) else { return false };
    let Some(host) = u.host_str() else { return false };
    let host = host.to_lowercase();
    let rp = rp_id.trim().to_lowercase();
    let secure = u.scheme() == "https" || (u.scheme() == "http" && host == "localhost");
    if !secure || rp.is_empty() {
        return false;
    }
    if host != rp && !host.ends_with(&format!(".{rp}")) {
        return false;
    }
    rp == "localhost" || crate::model::registrable(&rp).is_some()
}

fn check_client_data(client_data_json: &[u8], kind: &str, rp_id: &str) -> Result<()> {
    let cd: ClientData = serde_json::from_slice(client_data_json).map_err(|_| Error::Invalid("clientDataJSON illisible".into()))?;
    if cd.kind != kind {
        return Err(Error::Invalid("type de demande inattendu".into()));
    }
    if cd.challenge.is_empty() {
        return Err(Error::Invalid("défi manquant".into()));
    }
    if !origin_allowed(&cd.origin, rp_id) {
        return Err(Error::Invalid(format!("le site {} ne peut pas utiliser une clé de {rp_id}", cd.origin)));
    }
    Ok(())
}

// --- CBOR minimal (seulement ce qu'il faut pour WebAuthn) ---------------------

fn cbor_head(out: &mut Vec<u8>, major: u8, n: u64) {
    let m = major << 5;
    match n {
        0..=23 => out.push(m | n as u8),
        24..=0xff => out.extend([m | 24, n as u8]),
        0x100..=0xffff => {
            out.push(m | 25);
            out.extend((n as u16).to_be_bytes());
        }
        _ => {
            out.push(m | 26);
            out.extend((n as u32).to_be_bytes());
        }
    }
}

fn cbor_int(out: &mut Vec<u8>, v: i64) {
    if v >= 0 {
        cbor_head(out, 0, v as u64)
    } else {
        cbor_head(out, 1, (-1 - v) as u64)
    }
}

fn cbor_bytes(out: &mut Vec<u8>, b: &[u8]) {
    cbor_head(out, 2, b.len() as u64);
    out.extend_from_slice(b);
}

fn cbor_text(out: &mut Vec<u8>, s: &str) {
    cbor_head(out, 3, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

// -----------------------------------------------------------------------------

fn signing_key(p: &Passkey) -> Result<SigningKey> {
    let mut der = STANDARD.decode(&p.private_key).map_err(|_| Error::Invalid("clé d'accès abîmée".into()))?;
    let k = SigningKey::from_pkcs8_der(&der).map_err(|_| Error::Invalid("clé d'accès abîmée".into()));
    der.zeroize();
    k
}

/// Clé publique au format COSE (EC2, P-256, ES256).
fn cose_key(k: &SigningKey) -> Vec<u8> {
    let point = k.verifying_key().to_encoded_point(false);
    let mut out = Vec::new();
    cbor_head(&mut out, 5, 5);
    cbor_int(&mut out, 1); // kty
    cbor_int(&mut out, 2); // EC2
    cbor_int(&mut out, 3); // alg
    cbor_int(&mut out, -7); // ES256
    cbor_int(&mut out, -1); // crv
    cbor_int(&mut out, 1); // P-256
    cbor_int(&mut out, -2); // x
    cbor_bytes(&mut out, point.x().expect("point non compressé"));
    cbor_int(&mut out, -3); // y
    cbor_bytes(&mut out, point.y().expect("point non compressé"));
    out
}

/// Indicateurs : présence (UP), vérification (UV), sauvegardable et sauvegardée
/// (BE, BS : la clé est synchronisée avec le coffre).
const FLAGS: u8 = 0x01 | 0x04 | 0x08 | 0x10;
const FLAG_AT: u8 = 0x40;

fn auth_data(rp_id: &str, extra_flags: u8, attested: Option<&[u8]>) -> Vec<u8> {
    let mut out = Sha256::digest(rp_id.as_bytes()).to_vec();
    out.push(FLAGS | extra_flags);
    // Compteur toujours à zéro : normal pour une clé synchronisée.
    out.extend(0u32.to_be_bytes());
    if let Some(a) = attested {
        out.extend_from_slice(a);
    }
    out
}

pub struct Registration {
    pub passkey: Passkey,
    pub attestation_object: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    /// Clé publique SubjectPublicKeyInfo (DER), pour `getPublicKey()`.
    pub public_key_spki: Vec<u8>,
}

/// Crée une clé d'accès pour `rp_id` (inscription WebAuthn).
pub fn register(
    rp_id: &str,
    rp_name: &str,
    user_handle: &str,
    user_name: &str,
    user_display_name: &str,
    client_data_json: &[u8],
) -> Result<Registration> {
    check_client_data(client_data_json, "webauthn.create", rp_id)?;
    new_credential(rp_id, rp_name, user_handle, user_name, user_display_name)
}

/// Crée une clé d'accès sans vérifier de clientDataJSON : l'appelant a déjà
/// vérifié l'origine (Android : navigateur reconnu ou Digital Asset Links).
pub fn new_credential(rp_id: &str, rp_name: &str, user_handle: &str, user_name: &str, user_display_name: &str) -> Result<Registration> {
    if B64U.decode(user_handle).map(|h| h.is_empty() || h.len() > 64).unwrap_or(true) {
        return Err(Error::Invalid("identifiant d'utilisateur invalide".into()));
    }
    let key = SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
    let cred_id = crate::crypto::random_bytes::<16>();
    let mut attested = AAGUID.to_vec();
    attested.extend((cred_id.len() as u16).to_be_bytes());
    attested.extend_from_slice(&cred_id);
    attested.extend(cose_key(&key));
    let auth = auth_data(rp_id, FLAG_AT, Some(&attested));

    let mut att = Vec::new();
    cbor_head(&mut att, 5, 3);
    cbor_text(&mut att, "fmt");
    cbor_text(&mut att, "none");
    cbor_text(&mut att, "attStmt");
    cbor_head(&mut att, 5, 0);
    cbor_text(&mut att, "authData");
    cbor_bytes(&mut att, &auth);

    let pkcs8 = key.to_pkcs8_der().map_err(|e| Error::Invalid(e.to_string()))?;
    let spki = key.verifying_key().to_public_key_der().map_err(|e| Error::Invalid(e.to_string()))?;
    let now = now_ms();
    Ok(Registration {
        passkey: Passkey {
            credential_id: B64U.encode(cred_id),
            rp_id: rp_id.to_lowercase(),
            rp_name: rp_name.to_string(),
            user_handle: user_handle.to_string(),
            user_name: user_name.to_string(),
            user_display_name: user_display_name.to_string(),
            private_key: STANDARD.encode(pkcs8.as_bytes()),
            created: now,
            last_used: now,
        },
        attestation_object: att,
        authenticator_data: auth,
        public_key_spki: spki.as_bytes().to_vec(),
    })
}

pub struct Assertion {
    pub authenticator_data: Vec<u8>,
    /// Signature ECDSA encodée en DER, comme l'attend WebAuthn.
    pub signature: Vec<u8>,
}

/// Signe une demande de connexion WebAuthn.
pub fn assert(p: &Passkey, client_data_json: &[u8]) -> Result<Assertion> {
    check_client_data(client_data_json, "webauthn.get", &p.rp_id)?;
    assert_hash(p, &Sha256::digest(client_data_json))
}

/// Signe une demande de connexion à partir de l'empreinte SHA-256 du
/// clientDataJSON (fournie par un navigateur Android reconnu).
pub fn assert_hash(p: &Passkey, client_data_hash: &[u8]) -> Result<Assertion> {
    if client_data_hash.len() != 32 {
        return Err(Error::Invalid("empreinte clientData invalide".into()));
    }
    let key = signing_key(p)?;
    let auth = auth_data(&p.rp_id, 0, None);
    let mut msg = auth.clone();
    msg.extend_from_slice(client_data_hash);
    let sig: Signature = key.sign(&msg);
    Ok(Assertion { authenticator_data: auth, signature: sig.to_der().as_bytes().to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;
    use p256::pkcs8::DecodePublicKey;

    fn cd(kind: &str, origin: &str) -> Vec<u8> {
        format!(r#"{{"type":"{kind}","challenge":"abc","origin":"{origin}","crossOrigin":false}}"#).into_bytes()
    }

    #[test]
    fn origins() {
        assert!(origin_allowed("https://github.com", "github.com"));
        assert!(origin_allowed("https://login.example.co.uk", "example.co.uk"));
        assert!(!origin_allowed("http://github.com", "github.com"));
        assert!(!origin_allowed("https://evilgithub.com", "github.com"));
        assert!(!origin_allowed("https://github.com", "co.uk"));
        assert!(!origin_allowed("https://a.github.io", "github.io"));
        assert!(origin_allowed("http://localhost:8080", "localhost"));
    }

    #[test]
    fn register_then_assert() {
        let handle = B64U.encode(b"user-42");
        let reg = register("example.com", "Exemple", &handle, "moi@ex.com", "Moi", &cd("webauthn.create", "https://www.example.com")).unwrap();
        assert!(register("example.com", "E", &handle, "a", "a", &cd("webauthn.create", "https://pirate.com")).is_err());
        assert!(register("example.com", "E", &handle, "a", "a", &cd("webauthn.get", "https://example.com")).is_err());

        // L'objet d'attestation se décode et contient la clé publique.
        let v: ciborium::Value = ciborium::from_reader(reg.attestation_object.as_slice()).unwrap();
        let map = v.as_map().unwrap();
        let get = |k: &str| map.iter().find(|(a, _)| a.as_text() == Some(k)).map(|(_, b)| b.clone()).unwrap();
        assert_eq!(get("fmt").as_text(), Some("none"));
        let auth = get("authData").as_bytes().unwrap().clone();
        assert_eq!(&auth[..32], Sha256::digest(b"example.com").as_slice());
        assert_eq!(auth[32] & 0x45, 0x45);
        assert_eq!(&auth[37..53], &AAGUID);
        let id_len = u16::from_be_bytes([auth[53], auth[54]]) as usize;
        assert_eq!(B64U.encode(&auth[55..55 + id_len]), reg.passkey.credential_id);
        let cose: ciborium::Value = ciborium::from_reader(&auth[55 + id_len..]).unwrap();
        let cose = cose.as_map().unwrap();
        let x = cose.iter().find(|(k, _)| k.as_integer() == Some((-2).into())).unwrap().1.as_bytes().unwrap().clone();

        let vk = VerifyingKey::from_public_key_der(&reg.public_key_spki).unwrap();
        assert_eq!(vk.to_encoded_point(false).x().unwrap().as_slice(), x.as_slice());

        // Connexion : la signature se vérifie avec la clé publique enregistrée.
        let client = cd("webauthn.get", "https://example.com");
        let a = assert(&reg.passkey, &client).unwrap();
        let mut msg = a.authenticator_data.clone();
        msg.extend(Sha256::digest(&client));
        let sig = Signature::from_der(&a.signature).unwrap();
        vk.verify(&msg, &sig).unwrap();
        assert!(assert(&reg.passkey, &cd("webauthn.get", "https://autre.com")).is_err());

        // La clé survit à un aller-retour JSON (synchro).
        let json = serde_json::to_string(&reg.passkey).unwrap();
        let back: Passkey = serde_json::from_str(&json).unwrap();
        assert!(assert(&back, &client).is_ok());
    }
}
