//! Clés d'accès (passkeys) dans Android, via le Gestionnaire d'identifiants
//! (Credential Manager, Android 14+).
//!
//! Le service Kotlin `CoffreCredentialService` liste les clés, et la fenêtre
//! `AutofillActivity` (mode passkey) crée ou signe après déverrouillage. Les
//! deux passent par `AutofillBridge.call` avec les opérations `passkey_*`.
//!
//! Vérification de l'appelant :
//! - un navigateur reconnu (liste « privileged apps » de Google) donne l'origine
//!   du site et l'empreinte du clientDataJSON qu'il a construit lui-même ;
//! - une app native doit être déclarée par le site dans
//!   `https://<rpId>/.well-known/assetlinks.json` (Digital Asset Links).

use crate::state::Inner;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64U;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use vault_core::passkey;

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PkArgs {
    pub rp_id: String,
    pub allow: Vec<String>,
    pub request_json: String,
    pub credential_id: String,
    /// Origine donnée par un navigateur reconnu (vide pour une app native).
    pub origin: String,
    /// SHA-256 du clientDataJSON du navigateur, en base64 (avec ou sans remplissage).
    pub client_data_hash: String,
    pub package: String,
    /// Empreintes SHA-256 du certificat de signature de l'app appelante (hexadécimal).
    pub cert_fingerprints: Vec<String>,
}

fn norm_fp(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_uppercase()
}

fn decode_b64(s: &str) -> Option<Vec<u8>> {
    let t = s.trim().trim_end_matches('=');
    B64U.decode(t).ok().or_else(|| B64.decode(s.trim()).ok())
}

/// Le site déclare-t-il cette app (paquet + certificat) dans son assetlinks.json ?
pub fn asset_links_allow(doc: &Value, package: &str, fingerprints: &[String]) -> bool {
    let want: Vec<String> = fingerprints.iter().map(|f| norm_fp(f)).collect();
    doc.as_array().into_iter().flatten().any(|st| {
        let rel_ok = st["relation"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).any(|r| {
            r == "delegate_permission/common.get_login_creds" || r == "delegate_permission/common.handle_all_urls"
        });
        let t = &st["target"];
        rel_ok
            && t["namespace"] == "android_app"
            && t["package_name"].as_str() == Some(package)
            && t["sha256_cert_fingerprints"].as_array().into_iter().flatten().filter_map(|f| f.as_str()).any(|f| want.contains(&norm_fp(f)))
    })
}

fn fetch_asset_links(rp_id: &str) -> Result<Value, String> {
    let url = format!("https://{rp_id}/.well-known/assetlinks.json");
    tauri::async_runtime::block_on(async move {
        let c = reqwest::Client::builder()
            .user_agent("coffre-fort-gestionnaire")
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;
        let r = c.get(&url).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("assetlinks.json introuvable ({})", r.status()));
        }
        r.json::<Value>().await.map_err(|e| e.to_string())
    })
}

