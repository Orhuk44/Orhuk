//! 3.0 : identité personnelle, coffres partagés par membres et accès d'urgence
//! avec délai (GitHub Actions).
//!
//! - Chaque personne a une identité (X25519 + ML-KEM-768) rangée dans son coffre
//!   personnel ; elle donne son « code de partage » aux autres.
//! - Un coffre partagé chiffre sa clé de données pour chaque membre : chacun
//!   l'ouvre avec sa propre identité, sans mot de passe commun.
//! - L'accès d'urgence avec délai confie à GitHub Actions (secret du dépôt de
//!   synchro) un texte chiffré pour le proche ; le workflow ne le publie dans la
//!   demande du proche qu'après N jours sans refus (fermeture de la demande).

use crate::state::AppState;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;
use vault_core::model::SyncSettings;
use vault_core::pki::{Identity, PublicIdentity};

type R<T> = Result<T, String>;
const API: &str = "https://api.github.com";
pub const REQUEST_TITLE: &str = "Demande d'accès d'urgence";
const CONFIG_PATH: &str = ".coffre-urgence.json";
const WORKFLOW_PATH: &str = ".github/workflows/coffre-urgence.yml";

#[derive(Serialize)]
pub struct IdentityInfo {
    pub code: String,
    pub fingerprint: String,
}

/// Identité personnelle du coffre ouvert (créée à la première demande).
#[tauri::command]
pub fn identity_info(state: State<AppState>) -> R<IdentityInfo> {
    state.0.mutate(|v| {
        if v.data.settings.identity.is_none() {
            v.data.settings.identity = Some(Identity::generate());
            v.data.settings_modified = vault_core::now_ms();
        }
        let p = v.data.settings.identity.as_ref().unwrap().public().map_err(|e| e.to_string())?;
        Ok(IdentityInfo { code: p.code(), fingerprint: p.fingerprint() })
    })
}

