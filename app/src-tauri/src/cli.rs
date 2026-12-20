//! Outil en ligne de commande `coffre` (crates/coffre-cli).
//!
//! Il passe par le pont local, routes `/cli/*`, avec son propre jeton de
//! session : la première demande affiche une fenêtre d'autorisation dans l'app,
//! et la session accordée dure 15 minutes (en mémoire seulement). Chaque secret
//! lu est noté dans `cli-journal.json` (visible dans les réglages).

use crate::state::{AppState, Inner};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::State;
use vault_core::model::Entry;
use vault_core::now_ms;

pub const SESSION_SECS: u64 = 15 * 60;
const LOG_MAX: usize = 500;

struct Session {
    token: String,
    client: String,
    expires: i64,
}

static SESSIONS: Mutex<Vec<Session>> = Mutex::new(Vec::new());
/// Une seule fenêtre d'autorisation à la fois.
static ASKING: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone)]
pub struct LogLine {
    pub time: i64,
    pub client: String,
    pub entry: String,
    pub field: String,
}

fn log_path(s: &Inner) -> std::path::PathBuf {
    s.dir.join("cli-journal.json")
}

fn read_log(s: &Inner) -> Vec<LogLine> {
    std::fs::read_to_string(log_path(s)).ok().and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default()
}

fn log(s: &Inner, client: &str, entry: &str, field: &str) {
    let mut l = read_log(s);
    l.push(LogLine { time: now_ms(), client: client.into(), entry: entry.into(), field: field.into() });
    if l.len() > LOG_MAX {
        l.drain(..l.len() - LOG_MAX);
    }
    let _ = std::fs::write(log_path(s), serde_json::to_string(&l).unwrap_or_default());
}

fn session_client(token: &str) -> Option<String> {
    let mut g = SESSIONS.lock().unwrap();
    g.retain(|x| x.expires > now_ms());
    g.iter().find(|x| x.token.len() == token.len() && x.token.bytes().zip(token.bytes()).fold(0u8, |a, (p, q)| a | (p ^ q)) == 0).map(|x| x.client.clone())
}

fn summary(e: &Entry) -> Value {
    json!({"title": e.title, "username": e.username, "site": e.domains().into_iter().next().unwrap_or_default()})
}

/// L'entrée demandée : titre exact d'abord, sinon une seule entrée qui correspond.
fn find<'a>(v: &'a vault_core::model::VaultData, q: &str) -> Result<&'a Entry, (u16, Value)> {
    let q = q.trim();
    if q.is_empty() {
        return Err((400, json!({"error": "recherche vide"})));
    }
    let exact: Vec<&Entry> = v.fillable().filter(|e| e.title.eq_ignore_ascii_case(q)).collect();
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    let found: Vec<&Entry> = if exact.len() > 1 { exact } else { v.fillable().filter(|e| e.matches(q)).collect() };
    match found.len() {
        0 => Err((404, json!({"error": format!("aucune entrée pour « {q} »")}))),
        1 => Ok(found[0]),
        _ => Err((409, json!({"matches": found.iter().take(20).map(|e| summary(e)).collect::<Vec<_>>()}))),
    }
}

