//! Synchronisation via un dépôt GitHub privé (API « Contents »).
//!
//! Seul le fichier chiffré transite : GitHub ne voit jamais les mots de passe.
//! Le champ `sha` de l'API sert de verrou optimiste : si un autre appareil a
//! poussé entre-temps, on retélécharge, on refusionne et on réessaie.

use crate::state::AppState;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;
use vault_core::merge::{merge, MergeStats};
use vault_core::model::SyncSettings;
use vault_core::{now_ms, EncryptedVault};

type R<T> = Result<T, String>;

const API: &str = "https://api.github.com";

pub(crate) fn client() -> R<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("coffre-fort-sync")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

pub(crate) fn check_repo(repo: &str) -> R<()> {
    let ok = repo.split('/').count() == 2
        && repo.split('/').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)));
    if ok { Ok(()) } else { Err("Dépôt attendu au format « propriétaire/nom »".into()) }
}

fn contents_url(cfg: &SyncSettings) -> String {
    let path: String = cfg
        .path
        .trim_matches('/')
        .split('/')
        .map(|seg| url_escape(seg))
        .collect::<Vec<_>>()
        .join("/");
    format!("{API}/repos/{}/contents/{path}", cfg.repo)
}

pub(crate) fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn http_err(status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        401 => "Jeton GitHub refusé ou expiré".into(),
        403 => "Le jeton n'a pas le droit d'écrire dans ce dépôt (permission « Contents » requise)".into(),
        404 => "Dépôt introuvable ou inaccessible avec ce jeton".into(),
        s => format!("Erreur GitHub ({s})"),
    }
}

#[derive(Deserialize)]
struct ContentResp {
    sha: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    size: u64,
}

