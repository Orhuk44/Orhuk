//! Préférences de l'application qui ne dépendent pas du coffre (lisibles
//! même coffre verrouillé) : rangées dans `app-prefs.json`.

use crate::state::{AppState, Inner};
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// La croix de la fenêtre range l'app dans la zone de notification.
    pub close_to_tray: bool,
    /// La notification d'explication a déjà été montrée.
    pub close_hint_shown: bool,
    /// Raccourcis globaux (format « Ctrl+Shift+Space »).
    pub quick_shortcut: String,
    pub autotype_shortcut: String,
    /// Coffres cachés par le mode voyage.
    pub travel: Vec<crate::travel::Hidden>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            close_to_tray: true,
            close_hint_shown: false,
            quick_shortcut: "Ctrl+Shift+Space".into(),
            autotype_shortcut: "Ctrl+Alt+A".into(),
            travel: Vec::new(),
        }
    }
}

fn path(s: &Inner) -> std::path::PathBuf {
    s.dir.join("app-prefs.json")
}

pub fn load(s: &Inner) -> Prefs {
    std::fs::read_to_string(path(s)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn store(s: &Inner, p: &Prefs) -> Result<(), String> {
    std::fs::write(path(s), serde_json::to_string_pretty(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn prefs_get(state: State<AppState>) -> Prefs {
    load(&state.0)
}

#[tauri::command]
pub fn prefs_set(state: State<AppState>, close_to_tray: bool) -> Result<Prefs, String> {
    let mut p = load(&state.0);
    p.close_to_tray = close_to_tray;
    store(&state.0, &p)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cf-prefs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let st = AppState::new(dir.clone());
        assert!(load(&st.0).close_to_tray);
        let mut p = load(&st.0);
        p.close_to_tray = false;
        store(&st.0, &p).unwrap();
        assert!(!load(&st.0).close_to_tray);
        // Fichier d'une ancienne version sans le champ : valeur par défaut.
        std::fs::write(dir.join("app-prefs.json"), "{}").unwrap();
        assert!(load(&st.0).close_to_tray);
        let _ = std::fs::remove_dir_all(dir);
    }
}