/// Opérations d'une session déjà accordée.
pub fn op(s: &Inner, client: &str, op: &str, body: &Value) -> (u16, Value) {
    if op == "generate" {
        let opts = vault_core::generator::GeneratorOptions {
            length: body["length"].as_u64().unwrap_or(20).clamp(8, 128) as usize,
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
        return (423, json!({"locked": true}));
    };
    match op {
        "list" => {
            let q = body["query"].as_str().unwrap_or("").trim();
            let list: Vec<Value> = v.data.fillable().filter(|e| q.is_empty() || e.matches(q)).take(500).map(summary).collect();
            (200, json!({"entries": list}))
        }
        "get" => {
            let e = match find(&v.data, body["query"].as_str().unwrap_or("")) {
                Ok(e) => e,
                Err(r) => return r,
            };
            let field = body["field"].as_str().unwrap_or("password").trim().to_lowercase();
            let value = match field.as_str() {
                "password" | "motdepasse" | "mdp" => Some(e.password.clone()),
                "username" | "user" | "identifiant" | "login" => Some(e.username.clone()),
                "url" | "site" => e.urls.first().cloned(),
                "notes" | "note" => Some(e.notes.clone()),
                "totp" | "otp" | "2fa" => match &e.totp {
                    Some(t) => vault_core::totp::code_at(t, now_ms() / 1000).ok().map(|c| c.code),
                    None => return (404, json!({"error": format!("« {} » n'a pas de 2FA", e.title)})),
                },
                other => e.fields.iter().find(|f| f.name.trim().eq_ignore_ascii_case(other)).map(|f| f.value.clone()),
            };
            let Some(value) = value else {
                return (404, json!({"error": format!("champ « {field} » absent de « {} »", e.title)}));
            };
            let title = e.title.clone();
            drop(g);
            log(s, client, &title, &field);
            (200, json!({"value": value}))
        }
        _ => (404, json!({"error": "opération inconnue"})),
    }
}

#[cfg(desktop)]
fn respond(req: tiny_http::Request, code: u16, body: Value) {
    let resp = tiny_http::Response::from_string(body.to_string())
        .with_status_code(code)
        .with_header("Content-Type: application/json".parse::<tiny_http::Header>().unwrap());
    let _ = req.respond(resp);
}

/// Traite une requête `/cli/*` (appelé par la boucle du pont).
#[cfg(desktop)]
pub fn handle(state: &AppState, app: &tauri::AppHandle, mut req: tiny_http::Request) {
    let header = |r: &tiny_http::Request, name: &str| {
        r.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
    };
    // Jamais depuis une page web (en-tête Origin, ou nom d'hôte étranger :
    // protection contre le « DNS rebinding »).
    let host_ok = header(&req, "Host").is_some_and(|h| {
        let h = h.to_ascii_lowercase();
        h == "127.0.0.1" || h.starts_with("127.0.0.1:") || h == "localhost" || h.starts_with("localhost:")
    });
    if !host_ok || header(&req, "Origin").is_some() || *req.method() != tiny_http::Method::Post {
        return respond(req, 403, json!({"error": "refusé"}));
    }
    use std::io::Read;
    let mut raw = String::new();
    let _ = req.as_reader().take(16 * 1024).read_to_string(&mut raw);
    let body: Value = serde_json::from_str(&raw).unwrap_or(json!({}));
    let path = req.url().trim_start_matches("/cli/").to_string();
    let s = state.0.clone();

    if path == "request" {
        if s.vault.lock().unwrap().is_none() {
            use tauri::Emitter;
            crate::show_main(app);
            let _ = app.emit("unlock-request", ());
            return respond(req, 423, json!({"locked": true}));
        }
        let client: String = body["client"].as_str().unwrap_or("coffre").chars().take(80).collect();
        let reason: String = body["reason"].as_str().unwrap_or("").chars().take(120).collect();
        let app = app.clone();
        // La fenêtre d'autorisation bloque : on attend la réponse à part.
        std::thread::spawn(move || {
            let _one = ASKING.lock().unwrap();
            use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
            crate::show_main(&app);
            let ok = app
                .dialog()
                .message(format!(
                    "L'outil en ligne de commande demande l'accès à tes secrets pendant 15 minutes.\n\nProgramme : {client}\nCommande : {reason}\n\nN'accepte que si c'est toi qui viens de lancer cette commande."
                ))
                .title("Coffre-fort : autoriser « coffre » ?")
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom("Autoriser 15 min".into(), "Refuser".into()))
                .blocking_show();
            if !ok {
                return respond(req, 403, json!({"error": "refusé"}));
            }
            let mut b = [0u8; 24];
            if getrandom::getrandom(&mut b).is_err() {
                return respond(req, 500, json!({"error": "aléa indisponible"}));
            }
            use base64::Engine;
            let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
            SESSIONS.lock().unwrap().push(Session { token: token.clone(), client: client.clone(), expires: now_ms() + SESSION_SECS as i64 * 1000 });
            log(&s, &client, "", "session accordée");
            respond(req, 200, json!({"token": token, "secs": SESSION_SECS}));
        });
        return;
    }

    let token = header(&req, "Authorization").unwrap_or_default().trim_start_matches("Bearer ").to_string();
    let Some(client) = session_client(&token) else {
        return respond(req, 401, json!({"error": "session expirée"}));
    };
    if path == "logout" {
        SESSIONS.lock().unwrap().retain(|x| x.token != token);
        return respond(req, 200, json!({"ok": true}));
    }
    let (code, out) = op(&s, &client, &path, &body);
    respond(req, code, out);
}

#[derive(Serialize)]
pub struct CliStatus {
    pub sessions: Vec<String>,
    pub log: Vec<LogLine>,
}

#[tauri::command]
pub fn cli_status(state: State<AppState>) -> CliStatus {
    let mut g = SESSIONS.lock().unwrap();
    g.retain(|x| x.expires > now_ms());
    let mut log = read_log(&state.0);
    log.reverse();
    log.truncate(100);
    CliStatus { sessions: g.iter().map(|x| x.client.clone()).collect(), log }
}

#[tauri::command]
pub fn cli_revoke() {
    SESSIONS.lock().unwrap().clear();
}

#[tauri::command]
pub fn cli_log_clear(state: State<AppState>) {
    let _ = std::fs::remove_file(log_path(&state.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_fields_and_log() {
        let dir = std::env::temp_dir().join(format!("cf-cli-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new(dir.clone());
        let s = &state.0;
        let mut v = vault_core::UnlockedVault::create_with("motdepasse-test-long", vault_core::KdfParams::with_cost(8 * 1024, 1, 1)).unwrap();
        v.data.add(vault_core::EntryInput { title: "GitHub".into(), username: "moi".into(), password: "gh-secret".into(), urls: vec!["https://github.com".into()], ..Default::default() });
        v.data.add(vault_core::EntryInput { title: "GitHub perso".into(), username: "moi2".into(), password: "x".into(), ..Default::default() });
        *s.vault.lock().unwrap() = Some(v);
        // Titre exact prioritaire malgré deux résultats.
        let r = op(s, "test", "get", &json!({"query": "github"}));
        assert_eq!(r.1["value"], "gh-secret");
        let r = op(s, "test", "get", &json!({"query": "git", "field": "username"}));
        assert_eq!(r.0, 409);
        let r = op(s, "test", "get", &json!({"query": "GitHub perso", "field": "username"}));
        assert_eq!(r.1["value"], "moi2");
        assert_eq!(op(s, "test", "get", &json!({"query": "github", "field": "totp"})).0, 404);
        assert_eq!(read_log(s).len(), 2);
        assert_eq!(op(s, "test", "list", &json!({})).1["entries"].as_array().unwrap().len(), 2);
        *s.vault.lock().unwrap() = None;
        assert_eq!(op(s, "test", "get", &json!({"query": "github"})).0, 423);
        let _ = std::fs::remove_dir_all(dir);
    }
}
