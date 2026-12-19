//! Déverrouillage par Windows Hello (PC) ou par empreinte / visage (Android).
//!
//! - Windows : la clé de données est chiffrée par DPAPI (liée au compte Windows) et
//!   n'est déchiffrée qu'après une vérification Windows Hello.
//! - Android : la clé est chiffrée par une clé du Keystore qui exige l'empreinte
//!   à chaque utilisation (plugin biometric de Tauri).
//! Comme le code PIN, ce déverrouillage ne demande pas la 2FA du coffre.

#![cfg_attr(not(any(windows, target_os = "android")), allow(unreachable_code, unused_variables, unused_assignments))]

use crate::state::AppState;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use vault_core::crypto::Key;

#[derive(Serialize, Deserialize)]
struct BioBlob {
    kind: String,
    data: String,
}

#[derive(Serialize)]
pub struct BioStatus {
    pub available: bool,
    pub enabled: bool,
    pub label: String,
}

fn label() -> String {
    if cfg!(windows) { "Windows Hello".into() } else { "empreinte digitale".into() }
}

#[cfg(windows)]
fn hwnd(app: &AppHandle) -> isize {
    use tauri::Manager;
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0)
}

#[cfg(target_os = "android")]
fn android_cipher(app: &AppHandle, encrypt: Option<String>, decrypt: Option<String>) -> Result<String, String> {
    use tauri_plugin_biometric::{AuthOptions, BiometricExt};
    let opts = AuthOptions {
        allow_device_credential: false,
        cancel_title: Some("Annuler".into()),
        title: Some("Coffre-fort".into()),
        subtitle: Some("Déverrouiller le coffre".into()),
        data_to_encrypt: encrypt,
        data_to_decrypt: decrypt,
        ..Default::default()
    };
    app.biometric()
        .biometric_cipher("Déverrouiller Coffre-fort".into(), opts)
        .map(|r| r.data)
        .map_err(|e| format!("Empreinte refusée ou indisponible : {e}"))
}

fn available(_app: &AppHandle) -> bool {
    #[cfg(windows)]
    {
        return crate::winsys::hello_available();
    }
    #[cfg(target_os = "android")]
    {
        use tauri_plugin_biometric::BiometricExt;
        return _app.biometric().status().map(|s| s.is_available).unwrap_or(false);
    }
    #[allow(unreachable_code)]
    false
}

#[tauri::command]
pub async fn bio_status(app: AppHandle, state: State<'_, AppState>) -> Result<BioStatus, String> {
    let enabled = state.0.bio_path().exists();
    let a = app.clone();
    let available = tauri::async_runtime::spawn_blocking(move || available(&a)).await.unwrap_or(false);
    Ok(BioStatus { available, enabled, label: label() })
}

#[tauri::command]
pub async fn bio_enable(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let s = state.0.clone();
    let key = s.with_vault(|v| Ok(B64.encode(v.data_key().as_bytes())))?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        let blob = {
            if !crate::winsys::hello_verify(hwnd(&app), "Activer le déverrouillage de Coffre-fort par Windows Hello")? {
                return Err("Vérification Windows Hello annulée".to_string());
            }
            BioBlob { kind: "hello".into(), data: B64.encode(crate::winsys::protect(key.as_bytes())?) }
        };
        #[cfg(target_os = "android")]
        let blob = BioBlob { kind: "android".into(), data: android_cipher(&app, Some(key.clone()), None)? };
        #[cfg(not(any(windows, target_os = "android")))]
        let blob: BioBlob = {
            let _ = (&app, &key);
            return Err("Non disponible sur ce système".into());
        };
        std::fs::write(s.bio_path(), serde_json::to_string(&blob).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn bio_disable(state: State<AppState>) -> Result<(), String> {
    let _ = std::fs::remove_file(state.0.bio_path());
    Ok(())
}

#[tauri::command]
pub async fn unlock_bio(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let raw = std::fs::read_to_string(s.bio_path()).map_err(|_| "Déverrouillage biométrique non activé".to_string())?;
        let blob: BioBlob = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let key_b64: String = match blob.kind.as_str() {
            #[cfg(windows)]
            "hello" => {
                if !crate::winsys::hello_verify(hwnd(&app), "Déverrouiller Coffre-fort")? {
                    return Err("Vérification Windows Hello annulée".into());
                }
                let raw = B64.decode(&blob.data).map_err(|e| e.to_string())?;
                String::from_utf8(crate::winsys::unprotect(&raw)?).map_err(|e| e.to_string())?
            }
            #[cfg(target_os = "android")]
            "android" => android_cipher(&app, None, Some(blob.data.clone()))?,
            _ => {
                let _ = &app;
                return Err("Déverrouillage biométrique non disponible ici".into());
            }
        };
        let bytes = B64.decode(key_b64.trim()).map_err(|e| e.to_string())?;
        let key = Key::from_slice(&bytes).ok_or("Clé invalide")?;
        let enc = s.read_file()?.ok_or("Aucun coffre")?;
        let v = match enc.unlock_with_data_key(&key) {
            Ok(v) => v,
            Err(_) => {
                // Mot de passe changé depuis : la clé enregistrée n'est plus valable.
                let _ = std::fs::remove_file(s.bio_path());
                return Err("Le coffre a changé : déverrouille avec ton mot de passe puis réactive l'option".into());
            }
        };
        *s.vault.lock().unwrap() = Some(v);
        s.touch();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
