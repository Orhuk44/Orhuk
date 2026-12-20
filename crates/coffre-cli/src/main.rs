//! `coffre` : lire ses secrets depuis un terminal ou un script.
//!
//! L'outil ne lit jamais le fichier du coffre : il demande à l'application
//! Coffre-fort ouverte (pont local 127.0.0.1:47863). La première commande
//! affiche une demande d'autorisation dans l'app ; une fois acceptée, la session
//! dure 15 minutes. Chaque secret lu est noté dans le journal des accès de l'app.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{exit, Command};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ADDR: &str = "127.0.0.1:47863";

const HELP: &str = "coffre : lire ses secrets Coffre-fort depuis un terminal

Utilisation :
  coffre list [recherche]              liste les entrées (titre, identifiant, site)
  coffre get <recherche> [-f champ]    affiche un champ (par défaut : password)
                                       champs : password, username, url, notes, totp,
                                       ou le nom d'un champ personnalisé
  coffre totp <recherche>              code 2FA actuel
  coffre gen [longueur]                génère un mot de passe fort
  coffre run -e VAR=recherche[:champ] [-e …] -- commande [args…]
                                       lance une commande avec des secrets dans
                                       ses variables d'environnement
  coffre logout                        termine la session
  coffre --version

L'application Coffre-fort doit être ouverte et déverrouillée. La première
commande demande ton accord dans l'application (session de 15 minutes).";

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn session_file() -> PathBuf {
    std::env::temp_dir().join("coffre-cli-session.json")
}

fn die(msg: &str) -> ! {
    eprintln!("coffre : {msg}");
    exit(1)
}

/// Requête HTTP minimale vers le pont local. Renvoie (code, corps JSON).
fn post(path: &str, token: Option<&str>, body: &Value, timeout: u64) -> (u16, Value) {
    let mut s = TcpStream::connect(ADDR).unwrap_or_else(|_| die("l'application Coffre-fort n'est pas ouverte"));
    let _ = s.set_read_timeout(Some(Duration::from_secs(timeout)));
    let b = body.to_string();
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{auth}Connection: close\r\n\r\n{b}",
        b.len()
    );
    if s.write_all(req.as_bytes()).is_err() {
        die("connexion à l'application impossible");
    }
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out);
    let code = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let body = text.split_once("\r\n\r\n").map(|x| x.1).unwrap_or("");
    (code, serde_json::from_str(body).unwrap_or(json!({})))
}

fn client_name() -> String {
    let host = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    format!("coffre ({user}@{host})")
}

/// Session en cours, sinon demande d'autorisation dans l'app.
fn session(reason: &str) -> String {
    if let Ok(raw) = std::fs::read_to_string(session_file()) {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            if v["expires"].as_u64().unwrap_or(0) > now() + 5 {
                if let Some(t) = v["token"].as_str() {
                    return t.to_string();
                }
            }
        }
    }
    eprintln!("coffre : accepte la demande dans l'application Coffre-fort…");
    let (code, r) = post("/cli/request", None, &json!({"client": client_name(), "reason": reason}), 130);
    match code {
        200 => {
            let t = r["token"].as_str().unwrap_or_else(|| die("réponse invalide")).to_string();
            let _ = std::fs::write(session_file(), json!({"token": t, "expires": now() + r["secs"].as_u64().unwrap_or(900)}).to_string());
            t
        }
        423 => die("le coffre est verrouillé : déverrouille-le dans l'application puis recommence"),
        403 => die("accès refusé dans l'application"),
        _ => die(r["error"].as_str().unwrap_or("l'application n'a pas répondu (version trop ancienne ?)")),
    }
}

