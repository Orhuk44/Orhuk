//! Protéger son identité : alias e-mail (SimpleLogin, addy.io), sites qui
//! proposent la 2FA (liste publique 2fa.directory) et génération de clés SSH.

use crate::state::{AppState, Inner};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;
use vault_core::model::{registrable, AliasSettings, EntryKind};

type R<T> = Result<T, String>;

fn client() -> R<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("coffre-fort-gestionnaire")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

// --- Alias e-mail ----------------------------------------------------------

#[derive(Serialize)]
pub struct AliasInfo {
    pub provider: String,
    pub domain: String,
    pub configured: bool,
}

#[tauri::command]
pub fn alias_settings_get(state: State<AppState>) -> R<AliasInfo> {
    state.0.with_vault(|v| {
        Ok(match &v.data.settings.alias {
            Some(a) => AliasInfo { provider: a.provider.clone(), domain: a.domain.clone(), configured: true },
            None => AliasInfo { provider: "simplelogin".into(), domain: String::new(), configured: false },
        })
    })
}

#[tauri::command]
pub fn alias_settings_set(state: State<AppState>, provider: String, api_key: String, domain: String) -> R<()> {
    if !matches!(provider.as_str(), "simplelogin" | "addy" | "") {
        return Err("Service inconnu".into());
    }
    state.0.mutate(|v| {
        v.data.settings.alias = if provider.is_empty() {
            None
        } else {
            let key = if api_key.trim().is_empty() {
                v.data.settings.alias.as_ref().map(|a| a.api_key.clone()).ok_or("Colle la clé API du service")?
            } else {
                api_key.trim().to_string()
            };
            Some(AliasSettings { provider, api_key: key, domain: domain.trim().to_string() })
        };
        v.data.settings_modified = vault_core::now_ms();
        Ok(())
    })
}

/// Crée un alias pour `site` auprès du service configuré.
pub async fn create_alias(cfg: AliasSettings, site: String) -> R<String> {
    let c = client()?;
    let note = format!("Créé par Coffre-fort pour {site}");
    let res = match cfg.provider.as_str() {
        "simplelogin" => {
            c.post("https://app.simplelogin.io/api/alias/random/new")
                .query(&[("hostname", site.as_str())])
                .header("Authentication", &cfg.api_key)
                .json(&serde_json::json!({ "note": note }))
                .send()
                .await
        }
        "addy" => {
            let mut body = serde_json::json!({ "description": note });
            if !cfg.domain.is_empty() {
                body["domain"] = cfg.domain.clone().into();
            } else {
                body["domain"] = "anonaddy.me".into();
            }
            c.post("https://app.addy.io/api/v1/aliases")
                .bearer_auth(&cfg.api_key)
                .header("X-Requested-With", "XMLHttpRequest")
                .header("Accept", "application/json")
                .json(&body)
                .send()
                .await
        }
        _ => return Err("Aucun service d'alias configuré (Réglages › Alias e-mail)".into()),
    }
    .map_err(|e| format!("Service d'alias injoignable : {e}"))?;
    let status = res.status();
    let json: Value = res.json().await.unwrap_or_default();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("Clé API du service d'alias refusée".into());
    }
    if !status.is_success() {
        let msg = json["error"].as_str().or(json["message"].as_str()).unwrap_or("erreur inconnue");
        return Err(format!("Le service d'alias a refusé : {msg}"));
    }
    parse_alias(&cfg.provider, &json).ok_or_else(|| "Réponse inattendue du service d'alias".into())
}

fn parse_alias(provider: &str, json: &Value) -> Option<String> {
    match provider {
        "simplelogin" => json["alias"].as_str(),
        _ => json["data"]["email"].as_str(),
    }
    .map(str::to_string)
}

pub fn alias_config(s: &Inner) -> R<AliasSettings> {
    let g = s.vault.lock().unwrap();
    let v = g.as_ref().ok_or("Coffre verrouillé")?;
    v.data.settings.alias.clone().ok_or_else(|| "Aucun service d'alias configuré (Réglages › Alias e-mail)".into())
}

#[tauri::command]
pub async fn alias_create(state: State<'_, AppState>, site: String) -> R<String> {
    let cfg = alias_config(&state.0)?;
    let site = vault_core::model::host_of(&site).unwrap_or(site);
    create_alias(cfg, site).await
}

// --- Sites qui proposent la 2FA -------------------------------------------

#[derive(Clone, Deserialize)]
struct TfaSite {
    domain: String,
    #[serde(default, rename = "additional-domains")]
    additional: Vec<String>,
    #[serde(default)]
    documentation: Option<String>,
}

/// Liste `[[nom, {domain, …}], …]` de https://api.2fa.directory/v3/totp.json.
fn parse_directory(text: &str) -> Vec<(String, TfaSite)> {
    serde_json::from_str::<Vec<(String, TfaSite)>>(text).unwrap_or_default()
}

