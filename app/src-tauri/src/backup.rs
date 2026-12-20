//! Sauvegardes automatiques : une copie du fichier chiffré par jour, dans un
//! dossier choisi (OneDrive, clé USB…). Réglage propre à l'appareil.

use crate::state::{AppState, Inner};
use serde::{Deserialize, Serialize};
use tauri::State;
use vault_core::now_ms;

const DAY_MS: i64 = 24 * 3600 * 1000;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct BackupConfig {
    pub dir: Option<String>,
    pub keep: u32,
    #[serde(default)]
    pub last: i64,
}

fn cfg_path(s: &Inner) -> std::path::PathBuf {
    s.dir.join("sauvegardes.json")
}

pub fn load(s: &Inner) -> BackupConfig {
    std::fs::read_to_string(cfg_path(s))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(BackupConfig { dir: None, keep: 14, last: 0 })
}

fn store(s: &Inner, c: &BackupConfig) -> Result<(), String> {
    std::fs::write(cfg_path(s), serde_json::to_string_pretty(c).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn sanitize(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "coffre".into() } else { n }
}

/// Copie le fichier du coffre courant dans le dossier de sauvegarde, puis
/// supprime les plus anciennes au-delà de `keep`.
pub fn run(s: &Inner, force: bool) -> Result<Option<String>, String> {
    let mut c = load(s);
    let Some(dir) = c.dir.clone() else { return Ok(None) };
    if !force && now_ms() - c.last < DAY_MS {
        return Ok(None);
    }
    let src = s.vault_path();
    if !src.exists() {
        return Ok(None);
    }
    let idx = s.index();
    let cur = s.current.lock().unwrap().clone();
    let vname = idx.vaults.iter().find(|v| v.id == cur).map(|v| v.name.clone()).unwrap_or_else(|| "Coffre".into());
    let prefix = format!("Coffre-fort {} ", sanitize(&vname));
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Dossier de sauvegarde inaccessible : {e}"))?;
    let stamp = date_stamp(now_ms());
    let dest = dir.join(format!("{prefix}{stamp}.cfv"));
    std::fs::copy(&src, &dest).map_err(|e| format!("Sauvegarde impossible : {e}"))?;
    verify(&src, &dest)?;
    // Rotation : les noms datés se trient chronologiquement.
    let mut olds: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(".cfv"))
        .collect();
    olds.sort();
    let keep = c.keep.clamp(1, 365) as usize;
    if olds.len() > keep {
        for n in &olds[..olds.len() - keep] {
            let _ = std::fs::remove_file(dir.join(n));
        }
    }
    c.last = now_ms();
    store(s, &c)?;
    Ok(Some(dest.to_string_lossy().to_string()))
}

/// Relit la copie : identique à l'original et lisible comme un coffre.
/// Une copie abîmée (disque plein, clé USB retirée) est supprimée.
fn verify(src: &std::path::Path, dest: &std::path::Path) -> Result<(), String> {
    let ok = match (std::fs::read(src), std::fs::read(dest)) {
        (Ok(a), Ok(b)) => a == b && std::str::from_utf8(&b).ok().and_then(|t| vault_core::EncryptedVault::from_json(t).ok()).is_some(),
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        let _ = std::fs::remove_file(dest);
        crate::diag::log("sauvegarde", "copie illisible après écriture, supprimée");
        Err("La sauvegarde écrite est illisible (disque plein ou retiré ?) : elle a été supprimée".into())
    }
}

/// AAAA-MM-JJ à partir d'un horodatage en millisecondes (UTC).
fn date_stamp(ms: i64) -> String {
    let days = ms.div_euclid(DAY_MS);
    // Algorithme civil_from_days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[tauri::command]
pub fn backup_get(state: State<AppState>) -> BackupConfig {
    load(&state.0)
}

#[tauri::command]
pub fn backup_set(state: State<AppState>, dir: Option<String>, keep: u32) -> Result<BackupConfig, String> {
    let mut c = load(&state.0);
    c.dir = dir.filter(|d| !d.trim().is_empty());
    c.keep = keep.clamp(1, 365);
    store(&state.0, &c)?;
    if c.dir.is_some() {
        run(&state.0, true)?;
    }
    Ok(load(&state.0))
}

#[tauri::command]
pub fn backup_now(state: State<AppState>) -> Result<String, String> {
    run(&state.0, true)?.ok_or_else(|| "Choisis d'abord un dossier de sauvegarde".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn copies_and_rotates() {
        let dir = std::env::temp_dir().join(format!("bk-{}", std::process::id()));
        let out = dir.join("sauv");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let st = crate::state::AppState::new(dir.clone());
        let mut v = vault_core::UnlockedVault::create_with("Cheval-Batterie-Agrafe-42!", vault_core::KdfParams::with_cost(8 * 1024, 1, 1)).unwrap();
        std::fs::write(st.0.vault_path(), v.seal().unwrap().to_json().unwrap()).unwrap();
        super::store(&st.0, &super::BackupConfig { dir: Some(out.to_string_lossy().into()), keep: 2, last: 0 }).unwrap();
        for d in ["2020-01-01", "2020-01-02", "2020-01-03"] {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join(format!("Coffre-fort Personnel {d}.cfv")), "{}").unwrap();
        }
        assert!(super::run(&st.0, false).unwrap().is_some());
        assert!(super::run(&st.0, false).unwrap().is_none(), "une seule par jour");
        let mut names: Vec<_> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names.len(), 2);
        assert!(names[0].contains("2020-01-03"));
        // Une copie qui ne relit pas comme un coffre est refusée et supprimée.
        std::fs::write(st.0.vault_path(), "{}").unwrap();
        assert!(super::run(&st.0, true).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dates() {
        assert_eq!(super::date_stamp(0), "1970-01-01");
        assert_eq!(super::date_stamp(1_766_102_400_000), "2025-12-19");
    }
}