/// Client data et empreinte à signer, après vérification de l'appelant.
/// Renvoie (clientDataJSON à renvoyer, empreinte SHA-256).
fn client_data(a: &PkArgs, kind: &str, rp_id: &str, challenge: &str, links: impl Fn(&str) -> Result<Value, String>) -> Result<(Vec<u8>, Vec<u8>), String> {
    if challenge.is_empty() {
        return Err("défi manquant".into());
    }
    if !a.origin.trim().is_empty() {
        let origin = a.origin.trim().trim_end_matches('/');
        if !passkey::origin_allowed(origin, rp_id) {
            return Err(format!("le site {origin} ne peut pas utiliser une clé de {rp_id}"));
        }
        // Le navigateur a construit son propre clientDataJSON : on renvoie un
        // équivalent lisible (remplacé par le navigateur) et on signe son empreinte.
        let cd = serde_json::to_vec(&json!({"type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false})).unwrap();
        let hash = match decode_b64(&a.client_data_hash) {
            Some(h) if h.len() == 32 => h,
            _ => Sha256::digest(&cd).to_vec(),
        };
        return Ok((cd, hash));
    }
    // App native : le site doit la déclarer.
    if a.package.trim().is_empty() || a.cert_fingerprints.is_empty() {
        return Err("application appelante inconnue".into());
    }
    let doc = links(rp_id)?;
    if !asset_links_allow(&doc, a.package.trim(), &a.cert_fingerprints) {
        return Err(format!("{rp_id} n'autorise pas l'application {}", a.package.trim()));
    }
    let fp: Vec<u8> = (0..norm_fp(&a.cert_fingerprints[0]).len() / 2)
        .filter_map(|i| u8::from_str_radix(&norm_fp(&a.cert_fingerprints[0])[i * 2..i * 2 + 2], 16).ok())
        .collect();
    let origin = format!("android:apk-key-hash:{}", B64U.encode(fp));
    let cd = serde_json::to_vec(&json!({"type": kind, "challenge": challenge, "origin": origin, "androidPackageName": a.package.trim()})).unwrap();
    let hash = Sha256::digest(&cd).to_vec();
    Ok((cd, hash))
}

pub fn call(s: &Inner, method: &str, a: &PkArgs) -> Result<Value, String> {
    call_with(s, method, a, fetch_asset_links)
}

fn call_with(s: &Inner, method: &str, a: &PkArgs, links: impl Fn(&str) -> Result<Value, String>) -> Result<Value, String> {
    match method {
        "passkey_list" => {
            let rp_id = a.rp_id.trim().to_lowercase();
            s.with_vault(|v| {
                let list: Vec<Value> = v
                    .data
                    .fillable()
                    .flat_map(|e| e.passkeys.iter().map(move |p| (e, p)))
                    .filter(|(_, p)| p.rp_id == rp_id && (a.allow.is_empty() || a.allow.contains(&p.credential_id)))
                    .map(|(e, p)| json!({"entryId": e.id, "title": e.title, "credentialId": p.credential_id, "userName": p.user_name, "displayName": p.user_display_name}))
                    .collect();
                Ok(json!(list))
            })
        }
        "passkey_create" => {
            let req: Value = serde_json::from_str(&a.request_json).map_err(|e| e.to_string())?;
            let rp_id = req["rp"]["id"].as_str().unwrap_or("").trim().to_lowercase();
            if rp_id.is_empty() {
                return Err("rpId manquant".into());
            }
            let challenge = req["challenge"].as_str().unwrap_or("");
            let (cd, _hash) = client_data(a, "webauthn.create", &rp_id, challenge, links)?;
            let excluded: Vec<String> = req["excludeCredentials"].as_array().into_iter().flatten().filter_map(|c| c["id"].as_str().map(String::from)).collect();
            let user = &req["user"];
            s.mutate(|v| {
                if v.data.active().any(|e| e.passkeys.iter().any(|p| p.rp_id == rp_id && excluded.contains(&p.credential_id))) {
                    return Err("Une clé d'accès existe déjà pour ce compte dans Coffre-fort".into());
                }
                let reg = passkey::new_credential(
                    &rp_id,
                    req["rp"]["name"].as_str().unwrap_or(&rp_id),
                    user["id"].as_str().unwrap_or(""),
                    user["name"].as_str().unwrap_or(""),
                    user["displayName"].as_str().unwrap_or(""),
                )
                .map_err(|e| e.to_string())?;
                let cid = reg.passkey.credential_id.clone();
                v.data.attach_passkey(reg.passkey);
                Ok(json!({
                    "id": cid,
                    "rawId": cid,
                    "type": "public-key",
                    "authenticatorAttachment": "platform",
                    "response": {
                        "clientDataJSON": B64U.encode(&cd),
                        "attestationObject": B64U.encode(&reg.attestation_object),
                        "authenticatorData": B64U.encode(&reg.authenticator_data),
                        "publicKey": B64U.encode(&reg.public_key_spki),
                        "publicKeyAlgorithm": -7,
                        "transports": ["internal", "hybrid"],
                    },
                    "clientExtensionResults": {"credProps": {"rk": true}},
                }))
            })
        }
        "passkey_get" => {
            let req: Value = serde_json::from_str(&a.request_json).map_err(|e| e.to_string())?;
            let rp_id = req["rpId"].as_str().unwrap_or(&a.rp_id).trim().to_lowercase();
            let challenge = req["challenge"].as_str().unwrap_or("");
            let (cd, hash) = client_data(a, "webauthn.get", &rp_id, challenge, links)?;
            s.with_vault(|v| {
                let p = v
                    .data
                    .fillable()
                    .flat_map(|e| e.passkeys.iter())
                    .find(|p| p.rp_id == rp_id && p.credential_id == a.credential_id)
                    .ok_or("clé d'accès introuvable")?;
                let sig = passkey::assert_hash(p, &hash).map_err(|e| e.to_string())?;
                Ok(json!({
                    "id": p.credential_id,
                    "rawId": p.credential_id,
                    "type": "public-key",
                    "authenticatorAttachment": "platform",
                    "response": {
                        "clientDataJSON": B64U.encode(&cd),
                        "authenticatorData": B64U.encode(&sig.authenticator_data),
                        "signature": B64U.encode(&sig.signature),
                        "userHandle": p.user_handle,
                    },
                    "clientExtensionResults": {},
                }))
            })
        }
        other => Err(format!("Opération inconnue : {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89";

    fn links(_: &str) -> Result<Value, String> {
        Ok(json!([{
            "relation": ["delegate_permission/common.get_login_creds"],
            "target": {"namespace": "android_app", "package_name": "com.exemple.app", "sha256_cert_fingerprints": [FP]}
        }]))
    }

    #[test]
    fn create_then_sign_from_app_and_browser() {
        let dir = std::env::temp_dir().join(format!("cf-apk-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::state::AppState::new(dir.clone());
        let s = &state.0;
        let mut v = vault_core::UnlockedVault::create_with("motdepasse-test-long", vault_core::KdfParams::with_cost(8 * 1024, 1, 1)).unwrap();
        s.write_file(&v.seal().unwrap()).unwrap();
        *s.vault.lock().unwrap() = Some(v);

        let req = json!({"rp": {"id": "exemple.fr", "name": "Exemple"}, "user": {"id": "dXNlcg", "name": "moi@ex.fr", "displayName": "Moi"}, "challenge": "Y2hhbA"}).to_string();
        // App native déclarée par le site.
        let app = PkArgs { request_json: req.clone(), package: "com.exemple.app".into(), cert_fingerprints: vec![FP.into()], ..Default::default() };
        let r = call_with(s, "passkey_create", &app, links).unwrap();
        let cid = r["id"].as_str().unwrap().to_string();
        let cd: Value = serde_json::from_slice(&B64U.decode(r["response"]["clientDataJSON"].as_str().unwrap()).unwrap()).unwrap();
        assert!(cd["origin"].as_str().unwrap().starts_with("android:apk-key-hash:"));
        // App non déclarée : refus.
        let other = PkArgs { package: "com.pirate".into(), ..app };
        assert!(call_with(s, "passkey_create", &other, links).is_err());

        let list = call_with(s, "passkey_list", &PkArgs { rp_id: "exemple.fr".into(), ..Default::default() }, links).unwrap();
        assert_eq!(list.as_array().unwrap().len(), 1);

        // Navigateur reconnu : origine + empreinte fournies.
        let get = json!({"rpId": "exemple.fr", "challenge": "Y2hhbA"}).to_string();
        let b = PkArgs { request_json: get.clone(), credential_id: cid.clone(), origin: "https://www.exemple.fr".into(), client_data_hash: B64.encode([7u8; 32]), ..Default::default() };
        let r = call_with(s, "passkey_get", &b, links).unwrap();
        assert_eq!(r["id"], cid);
        // Origine d'un autre site : refus.
        let bad = PkArgs { origin: "https://exemple.fr.evil.com".into(), ..b };
        assert!(call_with(s, "passkey_get", &bad, links).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
