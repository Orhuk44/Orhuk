//! Journal de diagnostic local (`diagnostic.log`) : erreurs et plantages,
//! jamais de mot de passe ni de contenu du coffre. Copiable depuis
//! Réglages › À propos pour décrire un problème.

use crate::state::AppState;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tauri::State;

const MAX: u64 = 200 * 1024;
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// À appeler une fois au démarrage : fixe le fichier et capture les plantages.
pub fn init(dir: &Path) {
    let _ = FILE.set(dir.join("diagnostic.log"));
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log("plantage", &info.to_string());
        prev(info);
    }));
}

/// Retire ce qui pourrait ressembler à un secret (longues suites sans espace).
fn scrub(msg: &str) -> String {
    msg.split(' ')
        .map(|w| if w.chars().count() > 40 { "[…]" } else { w })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(500)
        .collect()
}

pub fn log(kind: &str, msg: &str) {
    let Some(path) = FILE.get() else { return };
    // Rotation simple : on garde la seconde moitié quand le fichier grossit.
    if std::fs::metadata(path).map(|m| m.len() > MAX).unwrap_or(false) {
        if let Ok(t) = std::fs::read_to_string(path) {
            let cut = t.len() / 2;
            let cut = t[cut..].find('\n').map(|i| cut + i + 1).unwrap_or(cut);
            let _ = std::fs::write(path, &t[cut..]);
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let line = scrub(&msg.replace('\n', " "));
        let _ = writeln!(f, "{} [{kind}] {line}", stamp(vault_core::now_ms()));
    }
}

fn stamp(ms: i64) -> String {
    let secs = ms / 1000;
    let (d, s) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Jours depuis 1970 → date civile (algorithme de Howard Hinnant).
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

/// Erreur vue par l'interface (message déjà affiché à l'utilisateur).
#[tauri::command]
pub fn diag_log(message: String) {
    log("erreur", &message);
}

/// Texte à copier : version, système et les 200 dernières lignes.
#[tauri::command]
pub fn diag_get(app: tauri::AppHandle, state: State<AppState>) -> String {
    let _ = state;
    let text = FILE.get().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let tail = &lines[lines.len().saturating_sub(200)..];
    format!(
        "Coffre-fort {} · {} {}\n{}\n",
        app.package_info().version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        if tail.is_empty() { "(journal vide)".to_string() } else { tail.join("\n") }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_hides_long_tokens() {
        let s = scrub("jeton ghp_abcdefghijklmnopqrstuvwxyz0123456789ABCD refusé");
        assert_eq!(s, "jeton […] refusé");
    }

    #[test]
    fn stamps() {
        assert_eq!(stamp(0), "1970-01-01 00:00:00Z");
        assert_eq!(stamp(1_766_232_000_000), "2025-12-20 12:00:00Z");
    }
}
