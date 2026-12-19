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
        let server = match tiny_http::Server::http(("127.0.0.1", PORT)) {
            Ok(s) => s,
            Err(_) => return, // port occupé : extension indisponible
        };
        for mut req in server.incoming_requests() {
            let (code, body) = handle(&state.0, &mut req);
            if req.url() == "/save" && matches!(body["status"].as_str(), Some("created" | "updated")) {
                use tauri::Emitter;
                let _ = app.emit("vault-changed", ());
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

    if path == "/save" {
        return save_login(s, &body);
    }
    if path == "/generate" {
        let length = body["length"].as_u64().unwrap_or(20).clamp(8, 64) as usize;
        let opts = vault_core::generator::GeneratorOptions {
            length,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            avoid_ambiguous: true,
        };
        return match vault_core::generator::generate(&opts) {
            Ok(p) => (200, json!({"password": p})),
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
            let list: Vec<Value> = matches(&host)
                .into_iter()
                .map(|e| json!({"id": e.id, "title": e.title, "username": e.username, "has_totp": e.totp.is_some()}))
                .collect();
            (200, json!({"locked": false, "host": host, "logins": list}))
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
        "/cards" => {
            let list: Vec<Value> = v
                .data
                .active()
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
                .active()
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
    let existing = v
        .data
        .for_domain_strict(&host)
        .into_iter()
        .find(|e| e.username.eq_ignore_ascii_case(&username))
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

fn drop_touch(_s: &Inner) {
    // L'utilisation de l'extension ne repousse pas le verrouillage automatique :
    // seule l'activité dans l'application compte.
}
