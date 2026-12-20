//! Saisie automatique (auto-type) : Ctrl+Alt+A tape l'identifiant, Tab,
//! le mot de passe et Entrée dans la fenêtre active (Windows).

use crate::state::AppState;
use crate::winsys;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;
use vault_core::model::{host_of, EntryKind};

#[derive(Serialize, Clone)]
pub struct Candidate {
    pub id: Uuid,
    pub title: String,
    pub username: String,
}

#[derive(Serialize, Clone)]
pub struct AutoTypeRequest {
    pub window_title: String,
    pub candidates: Vec<Candidate>,
}

/// Entrées dont le titre ou le nom de domaine apparaît dans le titre de la fenêtre.
fn candidates(state: &AppState, window_title: &str) -> Option<Vec<Candidate>> {
    let w = window_title.to_lowercase();
    let g = state.0.vault.lock().unwrap();
    let v = g.as_ref()?;
    Some(
        v.data
            .fillable()
            .filter(|e| e.kind == EntryKind::Login)
            .filter(|e| {
                let t = e.title.to_lowercase();
                let by_title = t.chars().count() >= 3 && w.contains(&t);
                let by_host = e.urls.iter().filter_map(|u| host_of(u)).any(|h| {
                    let label = h.split('.').rev().nth(1).unwrap_or(&h).to_string();
                    label.len() >= 3 && w.contains(&label)
                });
                by_title || by_host
            })
            .map(|e| Candidate { id: e.id, title: e.title.clone(), username: e.username.clone() })
            .collect(),
    )
}

fn type_entry(state: &AppState, id: Uuid, target: isize) -> Result<(), String> {
    let (user, pass) = state.0.with_vault(|v| {
        let e = v.data.get(id).ok_or("Entrée introuvable")?;
        Ok((e.username.clone(), e.password.clone()))
    })?;
    std::thread::spawn(move || {
        if target != 0 {
            winsys::focus_window(target);
        }
        std::thread::sleep(std::time::Duration::from_millis(350));
        winsys::release_modifiers();
        if !user.is_empty() {
            winsys::type_text(&user);
            winsys::press(winsys::TAB);
        }
        winsys::type_text(&pass);
        winsys::press(winsys::ENTER);
    });
    Ok(())
}

/// Appelé par le raccourci global.
#[cfg_attr(not(desktop), allow(dead_code))]
pub fn on_hotkey(app: &AppHandle) {
    let state = app.state::<AppState>().inner().clone();
    let (hwnd, title) = winsys::foreground_window();
    if title.contains("Coffre-fort") {
        return; // notre propre fenêtre
    }
    *state.0.autotype_target.lock().unwrap() = hwnd;
    let list = candidates(&state, &title);
    match list {
        Some(list) if list.len() == 1 => {
            let _ = type_entry(&state, list[0].id, 0);
        }
        other => {
            // Coffre verrouillé, aucun ou plusieurs comptes : on demande dans l'app.
            #[cfg(desktop)]
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            let _ = app.emit(
                "autotype-choose",
                AutoTypeRequest { window_title: title, candidates: other.unwrap_or_default() },
            );
        }
    }
}

/// L'utilisateur a choisi l'entrée dans l'app : on revient sur la fenêtre cible et on tape.
#[tauri::command]
pub fn autotype_entry(app: AppHandle, state: State<AppState>, id: Uuid) -> Result<(), String> {
    let target = *state.0.autotype_target.lock().unwrap();
    if target == 0 {
        return Err("Aucune fenêtre cible".into());
    }
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
    type_entry(&state, id, target)
}

#[tauri::command]
pub fn autotype_candidates(state: State<AppState>, window_title: String) -> Vec<Candidate> {
    candidates(&state, &window_title).unwrap_or_default()
}
