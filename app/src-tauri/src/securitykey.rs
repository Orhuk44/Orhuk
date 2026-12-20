//! Déverrouillage par clé de sécurité FIDO2 (YubiKey, SoloKey, Token2…) sur Windows.
//!
//! La clé calcule un secret avec l'extension `hmac-secret` (PRF) à partir d'un
//! sel propre à l'appareil : ce secret ne sort jamais sans la clé physique et
//! son code PIN. Il chiffre la clé de données du coffre, comme le code PIN ou
//! Windows Hello. Plusieurs clés peuvent être enregistrées (une de secours).
//! Comme le code PIN, ce déverrouillage ne demande pas la 2FA du coffre : la clé
//! est elle-même un second facteur (objet + code PIN de la clé).

#![cfg_attr(not(windows), allow(dead_code, unused_imports, unused_variables))]

use crate::state::AppState;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use vault_core::crypto::{self, Key};

type R<T> = Result<T, String>;

pub const RP_ID: &str = "coffre-fort.local";

#[derive(Serialize, Deserialize, Clone)]
pub struct SecKey {
    pub name: String,
    pub credential_id: String,
    pub nonce: String,
    pub wrapped: String,
    pub created: i64,
}

#[derive(Serialize, Deserialize, Default)]
pub struct SecKeys {
    /// Sel donné à la clé pour obtenir le secret (32 octets, base64).
    pub salt: String,
    pub keys: Vec<SecKey>,
}

fn wrap_key(secret: &[u8]) -> Key {
    let mut h = Sha256::new();
    h.update(b"coffre-fort fido2 hmac-secret v1");
    h.update(secret);
    Key::from_slice(&h.finalize()).expect("32 octets")
}

impl SecKeys {
    pub fn new() -> Self {
        SecKeys { salt: B64.encode(crypto::random_bytes::<32>()), keys: Vec::new() }
    }

    pub fn salt_bytes(&self) -> R<Vec<u8>> {
        B64.decode(&self.salt).map_err(|e| e.to_string())
    }

    pub fn add(&mut self, name: &str, credential_id: &[u8], secret: &[u8], data_key: &Key) -> R<()> {
        let (nonce, wrapped) = crypto::encrypt(&wrap_key(secret), data_key.as_bytes(), credential_id).map_err(|e| e.to_string())?;
        let id = B64.encode(credential_id);
        self.keys.retain(|k| k.credential_id != id);
        self.keys.push(SecKey {
            name: name.trim().to_string(),
            credential_id: id,
            nonce: B64.encode(nonce),
            wrapped: B64.encode(wrapped),
            created: vault_core::now_ms(),
        });
        Ok(())
    }

    pub fn open(&self, credential_id: &[u8], secret: &[u8]) -> R<Key> {
        let id = B64.encode(credential_id);
        let k = self.keys.iter().find(|k| k.credential_id == id).ok_or("Cette clé de sécurité n'est pas enregistrée pour ce coffre")?;
        let nonce = B64.decode(&k.nonce).map_err(|e| e.to_string())?;
        let wrapped = B64.decode(&k.wrapped).map_err(|e| e.to_string())?;
        let raw = crypto::decrypt(&wrap_key(secret), &nonce, &wrapped, credential_id).map_err(|_| "Clé de sécurité refusée".to_string())?;
        Key::from_slice(&raw).ok_or_else(|| "Clé invalide".into())
    }

    pub fn credential_ids(&self) -> Vec<Vec<u8>> {
        self.keys.iter().filter_map(|k| B64.decode(&k.credential_id).ok()).collect()
    }
}

fn load(s: &crate::state::Inner) -> SecKeys {
    std::fs::read_to_string(s.seckey_path()).ok().and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default()
}

