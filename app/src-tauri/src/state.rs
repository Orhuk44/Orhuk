//! État partagé de l'application : coffre déverrouillé, chemin, activité.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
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
    /// Identité personnelle qui a ouvert le coffre partagé courant (synchro
    /// après un changement de clé). Effacée au changement de coffre.
    pub member_identity: Mutex<Option<vault_core::pki::Identity>>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct VaultRef {
    pub id: String,
    pub name: String,
    /// Dépôt et chemin de synchro (sans le jeton), pour le mode voyage.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sync_repo: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sync_path: String,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct VaultIndex {
    pub current: String,
    pub vaults: Vec<VaultRef>,
}

impl Default for VaultIndex {
    fn default() -> Self {
        VaultIndex { current: "principal".into(), vaults: vec![VaultRef { id: "principal".into(), name: "Personnel".into(), ..Default::default() }] }
    }
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

static SHARED: OnceLock<AppState> = OnceLock::new();

impl AppState {
    /// État unique du processus, partagé entre la fenêtre et le service de
    /// remplissage automatique d'Android (qui peut démarrer sans la fenêtre).
    pub fn shared(dir: PathBuf) -> Self {
        SHARED.get_or_init(|| AppState::new(dir)).clone()
    }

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
            member_identity: Mutex::new(None),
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
        *self.member_identity.lock().unwrap() = None;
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

    /// Clés de sécurité FIDO2 (YubiKey…) qui déverrouillent ce coffre sur cet appareil.
    pub fn seckey_path(&self) -> PathBuf {
        match self.current_id().as_str() {
            "principal" => self.dir.join("cles-securite.json"),
            id => self.dir.join("coffres").join(format!("{id}.cles-securite.json")),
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
        let out = f(v);
        crate::travel::note_location(self, v);
        out
    }

    /// Comme `with_vault`, puis chiffre et enregistre.
    pub fn mutate<T>(&self, f: impl FnOnce(&mut UnlockedVault) -> Result<T, String>) -> Result<T, String> {
        self.touch();
        let mut g = self.vault.lock().unwrap();
        let v = g.as_mut().ok_or_else(|| "Coffre verrouillé".to_string())?;
        let out = f(v)?;
        let enc = v.seal().map_err(|e| e.to_string())?;
        self.write_file(&enc)?;
        crate::travel::note_location(self, v);
        drop(g);
        let _ = crate::backup::run(self, false);
        Ok(out)
    }

    /// Déverrouille avec le mot de passe maître (et le code 2FA s'il est activé).
    pub fn unlock_password(&self, password: &str, totp_code: Option<&str>) -> Result<(), String> {
        // Ralentit les tentatives répétées.
        let fails = self.failed_unlocks.load(Ordering::SeqCst);
        if fails >= 3 {
            std::thread::sleep(std::time::Duration::from_secs((fails as u64 - 2).min(30)));
        }
        let enc = self.read_file()?.ok_or("Aucun coffre")?;
        let res = enc.unlock(password).and_then(|v| v.verify_totp(totp_code).map(|_| v));
        match res {
            Ok(mut v) => {
                self.failed_unlocks.store(0, Ordering::SeqCst);
                // Vide la corbeille des éléments de plus de 30 jours.
                if v.data.purge_trash(30 * 24 * 3600 * 1000) > 0 {
                    if let Ok(enc) = v.seal() {
                        let _ = self.write_file(&enc);
                    }
                }
                *self.vault.lock().unwrap() = Some(v);
                self.touch();
                Ok(())
            }
            Err(err) => {
                self.failed_unlocks.fetch_add(1, Ordering::SeqCst);
                Err(err.to_string())
            }
        }
    }

    /// Déverrouille avec le code PIN de l'appareil (3 essais).
    pub fn unlock_pin(&self, pin: &str) -> Result<(), String> {
        let path = self.pin_path();
        let raw = std::fs::read_to_string(&path).map_err(|_| "Code PIN non configuré".to_string())?;
        let mut blob: vault_core::vault::PinBlob = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        match blob.open(pin) {
            Ok(key) => {
                let enc = self.read_file()?.ok_or("Aucun coffre")?;
                let v = enc.unlock_with_data_key(&key).map_err(|e| e.to_string())?;
                blob.attempts_left = 3;
                let _ = std::fs::write(&path, serde_json::to_string(&blob).map_err(|e| e.to_string())?);
                *self.vault.lock().unwrap() = Some(v);
                self.touch();
                Ok(())
            }
            Err(_) => {
                blob.attempts_left = blob.attempts_left.saturating_sub(1);
                if blob.attempts_left == 0 {
                    let _ = std::fs::remove_file(&path);
                    Err("Code PIN incorrect. Trop d'essais : utilise ton mot de passe maître.".into())
                } else {
                    let _ = std::fs::write(&path, serde_json::to_string(&blob).map_err(|e| e.to_string())?);
                    Err(format!("Code PIN incorrect ({} essai(s) restant(s))", blob.attempts_left))
                }
            }
        }
    }

    /// Déverrouille avec la clé de données (empreinte, Windows Hello).
    pub fn unlock_data_key(&self, key: &vault_core::crypto::Key) -> Result<(), String> {
        let enc = self.read_file()?.ok_or("Aucun coffre")?;
        let v = match enc.unlock_with_data_key(key) {
            Ok(v) => v,
            Err(_) => {
                // Mot de passe changé depuis : la clé enregistrée n'est plus valable.
                let _ = std::fs::remove_file(self.bio_path());
                return Err("Le coffre a changé : déverrouille avec ton mot de passe puis réactive l'option".into());
            }
        };
        *self.vault.lock().unwrap() = Some(v);
        self.touch();
        Ok(())
    }

    /// Verrouille si le délai d'inactivité est dépassé (utile quand la fenêtre,
    /// qui fait d'habitude ce travail, n'est pas lancée).
    pub fn lock_if_idle(&self) {
        let idle = self.last_activity.lock().unwrap().elapsed().as_secs();
        let mut g = self.vault.lock().unwrap();
        let limit = g.as_ref().map(|v| v.data.settings.auto_lock_secs).unwrap_or(0);
        if limit > 0 && idle >= limit as u64 {
            *g = None;
        }
    }
}
