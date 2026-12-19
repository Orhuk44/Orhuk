//! État partagé de l'application : coffre déverrouillé, chemin, activité.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use vault_core::{EncryptedVault, UnlockedVault};

pub struct Inner {
    pub dir: PathBuf,
    pub vault: Mutex<Option<UnlockedVault>>,
    pub last_activity: Mutex<Instant>,
    pub clipboard_gen: AtomicU64,
    pub failed_unlocks: AtomicU32,
    /// Fenêtre où taper lors d'une saisie automatique (Windows).
    pub autotype_target: Mutex<isize>,
    /// Coffre sélectionné (« principal » ou identifiant d'un coffre secondaire).
    pub current: Mutex<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct VaultRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct VaultIndex {
    pub current: String,
    pub vaults: Vec<VaultRef>,
}

impl Default for VaultIndex {
    fn default() -> Self {
        VaultIndex { current: "principal".into(), vaults: vec![VaultRef { id: "principal".into(), name: "Personnel".into() }] }
    }
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl AppState {
    pub fn new(dir: PathBuf) -> Self {
        let current = std::fs::read_to_string(dir.join("coffres.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<VaultIndex>(&s).ok())
            .map(|i| i.current)
            .unwrap_or_else(|| "principal".into());
        AppState(Arc::new(Inner {
            dir,
            current: Mutex::new(current),
            vault: Mutex::new(None),
            last_activity: Mutex::new(Instant::now()),
            clipboard_gen: AtomicU64::new(0),
            failed_unlocks: AtomicU32::new(0),
            autotype_target: Mutex::new(0),
        }))
    }
}

impl Inner {
    fn current_id(&self) -> String {
        self.current.lock().unwrap().clone()
    }

    pub fn vault_path(&self) -> PathBuf {
        match self.current_id().as_str() {
            "principal" => self.dir.join("coffre.cfv"),
            id => self.dir.join("coffres").join(format!("{id}.cfv")),
        }
    }

    pub fn index(&self) -> VaultIndex {
        std::fs::read_to_string(self.dir.join("coffres.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_index(&self, idx: &VaultIndex) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        std::fs::write(self.dir.join("coffres.json"), serde_json::to_string_pretty(idx).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    }

    /// Change de coffre (verrouille le coffre ouvert).
    pub fn select(&self, id: &str) -> Result<(), String> {
        let mut idx = self.index();
        if !idx.vaults.iter().any(|v| v.id == id) {
            return Err("Coffre inconnu".into());
        }
        *self.vault.lock().unwrap() = None;
        *self.current.lock().unwrap() = id.to_string();
        idx.current = id.to_string();
        self.save_index(&idx)
    }

    pub fn pin_path(&self) -> PathBuf {
        match self.current_id().as_str() {
            "principal" => self.dir.join("pin.json"),
            id => self.dir.join("coffres").join(format!("{id}.pin.json")),
        }
    }

    /// Déverrouillage par Windows Hello ou empreinte (propre à l'appareil).
    pub fn bio_path(&self) -> PathBuf {
        match self.current_id().as_str() {
            "principal" => self.dir.join("biometrie.json"),
            id => self.dir.join("coffres").join(format!("{id}.biometrie.json")),
        }
    }

    pub fn touch(&self) {
        *self.last_activity.lock().unwrap() = Instant::now();
    }

    pub fn read_file(&self) -> Result<Option<EncryptedVault>, String> {
        let p = self.vault_path();
        if !p.exists() {
            return Ok(None);
        }
        let s = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        EncryptedVault::from_json(&s).map(Some).map_err(|e| e.to_string())
    }

    /// Écriture atomique + rotation de 3 sauvegardes.
    pub fn write_file(&self, enc: &EncryptedVault) -> Result<(), String> {
        let p = self.vault_path();
        let parent = p.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let json = enc.to_json().map_err(|e| e.to_string())?;
        if p.exists() {
            for i in (1..3).rev() {
                let from = parent.join(format!("{name}.bak{i}"));
                if from.exists() {
                    let _ = std::fs::rename(&from, parent.join(format!("{name}.bak{}", i + 1)));
                }
            }
            let _ = std::fs::copy(&p, parent.join(format!("{name}.bak1")));
        }
        let tmp = parent.join(format!("{name}.tmp"));
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
    }

    /// Exécute une fonction sur le coffre déverrouillé.
    pub fn with_vault<T>(&self, f: impl FnOnce(&mut UnlockedVault) -> Result<T, String>) -> Result<T, String> {
        self.touch();
        let mut g = self.vault.lock().unwrap();
        let v = g.as_mut().ok_or_else(|| "Coffre verrouillé".to_string())?;
        f(v)
    }

    /// Comme `with_vault`, puis chiffre et enregistre.
    pub fn mutate<T>(&self, f: impl FnOnce(&mut UnlockedVault) -> Result<T, String>) -> Result<T, String> {
        self.touch();
        let mut g = self.vault.lock().unwrap();
        let v = g.as_mut().ok_or_else(|| "Coffre verrouillé".to_string())?;
        let out = f(v)?;
        let enc = v.seal().map_err(|e| e.to_string())?;
        self.write_file(&enc)?;
        drop(g);
        let _ = crate::backup::run(self, false);
        Ok(out)
    }
}
