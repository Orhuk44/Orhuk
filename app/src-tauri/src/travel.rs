//! Mode voyage : les coffres non cochés « garder en voyage » sont retirés de
//! l'appareil (fichier supprimé) le temps d'un passage de frontière, puis
//! récupérés depuis leur dépôt GitHub au retour. Seuls les coffres
//! synchronisés peuvent être cachés, pour ne rien perdre.

use crate::state::{AppState, Inner};
use serde::{Deserialize, Serialize};
use tauri::State;
use vault_core::UnlockedVault;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Hidden {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub path: String,
}

/// Retient dans l'index l'emplacement de synchro du coffre ouvert (dépôt et
/// chemin, jamais le jeton) : c'est ce qui permet de le récupérer au retour.
pub fn note_location(s: &Inner, v: &UnlockedVault) {
    let loc = v.data.settings.sync.as_ref().map(|c| (c.repo.clone(), c.path.clone()));
    let cur = s.current.lock().unwrap().clone();
    let mut idx = s.index();
    let Some(r) = idx.vaults.iter_mut().find(|r| r.id == cur) else { return };
    let now = loc.unwrap_or_default();
    if (r.sync_repo.clone(), r.sync_path.clone()) != now {
        r.sync_repo = now.0;
        r.sync_path = now.1;
        let _ = s.save_index(&idx);
    }
}

#[derive(Serialize)]
pub struct VaultTravel {
    pub id: String,
    pub name: String,
    pub synced: bool,
}

#[derive(Serialize)]
pub struct TravelStatus {
    pub active: bool,
    pub hidden: Vec<Hidden>,
    pub vaults: Vec<VaultTravel>,
}

fn file_of(s: &Inner, id: &str) -> std::path::PathBuf {
    if id == "principal" { s.dir.join("coffre.cfv") } else { s.dir.join("coffres").join(format!("{id}.cfv")) }
}

pub fn status(s: &Inner) -> TravelStatus {
    let hidden = crate::prefs::load(s).travel;
    let vaults = s
        .index()
        .vaults
        .into_iter()
        .map(|v| VaultTravel { synced: !v.sync_repo.is_empty(), id: v.id, name: v.name })
        .collect();
    TravelStatus { active: !hidden.is_empty(), hidden, vaults }
}

pub fn enable(s: &Inner, keep: &[String]) -> Result<TravelStatus, String> {
    let mut idx = s.index();
    let hide: Vec<_> = idx.vaults.iter().filter(|v| v.id != "principal" && !keep.contains(&v.id)).cloned().collect();
    if hide.is_empty() {
        return Err("Décoche au moins un coffre à cacher (le coffre principal reste toujours sur l'appareil)".into());
    }
    let unsynced: Vec<_> = hide.iter().filter(|v| v.sync_repo.is_empty()).map(|v| v.name.clone()).collect();
    if !unsynced.is_empty() {
        return Err(format!(
            "Ces coffres ne sont pas synchronisés sur GitHub, ils seraient perdus : {}. Configure leur synchro (ou garde-les) avant de partir.",
            unsynced.join(", ")
        ));
    }
    let mut prefs = crate::prefs::load(s);
    for v in &hide {
        let f = file_of(s, &v.id);
        if f.exists() {
            // Écrase avant de supprimer, pour ne pas laisser le fichier chiffré récupérable.
            if let Ok(len) = std::fs::metadata(&f).map(|m| m.len()) {
                let _ = std::fs::write(&f, vec![0u8; len as usize]);
            }
            std::fs::remove_file(&f).map_err(|e| format!("Suppression impossible : {e}"))?;
        }
        for ext in ["pin.json", "bio.json"] {
            let _ = std::fs::remove_file(s.dir.join("coffres").join(format!("{}.{ext}", v.id)));
        }
        prefs.travel.retain(|h| h.id != v.id);
        prefs.travel.push(Hidden { id: v.id.clone(), name: v.name.clone(), repo: v.sync_repo.clone(), path: v.sync_path.clone() });
    }
    idx.vaults.retain(|v| !hide.iter().any(|h| h.id == v.id));
    if !idx.vaults.iter().any(|v| v.id == idx.current) {
        idx.current = "principal".into();
        *s.vault.lock().unwrap() = None;
        *s.current.lock().unwrap() = "principal".into();
    }
    s.save_index(&idx)?;
    crate::prefs::store(s, &prefs)?;
    Ok(status(s))
}

/// Remet un coffre caché dans la liste et le sélectionne : l'écran
/// « Depuis GitHub » le récupère ensuite avec le jeton et le mot de passe.
pub fn restore(s: &Inner, id: &str) -> Result<Hidden, String> {
    let mut prefs = crate::prefs::load(s);
    let h = prefs.travel.iter().find(|h| h.id == id).cloned().ok_or("Coffre caché introuvable")?;
    let mut idx = s.index();
    if !idx.vaults.iter().any(|v| v.id == h.id) {
        idx.vaults.push(crate::state::VaultRef { id: h.id.clone(), name: h.name.clone(), sync_repo: h.repo.clone(), sync_path: h.path.clone() });
        s.save_index(&idx)?;
    }
    prefs.travel.retain(|x| x.id != id);
    crate::prefs::store(s, &prefs)?;
    s.select(&h.id)?;
    Ok(h)
}

#[tauri::command]
pub fn travel_status(state: State<AppState>) -> TravelStatus {
    status(&state.0)
}

#[tauri::command]
pub fn travel_enable(state: State<AppState>, keep: Vec<String>) -> Result<TravelStatus, String> {
    enable(&state.0, &keep)
}

#[tauri::command]
pub fn travel_restore(state: State<AppState>, id: String) -> Result<Hidden, String> {
    restore(&state.0, &id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::VaultRef;

    #[test]
    fn hide_and_restore() {
        let dir = std::env::temp_dir().join(format!("cf-travel-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("coffres")).unwrap();
        let st = AppState::new(dir.clone());
        let mut idx = st.0.index();
        idx.vaults.push(VaultRef { id: "travail".into(), name: "Travail".into(), sync_repo: "moi/sync".into(), sync_path: "travail.cfv".into() });
        idx.vaults.push(VaultRef { id: "local".into(), name: "Local".into(), ..Default::default() });
        st.0.save_index(&idx).unwrap();
        std::fs::write(dir.join("coffres/travail.cfv"), "chiffré").unwrap();
        // Un coffre non synchronisé ne peut pas être caché.
        assert!(enable(&st.0, &[]).is_err());
        let s = enable(&st.0, &["local".into()]).unwrap();
        assert!(s.active);
        assert!(!dir.join("coffres/travail.cfv").exists());
        assert_eq!(st.0.index().vaults.len(), 2);
        let h = restore(&st.0, "travail").unwrap();
        assert_eq!(h.repo, "moi/sync");
        assert!(!status(&st.0).active);
        assert_eq!(*st.0.current.lock().unwrap(), "travail");
        let _ = std::fs::remove_dir_all(dir);
    }
}
