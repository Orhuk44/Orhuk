//! Écriture d'un fichier choisi dans la boîte « Enregistrer sous ».
//! Sur Android, le sélecteur renvoie une adresse `content://` que seul le
//! module fichiers de Tauri sait ouvrir ; sur PC, c'est un chemin normal.

use std::io::Write;
use std::str::FromStr;
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

pub fn write_out(app: &tauri::AppHandle, path: &str, bytes: &[u8]) -> Result<(), String> {
    if !path.starts_with("content://") {
        return std::fs::write(path, bytes).map_err(|e| format!("Écriture impossible : {e}"));
    }
    let fp = FilePath::from_str(path).map_err(|e| e.to_string())?;
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    let mut f = app.fs().open(fp, opts).map_err(|e| format!("Écriture impossible : {e}"))?;
    f.write_all(bytes).map_err(|e| format!("Écriture impossible : {e}"))
}
