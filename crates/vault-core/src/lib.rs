//! Coeur du coffre-fort : chiffrement, modèle de données, import/export,
//! générateur, audit, TOTP et fusion pour la synchronisation.

pub mod audit;
pub mod crypto;
pub mod cxf;
pub mod pki;
pub mod error;
pub mod generator;
pub mod import;
pub mod merge;
pub mod model;
pub mod passkey;
pub mod shamir;
pub mod totp;
pub mod vault;

pub use error::{Error, Result};
pub use model::{Entry, EntryInput, VaultData};
pub use vault::{EncryptedVault, KdfParams, UnlockedVault};

/// Horodatage courant en millisecondes depuis l'époque Unix.
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