fn save(s: &crate::state::Inner, k: &SecKeys) -> R<()> {
    if k.keys.is_empty() {
        let _ = std::fs::remove_file(s.seckey_path());
        return Ok(());
    }
    std::fs::write(s.seckey_path(), serde_json::to_string_pretty(k).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct SecKeyStatus {
    pub available: bool,
    pub keys: Vec<SecKeyInfo>,
}

#[derive(Serialize)]
pub struct SecKeyInfo {
    pub name: String,
    pub id: String,
    pub created: i64,
}

#[cfg(windows)]
fn hwnd(app: &AppHandle) -> isize {
    use tauri::Manager;
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0)
}

#[tauri::command]
pub fn seckey_status(state: State<AppState>) -> SecKeyStatus {
    let k = load(&state.0);
    SecKeyStatus {
        available: imp::available(),
        keys: k.keys.iter().map(|x| SecKeyInfo { name: x.name.clone(), id: x.credential_id.clone(), created: x.created }).collect(),
    }
}

/// Enregistre une nouvelle clé : création d'un identifiant FIDO2 puis lecture du
/// secret (la clé est touchée deux fois).
#[tauri::command]
pub async fn seckey_add(app: AppHandle, state: State<'_, AppState>, name: String) -> R<()> {
    let s = state.0.clone();
    let data_key = s.with_vault(|v| Ok(B64.encode(v.data_key().as_bytes())))?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        let h = hwnd(&app);
        #[cfg(not(windows))]
        let h = { let _ = &app; 0isize };
        let mut keys = load(&s);
        if keys.salt.is_empty() {
            keys = SecKeys { keys: keys.keys, ..SecKeys::new() };
        }
        let salt = keys.salt_bytes()?;
        let cred = imp::make_credential(h, &crypto::random_bytes::<16>())?;
        let (used, secret) = imp::secret(h, &[cred.clone()], &salt)?;
        if used != cred {
            return Err("Ce n'est pas la clé qui vient d'être enregistrée".into());
        }
        let raw = B64.decode(data_key).map_err(|e| e.to_string())?;
        let key = Key::from_slice(&raw).ok_or("Clé invalide")?;
        let label = if name.trim().is_empty() { format!("Clé de sécurité {}", keys.keys.len() + 1) } else { name };
        keys.add(&label, &cred, &secret, &key)?;
        save(&s, &keys)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn seckey_remove(state: State<AppState>, id: String) -> R<()> {
    state.0.with_vault(|_| Ok(()))?;
    let mut k = load(&state.0);
    k.keys.retain(|x| x.credential_id != id);
    save(&state.0, &k)
}

#[tauri::command]
pub async fn unlock_seckey(app: AppHandle, state: State<'_, AppState>) -> R<()> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        let h = hwnd(&app);
        #[cfg(not(windows))]
        let h = { let _ = &app; 0isize };
        let keys = load(&s);
        if keys.keys.is_empty() {
            return Err("Aucune clé de sécurité enregistrée".into());
        }
        let (cred, secret) = imp::secret(h, &keys.credential_ids(), &keys.salt_bytes()?)?;
        let key = keys.open(&cred, &secret)?;
        s.unlock_data_key(&key)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(windows)]
mod imp {
    use super::{R, RP_ID};
    use windows_sys::core::PCWSTR;
    use windows_sys::Win32::Foundation::{BOOL, HWND};
    use windows_sys::Win32::Networking::WindowsWebServices::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn err(hr: i32) -> String {
        unsafe {
            let p = WebAuthNGetErrorName(hr);
            let name = if p.is_null() {
                String::new()
            } else {
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
            };
            match name.as_str() {
                "NotAllowedError" => "Opération annulée ou délai dépassé".into(),
                "InvalidStateError" => "Cette clé est déjà enregistrée".into(),
                "NotSupportedError" => "Cette clé ne gère pas l'extension hmac-secret (il faut une clé FIDO2, par exemple YubiKey 5)".into(),
                _ => format!("Clé de sécurité : erreur {name} ({hr:#x})"),
            }
        }
    }

    pub fn available() -> bool {
        unsafe { WebAuthNGetApiVersionNumber() >= WEBAUTHN_API_VERSION_4 }
    }

    fn client_data(kind: &str) -> String {
        let challenge = {
            use base64::Engine;
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(vault_core::crypto::random_bytes::<32>())
        };
        format!(r#"{{"type":"{kind}","challenge":"{challenge}","origin":"https://{RP_ID}","crossOrigin":false}}"#)
    }

    /// Crée un identifiant FIDO2 avec hmac-secret ; renvoie son identifiant.
    pub fn make_credential(hwnd: isize, user_id: &[u8]) -> R<Vec<u8>> {
        if !available() {
            return Err("Windows trop ancien pour les clés de sécurité (Windows 11 22H2 ou plus récent)".into());
        }
        let rp_id = wide(RP_ID);
        let rp_name = wide("Coffre-fort");
        let user_name = wide("coffre");
        let alg_type = WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY;
        let mut cd = client_data("webauthn.create").into_bytes();
        let sha = wide("SHA-256");
        let mut uid = user_id.to_vec();
        let mut hmac_on: BOOL = 1;
        let mut ext = WEBAUTHN_EXTENSION {
            pwszExtensionIdentifier: WEBAUTHN_EXTENSIONS_IDENTIFIER_HMAC_SECRET,
            cbExtension: std::mem::size_of::<BOOL>() as u32,
            pvExtension: &mut hmac_on as *mut BOOL as *mut _,
        };
        let mut param = WEBAUTHN_COSE_CREDENTIAL_PARAMETER {
            dwVersion: WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION,
            pwszCredentialType: alg_type,
            lAlg: WEBAUTHN_COSE_ALGORITHM_ECDSA_P256_WITH_SHA256,
        };
        unsafe {
            let rp = WEBAUTHN_RP_ENTITY_INFORMATION {
                dwVersion: WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
                pwszId: rp_id.as_ptr(),
                pwszName: rp_name.as_ptr(),
                pwszIcon: std::ptr::null(),
            };
            let user = WEBAUTHN_USER_ENTITY_INFORMATION {
                dwVersion: WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
                cbId: uid.len() as u32,
                pbId: uid.as_mut_ptr(),
                pwszName: user_name.as_ptr(),
                pwszIcon: std::ptr::null(),
                pwszDisplayName: rp_name.as_ptr(),
            };
            let params = WEBAUTHN_COSE_CREDENTIAL_PARAMETERS { cCredentialParameters: 1, pCredentialParameters: &mut param };
            let client = WEBAUTHN_CLIENT_DATA {
                dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
                cbClientDataJSON: cd.len() as u32,
                pbClientDataJSON: cd.as_mut_ptr(),
                pwszHashAlgId: sha.as_ptr(),
            };
            let mut opts: WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS = std::mem::zeroed();
            opts.dwVersion = WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS_VERSION_4;
            opts.dwTimeoutMilliseconds = 60_000;
            opts.Extensions = WEBAUTHN_EXTENSIONS { cExtensions: 1, pExtensions: &mut ext };
            opts.dwAuthenticatorAttachment = WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM;
            opts.dwUserVerificationRequirement = WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED;
            opts.dwAttestationConveyancePreference = WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE;
            let mut out: *mut WEBAUTHN_CREDENTIAL_ATTESTATION = std::ptr::null_mut();
            let hr = WebAuthNAuthenticatorMakeCredential(hwnd as HWND, &rp, &user, &params, &client, &opts, &mut out);
            if hr != 0 || out.is_null() {
                return Err(err(hr));
            }
            let a = &*out;
            let id = std::slice::from_raw_parts(a.pbCredentialId, a.cbCredentialId as usize).to_vec();
            WebAuthNFreeCredentialAttestation(out);
            Ok(id)
        }
    }

    /// Demande le secret hmac-secret à l'une des clés autorisées.
    /// Renvoie (identifiant de la clé utilisée, secret de 32 octets).
    pub fn secret(hwnd: isize, allow: &[Vec<u8>], salt: &[u8]) -> R<(Vec<u8>, Vec<u8>)> {
        if !available() {
            return Err("Windows trop ancien pour les clés de sécurité (Windows 11 22H2 ou plus récent)".into());
        }
        let rp_id = wide(RP_ID);
        let sha = wide("SHA-256");
        let mut cd = client_data("webauthn.get").into_bytes();
        let mut ids: Vec<Vec<u8>> = allow.to_vec();
        let mut creds: Vec<WEBAUTHN_CREDENTIAL> = ids
            .iter_mut()
            .map(|id| WEBAUTHN_CREDENTIAL {
                dwVersion: WEBAUTHN_CREDENTIAL_CURRENT_VERSION,
                cbId: id.len() as u32,
                pbId: id.as_mut_ptr(),
                pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY as PCWSTR,
            })
            .collect();
        let mut salt_buf = salt.to_vec();
        let mut global = WEBAUTHN_HMAC_SECRET_SALT { cbFirst: salt_buf.len() as u32, pbFirst: salt_buf.as_mut_ptr(), cbSecond: 0, pbSecond: std::ptr::null_mut() };
        let mut values = WEBAUTHN_HMAC_SECRET_SALT_VALUES { pGlobalHmacSalt: &mut global, cCredWithHmacSecretSaltList: 0, pCredWithHmacSecretSaltList: std::ptr::null_mut() };
        unsafe {
            let client = WEBAUTHN_CLIENT_DATA {
                dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
                cbClientDataJSON: cd.len() as u32,
                pbClientDataJSON: cd.as_mut_ptr(),
                pwszHashAlgId: sha.as_ptr(),
            };
            let mut opts: WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS = std::mem::zeroed();
            opts.dwVersion = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_6;
            opts.dwTimeoutMilliseconds = 60_000;
            opts.CredentialList = WEBAUTHN_CREDENTIALS { cCredentials: creds.len() as u32, pCredentials: creds.as_mut_ptr() };
            opts.dwAuthenticatorAttachment = WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM;
            opts.dwUserVerificationRequirement = WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED;
            opts.pHmacSecretSaltValues = &mut values;
            let mut out: *mut WEBAUTHN_ASSERTION = std::ptr::null_mut();
            let hr = WebAuthNAuthenticatorGetAssertion(hwnd as HWND, rp_id.as_ptr(), &client, &opts, &mut out);
            if hr != 0 || out.is_null() {
                return Err(err(hr));
            }
            let a = &*out;
            let id = std::slice::from_raw_parts(a.Credential.pbId, a.Credential.cbId as usize).to_vec();
            let res = if a.dwVersion >= WEBAUTHN_ASSERTION_VERSION_3 && !a.pHmacSecret.is_null() && (*a.pHmacSecret).cbFirst == 32 {
                let h = &*a.pHmacSecret;
                Ok((id, std::slice::from_raw_parts(h.pbFirst, 32).to_vec()))
            } else {
                Err("La clé n'a pas renvoyé de secret : elle ne gère pas hmac-secret".to_string())
            };
            WebAuthNFreeAssertion(out);
            res
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::R;
    pub fn available() -> bool {
        false
    }
    pub fn make_credential(_hwnd: isize, _user_id: &[u8]) -> R<Vec<u8>> {
        Err("Clés de sécurité disponibles seulement sur Windows".into())
    }
    pub fn secret(_hwnd: isize, _allow: &[Vec<u8>], _salt: &[u8]) -> R<(Vec<u8>, Vec<u8>)> {
        Err("Clés de sécurité disponibles seulement sur Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_open() {
        let mut k = SecKeys::new();
        let data = Key::from_slice(&[9u8; 32]).unwrap();
        k.add("YubiKey", b"cred-1", &[1u8; 32], &data).unwrap();
        k.add("Secours", b"cred-2", &[2u8; 32], &data).unwrap();
        assert_eq!(k.open(b"cred-2", &[2u8; 32]).unwrap().as_bytes(), data.as_bytes());
        assert!(k.open(b"cred-1", &[2u8; 32]).is_err(), "mauvais secret");
        assert!(k.open(b"cred-3", &[1u8; 32]).is_err(), "clé inconnue");
        assert_eq!(k.credential_ids().len(), 2);
    }
}
