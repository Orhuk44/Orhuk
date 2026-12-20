//! Pont local pour l'extension navigateur : petit serveur HTTP sur 127.0.0.1.
//!
//! Chaque requête doit porter le jeton d'appairage (affiché dans l'app) ;
//! les requêtes venant d'une page web (en-tête Origin http/https) sont refusées.
//! Rien n'est servi tant que le coffre est verrouillé.

use crate::state::{AppState, Inner};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde_json::{json, Value};
use std::io::Read;
use vault_core::{now_ms, totp};

pub const PORT: u16 = 47863;

fn token_path(s: &Inner) -> std::path::PathBuf {
    s.dir.join("extension-token.txt")
}

pub fn read_token(s: &Inner) -> Option<String> {
    std::fs::read_to_string(token_path(s)).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn new_token(s: &Inner) -> Result<String, String> {
    let mut b = [0u8; 24];
    getrandom::getrandom(&mut b).map_err(|e| e.to_string())?;
    let t = B64.encode(b);
    std::fs::write(token_path(s), &t).map_err(|e| e.to_string())?;
    Ok(t)
}

fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn start(state: AppState, app: tauri::AppHandle) {
    std::thread::spawn(move || {
        // Après une mise à jour, l'ancienne version peut tenir le port quelques
        // instants : on réessaie pendant une dizaine de secondes.
        let mut tries = 0;
        let server = loop {
            match tiny_http::Server::http(("127.0.0.1", PORT)) {
                Ok(s) => break s,
                Err(_) if tries < 20 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                Err(_) => return, // port occupé : extension indisponible
            }
        };
        for mut req in server.incoming_requests() {
            let (code, mut body) = handle(&state.0, &mut req);
            if req.url() == "/copy-totp" && code == 200 {
                let totp = body["totp"].as_str().unwrap_or_default().to_string();
                body = match crate::commands::copy_and_clear(&app, &state, totp) {
                    Ok(secs) => json!({"ok": true, "secs": secs}),
                    Err(e) => json!({"error": e}),
                };
            }
            let changed = (req.url() == "/save" && matches!(body["status"].as_str(), Some("created" | "updated")))
                || (req.url() == "/passkey/create" && body["credentialId"].is_string());
            if changed {
                use tauri::Emitter;
                let _ = app.emit("vault-changed", ());
            }
            // L'extension a trouvé le coffre verrouillé : on montre la fenêtre
            // de déverrouillage (Windows Hello se lance tout seul s'il est activé).
            if req.url() == "/show" && code == 200 {
                use tauri::Emitter;
                crate::show_main(&app);
                let _ = app.emit("unlock-request", ());
            }
            let resp = tiny_http::Response::from_string(body.to_string())
                .with_status_code(code)
                .with_header("Content-Type: application/json".parse::<tiny_http::Header>().unwrap());
            let _ = req.respond(resp);
        }
    });
}

fn handle(s: &Inner, req: &mut tiny_http::Request) -> (u16, Value) {
    let header = |name: &str| {
        req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
    };
    if let Some(origin) = header("Origin") {
        if origin.starts_with("http://") || origin.starts_with("https://") {
            return (403, json!({"error": "origine refusée"}));
        }
    }
    let Some(expected) = read_token(s) else {
        return (401, json!({"error": "extension non appairée"}));
    };
    let given = header("Authorization").unwrap_or_default();
    if !ct_eq(given.trim_start_matches("Bearer "), &expected) {
        return (401, json!({"error": "jeton invalide"}));
    }
    if *req.method() != tiny_http::Method::Post {
        return (405, json!({"error": "POST attendu"}));
    }
    let mut raw = String::new();
    if req.as_reader().take(64 * 1024).read_to_string(&mut raw).is_err() {
        return (400, json!({"error": "corps invalide"}));
    }
    let body: Value = serde_json::from_str(&raw).unwrap_or(json!({}));
    let path = req.url().to_string();

    // Formulaire dans un cadre (iFrame) : seulement s'il appartient au même site
    // que la page (ex. connexion.banque.fr dans banque.fr), jamais un tiers.
    if let Some(frame) = body["frame"].as_str() {
        use vault_core::model::{host_of, registrable};
        let site = |u: Option<&str>| u.and_then(host_of).and_then(|h| registrable(&h).or(Some(h)));
        if site(Some(frame)) != site(body["url"].as_str()) {
            return (403, json!({"error": "cadre d'un autre site"}));
        }
    }

    if path == "/show" {
        return (200, json!({"ok": true}));
    }
    // Alias e-mail pour une inscription (SimpleLogin ou addy.io).
    if path == "/alias" {
        let cfg = match crate::identity::alias_config(s) {
            Ok(c) => c,
            Err(e) => return (400, json!({"error": e})),
        };
        let site = body["url"].as_str().and_then(vault_core::model::host_of).unwrap_or_default();
        return match tauri::async_runtime::block_on(crate::identity::create_alias(cfg, site)) {
            Ok(a) => (200, json!({"alias": a})),
            Err(e) => (400, json!({"error": e})),
        };
    }
    if path == "/alias-status" {
        return (200, json!({"configured": crate::identity::alias_config(s).is_ok()}));
    }
    if path == "/save" {
        return save_login(s, &body);
    }
    if let Some(op) = path.strip_prefix("/passkey/") {
        return passkey(s, op, &body);
    }
    if path == "/generate" && (body["rules"].is_string() || body["maxlength"].is_u64() || body["minlength"].is_u64()) {
        // Règles du site (attribut passwordrules, liste publique, limites du champ).
        let rules = vault_core::generator::SiteRules::parse(body["rules"].as_str().unwrap_or(""))
            .with_field_limits(body["minlength"].as_u64().map(|n| n as usize), body["maxlength"].as_u64().map(|n| n as usize));
        return match rules.generate(body["length"].as_u64().unwrap_or(20) as usize) {
            Ok(p) => {
                if body["remember"].as_bool() == Some(true) {
                    let site = body["url"].as_str().and_then(vault_core::model::host_of).unwrap_or_default();
                    crate::commands::remember_generated(s, &p, &site);
                }
                (200, json!({"password": p, "rules": true}))
            }
            Err(e) => (400, json!({"error": e.to_string()})),
        };
    }
    if path == "/generate" {
        let length = body["length"].as_u64().unwrap_or(20).clamp(8, 64) as usize;
        let opts = vault_core::generator::GeneratorOptions {
            length,
            lowercase: true,
            uppercase: true,
            digits: body["digits"].as_bool().unwrap_or(true),
            symbols: body["symbols"].as_bool().unwrap_or(true),
            avoid_ambiguous: true,
        };
        return match vault_core::generator::generate(&opts) {
            Ok(p) => {
                // Retenu (30 jours) quand il est réellement inséré dans une page.
                if body["remember"].as_bool() == Some(true) {
                    let site = body["url"].as_str().and_then(vault_core::model::host_of).unwrap_or_default();
                    crate::commands::remember_generated(s, &p, &site);
                }
                (200, json!({"password": p}))
            }
            Err(e) => (500, json!({"error": e.to_string()})),
        };
    }

    let g = s.vault.lock().unwrap();
    let Some(v) = g.as_ref() else {
        return (200, json!({"locked": true}));
    };
    // `strict` : remplissage automatique, domaine exact ou sous-domaine uniquement.
    let strict = body["strict"].as_bool().unwrap_or(false);
    let matches = |host: &str| if strict { v.data.for_domain_strict(host) } else { v.data.for_domain(host) };
    match path.as_str() {
        "/status" => (200, json!({"locked": false})),
        "/logins" => {
            let host = body["url"].as_str().and_then(vault_core::model::host_of).unwrap_or_default();
            // Les comptes avec une clé d'accès (passkey) d'abord.
            let mut found = matches(&host);
            found.sort_by_key(|e| e.passkeys.is_empty());
            let list: Vec<Value> = found
                .into_iter()
                .map(|e| json!({"id": e.id, "title": e.title, "username": e.username, "has_totp": e.totp.is_some(), "has_passkey": !e.passkeys.is_empty()}))
                .collect();
            // Aucun compte ici, mais le site ressemble à un site du coffre : hameçonnage probable.
            let lookalike = if list.is_empty() { v.data.lookalike(&host) } else { None };
            (200, json!({"locked": false, "host": host, "logins": list, "lookalike": lookalike, "alias": v.data.settings.alias.is_some()}))
        }
        // Recherche dans tout le coffre (fenêtre de l'extension uniquement).
        "/search" => {
            let q = body["query"].as_str().unwrap_or("").trim().to_string();
            let list: Vec<Value> = v
                .data
                .fillable()
                .filter(|e| e.kind == vault_core::model::EntryKind::Login && !q.is_empty() && e.matches(&q))
                .take(30)
                .map(|e| json!({"id": e.id, "title": e.title, "username": e.username, "url": e.urls.first(), "has_totp": e.totp.is_some()}))
                .collect();
            (200, json!({"locked": false, "logins": list}))
        }
        // Copie depuis la fenêtre de l'extension : jamais relayé aux pages par background.js.
        "/secret" => {
            let id = body["id"].as_str().and_then(|i| i.parse::<uuid::Uuid>().ok());
            match id.and_then(|id| v.data.get(id)).filter(|e| e.trashed.is_none()) {
                Some(e) => {
                    let value = match body["field"].as_str().unwrap_or("") {
                        "username" => Some(e.username.clone()),
                        "password" => Some(e.password.clone()),
                        "totp" => e.totp.as_deref().and_then(|t| totp::code_at(t, now_ms() / 1000).ok()).map(|c| c.code),
                        _ => None,
                    };
                    match value {
                        Some(v) => (200, json!({"value": v})),
                        None => (400, json!({"error": "champ indisponible"})),
                    }
                }
                None => (404, json!({"error": "entrée introuvable"})),
            }
        }
        "/fill" => {
            let id = body["id"].as_str().and_then(|i| i.parse::<uuid::Uuid>().ok());
            // N'envoie les identifiants que si l'URL de la page correspond à l'entrée.
            let host = body["url"].as_str().and_then(vault_core::model::host_of).unwrap_or_default();
            match id.and_then(|id| matches(&host).into_iter().find(|e| e.id == id)) {
                Some(e) => {
                    drop_touch(s);
                    let code = e.totp.as_deref().and_then(|t| totp::code_at(t, now_ms() / 1000).ok()).map(|c| c.code);
                    (200, json!({"username": e.username, "password": e.password, "totp": code}))
                }
                None => (404, json!({"error": "entrée introuvable pour ce site"})),
            }
        }
        // Code 2FA du compte rempli : copié par l'app (effacé du presse-papier ensuite).
        "/copy-totp" => {
            let id = body["id"].as_str().and_then(|i| i.parse::<uuid::Uuid>().ok());
            let host = body["url"].as_str().and_then(vault_core::model::host_of).unwrap_or_default();
            match id.and_then(|id| matches(&host).into_iter().find(|e| e.id == id)).and_then(|e| e.totp.as_deref().and_then(|t| totp::code_at(t, now_ms() / 1000).ok())) {
                Some(c) => (200, json!({"totp": c.code})),
                None => (404, json!({"error": "pas de code 2FA pour ce compte"})),
            }
        }
        "/cards" => {
            let list: Vec<Value> = v
                .data
                .fillable()
                .filter(|e| e.kind == vault_core::model::EntryKind::Card)
                .map(|e| {
                    let digits: String = e.password.chars().filter(|c| c.is_ascii_digit()).collect();
                    let last4 = if digits.len() >= 4 { digits[digits.len() - 4..].to_string() } else { String::new() };
                    json!({"id": e.id, "title": e.title, "holder": e.username, "last4": last4})
                })
                .collect();
            (200, json!({"locked": false, "cards": list}))
        }
        "/card" => {
            let id = body["id"].as_str().and_then(|i| i.parse::<uuid::Uuid>().ok());
            match id.and_then(|id| v.data.get(id)).filter(|e| e.trashed.is_none() && e.kind == vault_core::model::EntryKind::Card) {
                Some(e) => {
                    drop_touch(s);
                    let field = |re: &[&str]| {
                        e.fields
                            .iter()
                            .find(|f| {
                                let n = f.name.to_lowercase();
                                re.iter().any(|k| n.contains(k))
                            })
                            .map(|f| f.value.clone())
                            .unwrap_or_default()
                    };
                    (
                        200,
                        json!({
                            "holder": e.username,
                            "number": e.password.chars().filter(|c| c.is_ascii_digit()).collect::<String>(),
                            "exp": field(&["expir", "valid", "exp"]),
                            "cvc": field(&["cvc", "cvv", "sécurité", "securite", "cryptogramme", "code"]),
                        }),
                    )
                }
                None => (404, json!({"error": "carte introuvable"})),
            }
        }
        "/identities" => {
            let list: Vec<Value> = v
                .data
                .fillable()
                .filter(|e| e.identity.is_some())
                .map(|e| {
                    let i = e.identity.as_ref().unwrap();
                    json!({"id": e.id, "title": e.title, "name": format!("{} {}", i.first_name, i.last_name).trim(), "email": i.email})
                })
                .collect();
            (200, json!({"locked": false, "identities": list}))
        }
        "/identity" => {
            let id = body["id"].as_str().and_then(|i| i.parse::<uuid::Uuid>().ok());
            match id.and_then(|id| v.data.get(id)).filter(|e| e.trashed.is_none()).and_then(|e| e.identity.as_ref()) {
                Some(i) => (200, serde_json::to_value(i).unwrap_or(json!({}))),
                None => (404, json!({"error": "identité introuvable"})),
            }
        }
        _ => (404, json!({"error": "inconnu"})),
    }
}

/// Enregistre (ou met à jour) un identifiant saisi dans le navigateur,
/// après confirmation de l'utilisateur dans l'extension.
fn save_login(s: &Inner, body: &Value) -> (u16, Value) {
    let host = body["url"].as_str().and_then(vault_core::model::host_of).unwrap_or_default();
    let username = body["username"].as_str().unwrap_or("").trim().to_string();
    let password = body["password"].as_str().unwrap_or("").to_string();
    let check = body["check"].as_bool().unwrap_or(false);
    if host.is_empty() || password.is_empty() || password.len() > 1024 || username.len() > 512 {
        return (400, json!({"error": "données invalides"}));
    }
    let mut g = s.vault.lock().unwrap();
    let Some(v) = g.as_mut() else {
        return (200, json!({"locked": true}));
    };
    // Entrée visée : celle remplie juste avant (changement de mot de passe),
    // sinon même identifiant, sinon l'unique compte du site si aucun identifiant n'est saisi.
    let wanted = body["id"].as_str().and_then(|i| i.parse::<uuid::Uuid>().ok());
    let candidates = v.data.for_domain_strict(&host);
    let existing = wanted
        .and_then(|id| candidates.iter().find(|e| e.id == id))
        .or_else(|| candidates.iter().find(|e| e.username.eq_ignore_ascii_case(&username)))
        .or_else(|| if username.is_empty() && candidates.len() == 1 { candidates.first() } else { None })
        .map(|e| (e.id, e.password == password));
    // `check` : l'extension demande seulement s'il faut proposer l'enregistrement.
    let status = match existing {
        Some((_, true)) => "unchanged",
        Some((_, false)) => "update",
        None => "new",
    };
    if check || status == "unchanged" {
        return (200, json!({"locked": false, "status": status}));
    }
    match existing {
        Some((id, _)) => {
            let e = v.data.get(id).unwrap();
            let input = vault_core::EntryInput { password, ..e.to_input() };
            let _ = v.data.update(id, input);
        }
        None => {
            v.data.add(vault_core::EntryInput {
                title: host.clone(),
                username,
                password,
                urls: vec![format!("https://{host}")],
                ..Default::default()
            });
        }
    }
    let saved = v.seal().map_err(|e| e.to_string()).and_then(|enc| s.write_file(&enc));
    match saved {
        Ok(()) => (200, json!({"locked": false, "status": if status == "update" { "updated" } else { "created" }})),
        Err(e) => (500, json!({"error": e})),
    }
}

/// Clés d'accès (passkeys) : liste, création, signature.
/// L'origine est celle de l'onglet, fournie par l'extension et vérifiée ici
/// (elle doit appartenir au rpId).
fn passkey(s: &Inner, op: &str, body: &Value) -> (u16, Value) {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64U;
    use vault_core::passkey;
    let rp_id = body["rpId"].as_str().unwrap_or("").trim().to_lowercase();
    let origin = body["origin"].as_str().unwrap_or("");
    if !passkey::origin_allowed(origin, &rp_id) {
        return (400, json!({"error": "site non autorisé pour cette clé d'accès"}));
    }
    let client_data = body["clientDataJSON"].as_str().and_then(|c| B64U.decode(c).ok()).unwrap_or_default();
    let mut g = s.vault.lock().unwrap();
    let Some(v) = g.as_mut() else {
        return (200, json!({"locked": true}));
    };
    let ids: Vec<String> = body["allow"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    match op {
        "list" => {
            let list: Vec<Value> = v
                .data
                .fillable()
                .flat_map(|e| e.passkeys.iter().map(move |p| (e, p)))
                .filter(|(_, p)| p.rp_id == rp_id && (ids.is_empty() || ids.contains(&p.credential_id)))
                .map(|(e, p)| json!({"entryId": e.id, "title": e.title, "credentialId": p.credential_id, "userName": p.user_name, "displayName": p.user_display_name}))
                .collect();
            (200, json!({"locked": false, "passkeys": list}))
        }
        "create" => {
            // Une clé existe déjà pour ce compte (excludeCredentials) : refus.
            let exists = v.data.active().any(|e| e.passkeys.iter().any(|p| p.rp_id == rp_id && ids.contains(&p.credential_id)));
            if exists {
                return (409, json!({"error": "Une clé d'accès existe déjà pour ce compte dans Coffre-fort"}));
            }
            let user = &body["user"];
            let reg = match passkey::register(
                &rp_id,
                body["rpName"].as_str().unwrap_or(&rp_id),
                user["id"].as_str().unwrap_or(""),
                user["name"].as_str().unwrap_or(""),
                user["displayName"].as_str().unwrap_or(""),
                &client_data,
            ) {
                Ok(r) => r,
                Err(e) => return (400, json!({"error": e.to_string()})),
            };
            let pk = reg.passkey.clone();
            // Rattache la clé à l'identifiant existant du même compte, sinon nouvelle entrée.
            let user_name = pk.user_name.clone();
            let target = v
                .data
                .for_domain(&rp_id)
                .into_iter()
                .find(|e| e.kind == vault_core::model::EntryKind::Login && !user_name.is_empty() && e.username.eq_ignore_ascii_case(&user_name))
                .map(|e| e.id);
            let id = match target {
                Some(id) => id,
                None => {
                    v.data
                        .add(vault_core::EntryInput {
                            title: if pk.rp_name.is_empty() { rp_id.clone() } else { pk.rp_name.clone() },
                            username: user_name,
                            urls: vec![format!("https://{rp_id}")],
                            ..Default::default()
                        })
                        .id
                }
            };
            if let Some(e) = v.data.entries.iter_mut().find(|e| e.id == id) {
                e.passkeys.push(pk.clone());
                e.modified = now_ms();
            }
            if let Err(e) = v.seal().map_err(|e| e.to_string()).and_then(|enc| s.write_file(&enc)) {
                return (500, json!({"error": e}));
            }
            (
                200,
                json!({
                    "credentialId": pk.credential_id,
                    "attestationObject": B64U.encode(&reg.attestation_object),
                    "authenticatorData": B64U.encode(&reg.authenticator_data),
                    "publicKey": B64U.encode(&reg.public_key_spki),
                    "publicKeyAlgorithm": -7,
                    "entryId": id,
                }),
            )
        }
        "get" => {
            let cred = body["credentialId"].as_str().unwrap_or("");
            let found = v.data.active().flat_map(|e| e.passkeys.iter()).find(|p| p.rp_id == rp_id && p.credential_id == cred).cloned();
            let Some(p) = found else {
                return (404, json!({"error": "clé d'accès introuvable"}));
            };
            match passkey::assert(&p, &client_data) {
                Ok(a) => (
                    200,
                    json!({
                        "credentialId": p.credential_id,
                        "authenticatorData": B64U.encode(&a.authenticator_data),
                        "signature": B64U.encode(&a.signature),
                        "userHandle": p.user_handle,
                    }),
                ),
                Err(e) => (400, json!({"error": e.to_string()})),
            }
        }
        _ => (404, json!({"error": "inconnu"})),
    }
}

fn drop_touch(_s: &Inner) {
    // L'utilisation de l'extension ne repousse pas le verrouillage automatique :
    // seule l'activité dans l'application compte.
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64U;

    fn cd(kind: &str, origin: &str) -> String {
        B64U.encode(format!(r#"{{"type":"{kind}","challenge":"Y2hhbGxlbmdl","origin":"{origin}","crossOrigin":false}}"#))
    }

    #[test]
    fn save_targets_remembered_account() {
        let dir = std::env::temp_dir().join(format!("cf-bridge-save-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::state::AppState::new(dir.clone());
        let s = &state.0;
        let mut v = vault_core::UnlockedVault::create_with("motdepasse-test-long", vault_core::KdfParams::new_default()).unwrap();
        let a = v.data.add(vault_core::EntryInput { title: "A".into(), username: "a@ex.com".into(), password: "old-a".into(), urls: vec!["https://ex.com".into()], ..Default::default() }).id;
        v.data.add(vault_core::EntryInput { title: "B".into(), username: "b@ex.com".into(), password: "old-b".into(), urls: vec!["https://ex.com".into()], ..Default::default() });
        s.write_file(&v.seal().unwrap()).unwrap();
        *s.vault.lock().unwrap() = Some(v);
        // Page de changement sans identifiant : sans compte retenu, c'est un nouveau compte…
        let r = save_login(s, &json!({"url": "https://ex.com/settings", "username": "", "password": "new", "check": true}));
        assert_eq!(r.1["status"], "new");
        // …avec le compte rempli juste avant, c'est une mise à jour de ce compte.
        let r = save_login(s, &json!({"url": "https://ex.com/settings", "username": "", "password": "new", "id": a.to_string()}));
        assert_eq!(r.1["status"], "updated");
        let g = s.vault.lock().unwrap();
        let v = g.as_ref().unwrap();
        assert_eq!(v.data.get(a).unwrap().password, "new");
        assert_eq!(v.data.active().count(), 2);
        drop(g);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn passkeys_via_bridge() {
        let dir = std::env::temp_dir().join(format!("cf-bridge-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = crate::state::AppState::new(dir.clone());
        let s = &state.0;
        let body = |extra: Value| {
            let mut b = json!({"rpId": "example.com", "origin": "https://example.com"});
            b.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            b
        };
        // Coffre verrouillé.
        assert_eq!(passkey(s, "list", &body(json!({}))).1["locked"], true);

        let mut v = vault_core::UnlockedVault::create_with("motdepasse-test-long", vault_core::KdfParams::new_default()).unwrap();
        v.data.add(vault_core::EntryInput { title: "Ex".into(), username: "moi@ex.com".into(), password: "pw".into(), urls: vec!["https://example.com".into()], ..Default::default() });
        s.write_file(&v.seal().unwrap()).unwrap();
        *s.vault.lock().unwrap() = Some(v);

        // Origine qui ne correspond pas au site : refus.
        assert_eq!(passkey(s, "list", &json!({"rpId": "example.com", "origin": "https://pirate.com"})).0, 400);

        let user = json!({"id": B64U.encode(b"u1"), "name": "moi@ex.com", "displayName": "Moi"});
        let (code, r) = passkey(s, "create", &body(json!({"rpName": "Exemple", "user": user, "clientDataJSON": cd("webauthn.create", "https://example.com")})));
        assert_eq!(code, 200, "{r}");
        let cred = r["credentialId"].as_str().unwrap().to_string();
        // Rattachée à l'identifiant existant du même compte.
        {
            let g = s.vault.lock().unwrap();
            let v = g.as_ref().unwrap();
            assert_eq!(v.data.active().count(), 1);
            assert_eq!(v.data.active().next().unwrap().passkeys.len(), 1);
        }
        // Une deuxième création pour le même compte est refusée (excludeCredentials).
        let (code, _) = passkey(s, "create", &body(json!({"user": user, "allow": [cred.clone()], "clientDataJSON": cd("webauthn.create", "https://example.com")})));
        assert_eq!(code, 409);

        let (_, l) = passkey(s, "list", &body(json!({})));
        assert_eq!(l["passkeys"].as_array().unwrap().len(), 1);
        let (_, l) = passkey(s, "list", &body(json!({"allow": ["autre"]})));
        assert_eq!(l["passkeys"].as_array().unwrap().len(), 0);

        let (code, a) = passkey(s, "get", &body(json!({"credentialId": cred, "clientDataJSON": cd("webauthn.get", "https://example.com")})));
        assert_eq!(code, 200, "{a}");
        assert_eq!(a["userHandle"], B64U.encode(b"u1"));
        // clientDataJSON d'un autre site : refus.
        let (code, _) = passkey(s, "get", &body(json!({"credentialId": cred, "clientDataJSON": cd("webauthn.get", "https://pirate.com")})));
        assert_eq!(code, 400);

        // La clé est bien enregistrée dans le fichier.
        let enc = s.read_file().unwrap().unwrap();
        let v = enc.unlock("motdepasse-test-long").unwrap();
        assert_eq!(v.data.active().next().unwrap().passkeys[0].credential_id, cred);
        let _ = std::fs::remove_dir_all(dir);
    }
}