#[derive(Serialize, Debug, PartialEq)]
pub struct TfaMissing {
    pub id: uuid::Uuid,
    pub title: String,
    pub site: String,
    pub documentation: Option<String>,
}

fn missing(v: &vault_core::VaultData, list: &[(String, TfaSite)]) -> Vec<TfaMissing> {
    let mut by_domain = std::collections::HashMap::new();
    for (name, s) in list {
        for d in std::iter::once(&s.domain).chain(s.additional.iter()) {
            by_domain.insert(d.to_lowercase(), (name.clone(), s.documentation.clone()));
        }
    }
    let mut out = Vec::new();
    for e in v.fillable().filter(|e| e.kind == EntryKind::Login && e.totp.is_none() && e.passkeys.is_empty()) {
        let hit = e.domains().into_iter().find_map(|d| {
            by_domain.get(&d).or_else(|| registrable(&d).and_then(|r| by_domain.get(&r))).cloned()
        });
        if let Some((name, documentation)) = hit {
            out.push(TfaMissing { id: e.id, title: e.title.clone(), site: name, documentation });
        }
    }
    out
}

const DIRECTORY_URL: &str = "https://api.2fa.directory/v3/totp.json";

#[tauri::command]
pub async fn tfa_missing(state: State<'_, AppState>) -> R<Vec<TfaMissing>> {
    let cache = state.0.dir.join("2fa-directory.json");
    let fresh = std::fs::metadata(&cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age.as_secs() < 7 * 86400);
    let mut text = std::fs::read_to_string(&cache).unwrap_or_default();
    if !fresh || text.is_empty() {
        if let Ok(r) = client()?.get(DIRECTORY_URL).send().await {
            if r.status().is_success() {
                if let Ok(t) = r.text().await {
                    if !parse_directory(&t).is_empty() {
                        let _ = std::fs::write(&cache, &t);
                        text = t;
                    }
                }
            }
        }
    }
    if text.is_empty() {
        return Err("Liste 2fa.directory injoignable : réessaie plus tard".into());
    }
    let list = parse_directory(&text);
    state.0.with_vault(|v| Ok(missing(&v.data, &list)))
}

// --- Clés SSH ---------------------------------------------------------------

#[derive(Serialize)]
pub struct SshPair {
    pub private_key: String,
    pub public_key: String,
}

/// Nouvelle paire de clés Ed25519 au format OpenSSH.
#[tauri::command]
pub fn ssh_generate(comment: String) -> R<SshPair> {
    use ssh_key::{rand_core::OsRng, Algorithm, LineEnding, PrivateKey};
    let mut key = PrivateKey::random(&mut OsRng, Algorithm::Ed25519).map_err(|e| e.to_string())?;
    key.set_comment(comment.trim());
    let private_key = key.to_openssh(LineEnding::LF).map_err(|e| e.to_string())?.to_string();
    let public_key = key.public_key().to_openssh().map_err(|e| e.to_string())?;
    Ok(SshPair { private_key, public_key })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vault_core::EntryInput;

    #[test]
    fn directory_and_missing_2fa() {
        let list = parse_directory(
            r#"[["GitHub",{"domain":"github.com","tfa":["totp"],"documentation":"https://docs.github.com/2fa"}],
                ["Amazon",{"domain":"amazon.com","additional-domains":["amazon.fr"],"tfa":["totp"]}]]"#,
        );
        assert_eq!(list.len(), 2);
        let mut v = vault_core::VaultData::default();
        v.add(EntryInput { title: "GitHub".into(), urls: vec!["https://github.com/login".into()], ..Default::default() });
        v.add(EntryInput { title: "Amazon".into(), urls: vec!["https://www.amazon.fr".into()], totp: Some("JBSWY3DPEHPK3PXP".into()), ..Default::default() });
        v.add(EntryInput { title: "Amazon FR".into(), urls: vec!["https://www.amazon.fr".into()], ..Default::default() });
        v.add(EntryInput { title: "Inconnu".into(), urls: vec!["https://exemple.org".into()], ..Default::default() });
        let m = missing(&v, &list);
        assert_eq!(m.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), vec!["GitHub", "Amazon FR"]);
        assert_eq!(m[0].documentation.as_deref(), Some("https://docs.github.com/2fa"));
    }

    #[test]
    fn alias_responses() {
        assert_eq!(parse_alias("simplelogin", &serde_json::json!({"alias": "x.y@simplelogin.com"})).as_deref(), Some("x.y@simplelogin.com"));
        assert_eq!(parse_alias("addy", &serde_json::json!({"data": {"email": "a@anonaddy.me"}})).as_deref(), Some("a@anonaddy.me"));
    }

    #[test]
    fn generates_ssh_keys() {
        let p = ssh_generate("moi@pc".into()).unwrap();
        assert!(p.private_key.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
        assert!(p.public_key.starts_with("ssh-ed25519 ") && p.public_key.ends_with("moi@pc"));
    }
}