fn call(op: &str, reason: &str, body: Value) -> Value {
    for attempt in 0..2 {
        let t = session(reason);
        let (code, r) = post(&format!("/cli/{op}"), Some(&t), &body, 30);
        match code {
            200 => return r,
            401 if attempt == 0 => {
                let _ = std::fs::remove_file(session_file());
            }
            409 => {
                eprintln!("coffre : plusieurs entrées correspondent, précise la recherche :");
                for m in r["matches"].as_array().into_iter().flatten() {
                    eprintln!("  {}  {}  {}", m["title"].as_str().unwrap_or(""), m["username"].as_str().unwrap_or(""), m["site"].as_str().unwrap_or(""));
                }
                exit(2)
            }
            423 => die("le coffre est verrouillé : déverrouille-le dans l'application"),
            _ => die(r["error"].as_str().unwrap_or("erreur inconnue")),
        }
    }
    die("session refusée")
}

fn get_field(query: &str, field: &str, reason: &str) -> String {
    let r = call("get", reason, json!({"query": query, "field": field}));
    r["value"].as_str().unwrap_or("").to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("--help");
    let reason = format!("coffre {}", args.iter().take(2).cloned().collect::<Vec<_>>().join(" "));
    match cmd {
        "--version" | "-V" => println!("coffre {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "help" => println!("{HELP}"),
        "list" | "ls" => {
            let q = args.get(1).cloned().unwrap_or_default();
            let r = call("list", &reason, json!({"query": q}));
            for e in r["entries"].as_array().into_iter().flatten() {
                println!("{}\t{}\t{}", e["title"].as_str().unwrap_or(""), e["username"].as_str().unwrap_or(""), e["site"].as_str().unwrap_or(""));
            }
        }
        "get" => {
            let q = args.get(1).unwrap_or_else(|| die("recherche manquante : coffre get <recherche>"));
            let field = args.iter().position(|a| a == "-f" || a == "--field").and_then(|i| args.get(i + 1)).map(String::as_str).unwrap_or("password");
            println!("{}", get_field(q, field, &reason));
        }
        "totp" | "otp" => {
            let q = args.get(1).unwrap_or_else(|| die("recherche manquante : coffre totp <recherche>"));
            println!("{}", get_field(q, "totp", &reason));
        }
        "gen" | "generate" => {
            let len: u64 = args.get(1).and_then(|l| l.parse().ok()).unwrap_or(20);
            let r = call("generate", &reason, json!({"length": len}));
            println!("{}", r["password"].as_str().unwrap_or(""));
        }
        "logout" => {
            if let Ok(raw) = std::fs::read_to_string(session_file()) {
                if let Some(t) = serde_json::from_str::<Value>(&raw).ok().and_then(|v| v["token"].as_str().map(String::from)) {
                    let _ = post("/cli/logout", Some(&t), &json!({}), 5);
                }
            }
            let _ = std::fs::remove_file(session_file());
            eprintln!("coffre : session terminée");
        }
        "run" => {
            let sep = args.iter().position(|a| a == "--").unwrap_or_else(|| die("il manque « -- » avant la commande"));
            let mut envs = Vec::new();
            let mut i = 1;
            while i < sep {
                if args[i] == "-e" || args[i] == "--env" {
                    let spec = args.get(i + 1).filter(|_| i + 1 < sep).unwrap_or_else(|| die("-e VAR=recherche[:champ]"));
                    let (var, rest) = spec.split_once('=').unwrap_or_else(|| die("-e VAR=recherche[:champ]"));
                    let (q, f) = rest.rsplit_once(':').unwrap_or((rest, "password"));
                    envs.push((var.to_string(), get_field(q, f, &format!("coffre run ({var})"))));
                    i += 2;
                } else {
                    die(&format!("option inconnue : {}", args[i]));
                }
            }
            let prog = args.get(sep + 1).unwrap_or_else(|| die("commande manquante après --"));
            let status = Command::new(prog).args(&args[sep + 2..]).envs(envs).status().unwrap_or_else(|e| die(&format!("{prog} : {e}")));
            exit(status.code().unwrap_or(1));
        }
        other => die(&format!("commande inconnue : {other} (voir coffre --help)")),
    }
}