/// Télécharge le coffre distant : None s'il n'existe pas encore.
pub(crate) async fn fetch(c: &reqwest::Client, cfg: &SyncSettings) -> R<Option<(EncryptedVault, String)>> {
    let url = contents_url(cfg);
    let r = c
        .get(&url)
        .bearer_auth(&cfg.token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| format!("Réseau : {e}"))?;
    if r.status().as_u16() == 404 {
        // Distinguer « fichier absent » de « dépôt inaccessible ».
        let repo = c
            .get(format!("{API}/repos/{}", cfg.repo))
            .bearer_auth(&cfg.token)
            .send()
            .await
            .map_err(|e| format!("Réseau : {e}"))?;
        return if repo.status().is_success() { Ok(None) } else { Err(http_err(repo.status())) };
    }
    if !r.status().is_success() {
        return Err(http_err(r.status()));
    }
    let body: ContentResp = r.json().await.map_err(|e| e.to_string())?;
    let text = if body.content.is_empty() && body.size > 0 {
        // Fichiers > 1 Mo : il faut demander le contenu brut.
        c.get(&url)
            .bearer_auth(&cfg.token)
            .header("Accept", "application/vnd.github.raw+json")
            .send()
            .await
            .map_err(|e| e.to_string())?
            .text()
            .await
            .map_err(|e| e.to_string())?
    } else {
        let clean: String = body.content.chars().filter(|c| !c.is_whitespace()).collect();
        String::from_utf8(B64.decode(clean).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?
    };
    let enc = EncryptedVault::from_json(&text).map_err(|e| e.to_string())?;
    Ok(Some((enc, body.sha)))
}

/// Envoie le coffre ; Ok(false) si le sha ne correspond plus (conflit).
async fn push(c: &reqwest::Client, cfg: &SyncSettings, enc: &EncryptedVault, sha: Option<&str>) -> R<bool> {
    #[derive(Serialize)]
    struct Body<'a> {
        message: String,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sha: Option<&'a str>,
    }
    let body = Body {
        message: format!("Synchro du coffre ({})", now_ms()),
        content: B64.encode(enc.to_json().map_err(|e| e.to_string())?),
        sha,
    };
    let r = c
        .put(contents_url(cfg))
        .bearer_auth(&cfg.token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Réseau : {e}"))?;
    match r.status().as_u16() {
        200 | 201 => Ok(true),
        409 | 422 => Ok(false),
        _ => Err(http_err(r.status())),
    }
}

#[derive(Serialize, Default)]
pub struct SyncResult {
    pub stats: MergeStats,
    pub uploaded: bool,
    pub created_remote: bool,
    pub password_changed: bool,
}

async fn sync_inner(state: &AppState, password: Option<String>) -> R<SyncResult> {
    let s = state.0.clone();
    let cfg = s.with_vault(|v| v.data.settings.sync.clone().ok_or_else(|| "Synchro non configurée".to_string()))?;
    let c = client()?;
    let mut result = SyncResult::default();
    for _ in 0..4 {
        let remote = fetch(&c, &cfg).await?;
        // Fusion + chiffrement sous le verrou, sans attendre le réseau.
        let (enc, sha) = {
            let mut g = s.vault.lock().unwrap();
            let v = g.as_mut().ok_or("Coffre verrouillé")?;
            let sha = match &remote {
                Some((renc, sha)) => {
                    let ident = s.member_identity.lock().unwrap().clone();
                    let rdata = v.absorb(renc, password.as_deref(), ident.as_ref()).map_err(|_| {
                        "Le coffre en ligne utilise un autre mot de passe maître : saisis-le pour fusionner".to_string()
                    })?;
                    result.stats = merge(&mut v.data, &rdata);
                    // Mot de passe changé sur un autre appareil : on reprend ses enveloppes.
                    result.password_changed = v.adopt_keys_from(renc);
                    Some(sha.clone())
                }
                None => {
                    result.created_remote = true;
                    None
                }
            };
            if let Some(sc) = v.data.settings.sync.as_mut() {
                sc.last_sync = now_ms();
            }
            let enc = v.seal().map_err(|e| e.to_string())?;
            s.write_file(&enc)?;
            (enc, sha)
        };
        if push(&c, &cfg, &enc, sha.as_deref()).await? {
            result.uploaded = true;
            return Ok(result);
        }
    }
    Err("Conflit de synchro répété, réessaie dans un instant".into())
}

#[tauri::command]
pub async fn sync_now(state: State<'_, AppState>, password: Option<String>) -> R<SyncResult> {
    sync_inner(&state, password).await
}

#[tauri::command]
pub async fn sync_configure(state: State<'_, AppState>, repo: String, path: String, token: String) -> R<SyncResult> {
    let repo = repo.trim().trim_start_matches("https://github.com/").trim_end_matches(".git").trim_matches('/').to_string();
    check_repo(&repo)?;
    let path = if path.trim().is_empty() { "coffre.cfv".to_string() } else { path.trim().to_string() };
    let cfg = SyncSettings { repo, path, token: token.trim().to_string(), last_sync: 0 };
    // Vérifie l'accès avant d'enregistrer.
    fetch(&client()?, &cfg).await?;
    state.0.mutate(|v| {
        v.data.settings.sync = Some(cfg);
        Ok(())
    })?;
    sync_inner(&state, None).await
}

#[tauri::command]
pub fn sync_disable(state: State<AppState>) -> R<()> {
    state.0.mutate(|v| {
        v.data.settings.sync = None;
        Ok(())
    })
}

/// Deuxième appareil : récupère le coffre depuis GitHub et le déverrouille.
#[tauri::command]
pub async fn sync_restore(
    state: State<'_, AppState>,
    repo: String,
    path: String,
    token: String,
    password: String,
    totp_code: Option<String>,
) -> R<()> {
    let s = state.0.clone();
    if s.read_file()?.is_some() {
        return Err("Un coffre existe déjà sur cet appareil".into());
    }
    let repo = repo.trim().trim_start_matches("https://github.com/").trim_end_matches(".git").trim_matches('/').to_string();
    check_repo(&repo)?;
    let path = if path.trim().is_empty() { "coffre.cfv".to_string() } else { path.trim().to_string() };
    let cfg = SyncSettings { repo, path, token: token.trim().to_string(), last_sync: now_ms() };
    let (enc, _) = fetch(&client()?, &cfg).await?.ok_or("Aucun coffre trouvé dans ce dépôt")?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut v = enc.unlock(&password).map_err(|e| e.to_string())?;
        v.verify_totp(totp_code.as_deref()).map_err(|e| e.to_string())?;
        v.data.settings.sync = Some(cfg);
        let sealed = v.seal().map_err(|e| e.to_string())?;
        s.write_file(&sealed)?;
        *s.vault.lock().unwrap() = Some(v);
        s.touch();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// QR code de transfert vers un autre appareil : dépôt, fichier et jeton.
/// Le mot de passe maître n'y figure pas.
#[tauri::command]
pub fn sync_transfer_qr(state: State<AppState>) -> R<String> {
    let cfg = state.0.with_vault(|v| v.data.settings.sync.clone().ok_or_else(|| "Active d'abord la synchro".to_string()))?;
    let payload = serde_json::json!({"t": "coffre-fort-sync", "repo": cfg.repo, "path": cfg.path, "token": cfg.token});
    crate::commands::qr_svg(&payload.to_string())
}

/// Restaure un coffre depuis un fichier de sauvegarde (.cfv) sur un appareil sans coffre.
#[tauri::command]
pub async fn restore_file(state: State<'_, AppState>, content: String, password: String, totp_code: Option<String>) -> R<()> {
    let s = state.0.clone();
    if s.read_file()?.is_some() {
        return Err("Un coffre existe déjà ici : crée d'abord un nouveau coffre vide dans la liste des coffres".into());
    }
    let enc = vault_core::EncryptedVault::from_json(&content).map_err(|_| "Ce fichier n'est pas une sauvegarde de Coffre-fort".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut v = enc.unlock(&password).map_err(|e| e.to_string())?;
        v.verify_totp(totp_code.as_deref()).map_err(|e| e.to_string())?;
        let sealed = v.seal().map_err(|e| e.to_string())?;
        s.write_file(&sealed)?;
        *s.vault.lock().unwrap() = Some(v);
        s.touch();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