/// Empreinte d'un code de partage collé (à comparer avec la personne).
#[tauri::command]
pub fn identity_fingerprint(code: String) -> R<String> {
    PublicIdentity::from_code(&code).map(|p| p.fingerprint()).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct MemberInfo {
    pub name: String,
    pub fingerprint: String,
    pub added: i64,
}

#[derive(Serialize)]
pub struct DelayedInfo {
    pub name: String,
    pub login: String,
    pub fingerprint: String,
    pub days: u32,
    pub added: i64,
}

#[derive(Serialize)]
pub struct SharingStatus {
    pub members: Vec<MemberInfo>,
    pub delayed: Vec<DelayedInfo>,
    pub has_password: bool,
    pub opened_with_identity: bool,
}

#[tauri::command]
pub fn sharing_status(state: State<AppState>) -> R<SharingStatus> {
    let opened = state.0.member_identity.lock().unwrap().is_some();
    state.0.with_vault(|v| {
        let h = v.header();
        Ok(SharingStatus {
            members: v.verified_members().into_iter().map(|m| MemberInfo { name: m.name, fingerprint: m.fingerprint, added: m.added }).collect(),
            delayed: h
                .delayed()
                .into_iter()
                .map(|d| DelayedInfo { name: d.name, login: d.login, fingerprint: d.fingerprint, days: d.days, added: d.added })
                .collect(),
            has_password: h.keys.iter().any(|k| k.kind == "password"),
            opened_with_identity: opened,
        })
    })
}

#[tauri::command]
pub fn member_add(state: State<AppState>, name: String, code: String) -> R<String> {
    if name.trim().is_empty() {
        return Err("Donne un nom à ce membre".into());
    }
    state.0.mutate(|v| v.add_member(&name, &code).map_err(|e| e.to_string()))
}

#[tauri::command]
pub async fn member_remove(state: State<'_, AppState>, fingerprint: String, password: Option<String>) -> R<()> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        s.mutate(|v| v.remove_member(&fingerprint, password.as_deref().filter(|p| !p.is_empty())).map_err(|e| e.to_string()))?;
        // Les déverrouillages propres à l'appareil protégeaient l'ancienne clé.
        let _ = std::fs::remove_file(s.pin_path());
        let _ = std::fs::remove_file(s.bio_path());
        let _ = std::fs::remove_file(s.seckey_path());
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ouvre un autre coffre (partagé) avec l'identité du coffre actuellement ouvert.
#[tauri::command]
pub fn vault_open_with_identity(state: State<AppState>, id: String) -> R<()> {
    let s = &state.0;
    let ident = s.with_vault(|v| v.data.settings.identity.clone().ok_or_else(|| "Ce coffre n'a pas d'identité personnelle".to_string()))?;
    s.select(&id)?;
    let enc = s.read_file()?.ok_or("Ce coffre n'existe pas encore sur cet appareil")?;
    let v = enc.unlock_with_identity(&ident).map_err(|e| e.to_string())?;
    *s.vault.lock().unwrap() = Some(v);
    *s.member_identity.lock().unwrap() = Some(ident);
    s.touch();
    Ok(())
}

/// Rejoint un coffre partagé depuis son dépôt GitHub, avec sa clé personnelle
/// (le coffre personnel doit être ouvert). Le coffre est ajouté à la liste.
#[tauri::command]
pub async fn shared_join(state: State<'_, AppState>, repo: String, path: String, token: String, name: String) -> R<()> {
    let s = state.0.clone();
    let ident = s.with_vault(|v| v.data.settings.identity.clone().ok_or_else(|| "Ouvre d'abord ton coffre personnel et affiche ton code de partage".to_string()))?;
    let repo = repo.trim().trim_start_matches("https://github.com/").trim_end_matches(".git").trim_matches('/').to_string();
    crate::sync::check_repo(&repo)?;
    let path = if path.trim().is_empty() { "coffre.cfv".to_string() } else { path.trim().to_string() };
    let cfg = SyncSettings { repo, path, token: token.trim().to_string(), last_sync: vault_core::now_ms() };
    let (enc, _) = crate::sync::fetch(&crate::sync::client()?, &cfg).await?.ok_or("Aucun coffre trouvé dans ce dépôt")?;
    let mut v = enc.unlock_with_identity(&ident).map_err(|e| e.to_string())?;
    v.data.settings.sync = Some(cfg.clone());
    let label = if name.trim().is_empty() { "Coffre partagé".to_string() } else { name.trim().to_string() };
    let mut idx = s.index();
    let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
    idx.vaults.push(crate::state::VaultRef { id: id.clone(), name: label, sync_repo: cfg.repo.clone(), sync_path: cfg.path.clone() });
    s.save_index(&idx)?;
    s.select(&id)?;
    let sealed = v.seal().map_err(|e| e.to_string())?;
    s.write_file(&sealed)?;
    *s.vault.lock().unwrap() = Some(v);
    *s.member_identity.lock().unwrap() = Some(ident);
    s.touch();
    Ok(())
}

// --- Accès d'urgence avec délai -------------------------------------------

fn sync_cfg(state: &AppState) -> R<SyncSettings> {
    state.0.with_vault(|v| {
        v.data
            .settings
            .sync
            .clone()
            .ok_or_else(|| "Active d'abord la synchro GitHub de ce coffre : l'accès avec délai utilise son dépôt privé".to_string())
    })
}

fn secret_name(login: &str) -> String {
    let l: String = login.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    format!("URGENCE_{l}")
}

fn gh_err(what: &str, status: u16, body: &str) -> String {
    let hint = match status {
        401 => "jeton refusé ou expiré".to_string(),
        403 | 404 => "le jeton de synchro n'a pas ce droit : dans GitHub › Settings › Developer settings › Fine-grained tokens, ajoute à « Coffre-fort synchro » les permissions Secrets (lecture/écriture), Workflows (lecture/écriture) et Issues (lecture)".to_string(),
        _ => format!("erreur {status}"),
    };
    let msg = serde_json::from_str::<Value>(body).ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_default();
    format!("{what} : {hint}{}", if msg.is_empty() { String::new() } else { format!(" ({msg})") })
}

async fn gh(c: &reqwest::Client, cfg: &SyncSettings, method: reqwest::Method, path: &str, body: Option<Value>) -> R<(u16, String)> {
    let mut r = c
        .request(method, format!("{API}/repos/{}{path}", cfg.repo))
        .bearer_auth(&cfg.token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(b) = body {
        r = r.json(&b);
    }
    let resp = r.send().await.map_err(|e| format!("Réseau : {e}"))?;
    let st = resp.status().as_u16();
    Ok((st, resp.text().await.unwrap_or_default()))
}

/// Chiffrement « sealed box » de libsodium, exigé par l'API des secrets GitHub.
fn seal_for_github(public_key_b64: &str, value: &[u8]) -> R<String> {
    let pk: [u8; 32] = B64.decode(public_key_b64).ok().and_then(|b| b.try_into().ok()).ok_or("Clé publique GitHub invalide")?;
    let pk = crypto_box::PublicKey::from(pk);
    let sealed = pk.seal(&mut crypto_box::aead::OsRng, value).map_err(|_| "Chiffrement du secret impossible".to_string())?;
    Ok(B64.encode(sealed))
}

async fn put_file(c: &reqwest::Client, cfg: &SyncSettings, path: &str, content: &str, message: &str) -> R<()> {
    let url_path = path.split('/').map(crate::sync::url_escape).collect::<Vec<_>>().join("/");
    let (st, body) = gh(c, cfg, reqwest::Method::GET, &format!("/contents/{url_path}"), None).await?;
    let sha = if st == 200 { serde_json::from_str::<Value>(&body).ok().and_then(|v| v["sha"].as_str().map(String::from)) } else { None };
    let mut b = json!({"message": message, "content": B64.encode(content)});
    if let Some(sha) = sha {
        b["sha"] = json!(sha);
    }
    let (st, body) = gh(c, cfg, reqwest::Method::PUT, &format!("/contents/{url_path}"), Some(b)).await?;
    if st == 200 || st == 201 {
        Ok(())
    } else {
        Err(gh_err(&format!("Écriture de {path}"), st, &body))
    }
}

fn config_json(delayed: &[vault_core::vault::Delayed]) -> String {
    let contacts: serde_json::Map<String, Value> =
        delayed.iter().map(|d| (d.login.to_lowercase(), json!({"name": d.name, "days": d.days, "secret": secret_name(&d.login)}))).collect();
    serde_json::to_string_pretty(&json!({"title": REQUEST_TITLE, "contacts": contacts})).unwrap()
}

#[tauri::command]
pub async fn delayed_add(state: State<'_, AppState>, name: String, login: String, code: String, days: u32) -> R<String> {
    let login = login.trim().trim_start_matches('@').to_string();
    if login.is_empty() || !login.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Nom de compte GitHub du proche invalide".into());
    }
    if !(1..=90).contains(&days) {
        return Err("Délai entre 1 et 90 jours".into());
    }
    let cfg = sync_cfg(&state)?;
    let c = crate::sync::client()?;
    // Clé publique des secrets du dépôt (vérifie aussi les droits du jeton).
    let (st, body) = gh(&c, &cfg, reqwest::Method::GET, "/actions/secrets/public-key", None).await?;
    if st != 200 {
        return Err(gh_err("Lecture de la clé des secrets", st, &body));
    }
    let pk: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let (key_id, key) = (pk["key_id"].as_str().unwrap_or("").to_string(), pk["key"].as_str().unwrap_or("").to_string());

    let (released, fp, delayed) = state.0.mutate(|v| {
        let released = v.add_delayed(&name, &login, &code, days).map_err(|e| e.to_string())?;
        let fp = PublicIdentity::from_code(&code).map(|p| p.fingerprint()).map_err(|e| e.to_string())?;
        Ok((released, fp, v.header().delayed()))
    })?;
    let undo = |msg: String| {
        let _ = state.0.mutate(|v| {
            v.remove_delayed(&fp);
            Ok(())
        });
        Err(msg)
    };
    let enc = match seal_for_github(&key, released.as_bytes()) {
        Ok(e) => e,
        Err(m) => return undo(m),
    };
    let (st, body) = gh(&c, &cfg, reqwest::Method::PUT, &format!("/actions/secrets/{}", secret_name(&login)), Some(json!({"encrypted_value": enc, "key_id": key_id}))).await?;
    if st != 201 && st != 204 {
        return undo(gh_err("Enregistrement du secret", st, &body));
    }
    if let Err(m) = put_file(&c, &cfg, CONFIG_PATH, &config_json(&delayed), "Coffre-fort : accès d'urgence").await {
        return undo(m);
    }
    if let Err(m) = put_file(&c, &cfg, WORKFLOW_PATH, WORKFLOW, "Coffre-fort : workflow d'accès d'urgence").await {
        return undo(m);
    }
    Ok(format!("https://github.com/{}/settings/access", cfg.repo))
}

#[tauri::command]
pub async fn delayed_remove(state: State<'_, AppState>, fingerprint: String) -> R<()> {
    let cfg = sync_cfg(&state)?;
    let (login, delayed) = state.0.mutate(|v| {
        let login = v.header().delayed().into_iter().find(|d| d.fingerprint == fingerprint).map(|d| d.login).ok_or("Accès inconnu")?;
        v.remove_delayed(&fingerprint);
        Ok((login, v.header().delayed()))
    })?;
    let c = crate::sync::client()?;
    let (st, body) = gh(&c, &cfg, reqwest::Method::DELETE, &format!("/actions/secrets/{}", secret_name(&login)), None).await?;
    if st != 204 && st != 404 {
        return Err(gh_err("Suppression du secret (l'accès est déjà retiré du coffre)", st, &body));
    }
    put_file(&c, &cfg, CONFIG_PATH, &config_json(&delayed), "Coffre-fort : accès d'urgence retiré").await
}

#[derive(Serialize)]
pub struct DelayedRequest {
    pub login: String,
    pub url: String,
    pub created: String,
}

/// Demandes d'accès d'urgence ouvertes (pour prévenir le propriétaire).
#[tauri::command]
pub async fn delayed_requests(state: State<'_, AppState>) -> R<Vec<DelayedRequest>> {
    let (cfg, any) = state.0.with_vault(|v| Ok((v.data.settings.sync.clone(), !v.header().delayed().is_empty())))?;
    let (Some(cfg), true) = (cfg, any) else {
        return Ok(vec![]);
    };
    let c = crate::sync::client()?;
    let (st, body) = gh(&c, &cfg, reqwest::Method::GET, "/issues?state=open&per_page=50", None).await?;
    if st != 200 {
        return Err(gh_err("Lecture des demandes", st, &body));
    }
    let list: Vec<Value> = serde_json::from_str(&body).unwrap_or_default();
    Ok(list
        .into_iter()
        .filter(|i| i["title"].as_str().is_some_and(|t| t.starts_with(REQUEST_TITLE)) && i["pull_request"].is_null())
        .map(|i| DelayedRequest {
            login: i["user"]["login"].as_str().unwrap_or("").into(),
            url: i["html_url"].as_str().unwrap_or("").into(),
            created: i["created_at"].as_str().unwrap_or("").into(),
        })
        .collect())
}

/// Côté proche : ouvre la copie du coffre avec le texte publié après le délai,
/// et l'enregistre comme nouveau coffre protégé par un mot de passe choisi.
#[tauri::command]
pub async fn delayed_open(state: State<'_, AppState>, content: String, released: String, name: String, new_password: String) -> R<()> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ident = s.with_vault(|v| v.data.settings.identity.clone().ok_or_else(|| "Ouvre d'abord ton coffre personnel (celui de ton code de partage)".to_string()))?;
        let enc = vault_core::EncryptedVault::from_json(&content).map_err(|e| e.to_string())?;
        let mut v = enc.unlock_with_delayed(&ident, &released).map_err(|e| e.to_string())?;
        v.change_password(&new_password).map_err(|e| e.to_string())?;
        v.data.settings.sync = None;
        let label = if name.trim().is_empty() { "Accès d'urgence".to_string() } else { name.trim().to_string() };
        let mut idx = s.index();
        let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        idx.vaults.push(crate::state::VaultRef { id: id.clone(), name: label, ..Default::default() });
        s.save_index(&idx)?;
        s.select(&id)?;
        let sealed = v.seal().map_err(|e| e.to_string())?;
        s.write_file(&sealed)?;
        *s.vault.lock().unwrap() = Some(v);
        s.touch();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Workflow installé dans le dépôt de synchro (privé). Le proche, invité en
/// lecture seule, ouvre une demande ; sans fermeture par le propriétaire avant
/// le délai, le texte de déblocage (chiffré pour le proche seul) y est publié.
pub const WORKFLOW: &str = r#"# Installé par Coffre-fort (accès d'urgence avec délai). Ne pas modifier.
name: Accès d'urgence Coffre-fort
on:
  issues:
    types: [opened]
  schedule:
    - cron: "17 6 * * *"
  workflow_dispatch:
permissions:
  issues: write
  contents: read
concurrency: coffre-urgence
jobs:
  urgence:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          sparse-checkout: .coffre-urgence.json
          sparse-checkout-cone-mode: false
      - uses: actions/github-script@v7
        env:
          COFFRE_SECRETS: ${{ toJSON(secrets) }}
        with:
          script: |
            const fs = require("fs");
            const cfg = JSON.parse(fs.readFileSync(".coffre-urgence.json", "utf8"));
            const secrets = JSON.parse(process.env.COFFRE_SECRETS || "{}");
            const { owner, repo } = context.repo;
            const issues = await github.paginate(github.rest.issues.listForRepo, { owner, repo, state: "open", per_page: 100 });
            const DONE = "TEXTE DE DÉBLOCAGE";
            const WAIT = "Demande enregistrée";
            for (const i of issues) {
              if (i.pull_request || !i.title.startsWith(cfg.title)) continue;
              const login = i.user.login.toLowerCase();
              const c = cfg.contacts[login];
              const comments = await github.paginate(github.rest.issues.listComments, { owner, repo, issue_number: i.number, per_page: 100 });
              const said = (t) => comments.some((x) => x.user.type === "Bot" && x.body.includes(t));
              if (!c) {
                if (!said("pas autorisé")) await github.rest.issues.createComment({ owner, repo, issue_number: i.number, body: "Ce compte n'est pas autorisé pour l'accès d'urgence de ce coffre." });
                continue;
              }
              if (said(DONE)) continue;
              // Une demande fermée une fois (refus) ne compte plus, même rouverte.
              const events = await github.paginate(github.rest.issues.listEvents, { owner, repo, issue_number: i.number, per_page: 100 });
              if (events.some((e) => e.event === "closed")) {
                if (!said("refusée")) await github.rest.issues.createComment({ owner, repo, issue_number: i.number, body: "Demande refusée par le propriétaire : ouvre une nouvelle demande si besoin." });
                continue;
              }
              const created = new Date(i.created_at);
              const due = new Date(created.getTime() + c.days * 86400000);
              if (Date.now() < due.getTime()) {
                if (!said(WAIT)) {
                  await github.rest.issues.createComment({ owner, repo, issue_number: i.number, body:
                    `${WAIT} pour ${c.name}. Sans refus du propriétaire (fermeture de cette demande) avant le ${due.toISOString().slice(0, 10)}, le texte de déblocage sera publié ici. Il ne peut être utilisé qu'avec l'application Coffre-fort de ${c.name}.` });
                }
                continue;
              }
              const value = secrets[c.secret];
              if (!value) { core.warning(`Secret ${c.secret} absent`); continue; }
              await github.rest.issues.createComment({ owner, repo, issue_number: i.number, body:
                `${DONE} pour ${c.name} (à coller dans Coffre-fort › Réglages › Accès d'urgence reçu, avec le fichier du coffre de ce dépôt) :\n\n\`\`\`\n${value}\n\`\`\`` });
            }
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_names_and_config() {
        assert_eq!(secret_name("jean-paul"), "URGENCE_JEAN_PAUL");
        assert!(WORKFLOW.contains("toJSON(secrets)"));
        let j: Value = serde_json::from_str(&config_json(&[])).unwrap();
        assert_eq!(j["title"], REQUEST_TITLE);
    }

    #[test]
    fn github_sealed_box_opens() {
        // Vérifie notre sealed box avec la clé privée correspondante.
        let sk = crypto_box::SecretKey::generate(&mut crypto_box::aead::OsRng);
        let pk = B64.encode(sk.public_key().as_bytes());
        let enc = B64.decode(seal_for_github(&pk, b"bonjour").unwrap()).unwrap();
        assert_eq!(sk.unseal(&enc).unwrap(), b"bonjour");
    }
}
