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
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl AppState {
    pub fn new(dir: PathBuf) -> Self {
        AppState(Arc::new(Inner {
            dir,
            vault: Mutex::new(None),
            last_activity: Mutex::new(Instant::now()),
            clipboard_gen: AtomicU64::new(0),
            failed_unlocks: AtomicU32::new(0),
            autotype_target: Mutex::new(0),
        }))
    }
}

impl Inner {
    pub fn vault_path(&self) -> PathBuf {
        self.dir.join("coffre.cfv")
    }

    pub fn pin_path(&self) -> PathBuf {
        self.dir.join("pin.json")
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
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let p = self.vault_path();
        let json = enc.to_json().map_err(|e| e.to_string())?;
        if p.exists() {
            for i in (1..3).rev() {
                let from = self.dir.join(format!("coffre.cfv.bak{i}"));
                if from.exists() {
                    let _ = std::fs::rename(&from, self.dir.join(format!("coffre.cfv.bak{}", i + 1)));
                }
            }
            let _ = std::fs::copy(&p, self.dir.join("coffre.cfv.bak1"));
        }
        let tmp = self.dir.join("coffre.cfv.tmp");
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
        Ok(out)
    }
}
