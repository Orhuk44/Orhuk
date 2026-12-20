//! Mise à jour automatique, sans retélécharger l'app à la main.
//!
//! - Windows installé (NSIS/MSI) : plugin updater de Tauri, piloté par l'interface.
//! - Windows portable : le nouvel exe est téléchargé, sa signature vérifiée, puis il
//!   prend la place de l'ancien (Windows permet de renommer un exe en cours
//!   d'exécution). La nouvelle version démarre au prochain lancement.
//! - Android : le nouvel APK est téléchargé et vérifié, puis l'installeur d'Android
//!   s'ouvre (Android demande toujours une confirmation pour une app hors Play Store).
//!
//! Chaque fichier est signé par la CI avec la clé de mise à jour de Tauri ; la clé
//! publique est celle de `plugins.updater.pubkey` dans tauri.conf.json.

use base64::Engine;
use serde::Serialize;
use tauri::AppHandle;

type R<T> = Result<T, String>;

const REPO: &str = "Orhuk44/Orhuk";

#[derive(Serialize)]
pub struct UpdateInfo {
    /// Comment cette copie se met à jour : "installer", "portable", "android" ou "none".
    pub mode: &'static str,
    pub current: String,
    pub latest: Option<String>,
    pub url: Option<String>,
}

/// Version installée par l'installeur Windows (NSIS ou MSI) plutôt que l'exe portable ?
fn installed_copy() -> bool {
    if !cfg!(windows) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let Some(dir) = exe.parent() else { return false };
    dir.join("uninstall.exe").exists() || dir.to_string_lossy().to_lowercase().contains("program files")
}

fn mode() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(windows) {
        if installed_copy() { "installer" } else { "portable" }
    } else {
        "none"
    }
}

fn parse_version(v: &str) -> Option<[u64; 3]> {
    let mut out = [0u64; 3];
    let mut parts = v.split('.');
    for slot in out.iter_mut() {
        let p = parts.next()?;
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = p.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn client() -> R<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("coffre-fort-gestionnaire")
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())
}

/// Dernière version publiée (dépôt public).
#[tauri::command]
pub async fn update_info(app: AppHandle) -> R<UpdateInfo> {
    let current = app.package_info().version.to_string();
    let mut info = UpdateInfo { mode: mode(), current, latest: None, url: None };
    let c = client()?;
    if let Ok(r) = c
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
    {
        if r.status().is_success() {
            if let Ok(v) = r.json::<serde_json::Value>().await {
                info.latest = v["tag_name"].as_str().map(|t| t.trim_start_matches('v').to_string());
                info.url = v["html_url"].as_str().filter(|u| u.starts_with("https://github.com/")).map(String::from);
            }
        }
    }
    Ok(info)
}

fn decode_b64_text(s: &str) -> R<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(s.trim())
        .map_err(|_| "Signature illisible".to_string())?;
    String::from_utf8(bytes).map_err(|_| "Signature illisible".to_string())
}

/// Vérifie `data` avec une signature produite par `tauri signer sign`.
fn verify_with(pubkey_b64: &str, data: &[u8], sig_b64: &str) -> R<()> {
    let pk = minisign_verify::PublicKey::decode(&decode_b64_text(pubkey_b64)?)
        .map_err(|_| "Clé publique de mise à jour invalide".to_string())?;
    let sig = minisign_verify::Signature::decode(&decode_b64_text(sig_b64)?)
        .map_err(|_| "Signature illisible".to_string())?;
    pk.verify(data, &sig, true)
        .map_err(|_| "Signature invalide : le fichier téléchargé n'a pas été publié par Coffre-fort".to_string())
}

fn pubkey(app: &AppHandle) -> R<String> {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .map(String::from)
        .ok_or_else(|| "Clé publique de mise à jour absente".to_string())
}

/// Télécharge un fichier de la Release `version` et sa signature, puis vérifie.
async fn fetch_verified(app: &AppHandle, version: &str, asset: &str, magic: &[u8]) -> R<Vec<u8>> {
    let c = client()?;
    let base = format!("https://github.com/{REPO}/releases/download/v{version}/{asset}");
    let get = |url: String| {
        let c = c.clone();
        async move {
            let r = c.get(&url).send().await.map_err(|e| format!("Téléchargement impossible : {e}"))?;
            if !r.status().is_success() {
                return Err(format!("Fichier introuvable sur GitHub ({})", r.status()));
            }
            r.bytes().await.map(|b| b.to_vec()).map_err(|e| format!("Téléchargement interrompu : {e}"))
        }
    };
    let sig = get(format!("{base}.sig")).await.map_err(|e| format!("{e} : cette version n'a pas de fichier signé pour la mise à jour automatique"))?;
    let sig = String::from_utf8(sig).map_err(|_| "Signature illisible".to_string())?;
    let data = get(base).await?;
    if !data.starts_with(magic) {
        return Err("Le fichier téléchargé n'est pas valide".into());
    }
    verify_with(&pubkey(app)?, &data, &sig)?;
    Ok(data)
}

/// Mise à jour déjà préparée par ce processus : (version, exe à relancer).
static STAGED: std::sync::Mutex<Option<(String, std::path::PathBuf)>> = std::sync::Mutex::new(None);

/// Télécharge, vérifie et prépare la version `version`.
/// Portable : l'exe est remplacé (actif au prochain lancement).
/// Android : l'APK est rangé dans le cache, prêt pour `apply_update`.
#[tauri::command]
pub async fn download_update(app: AppHandle, version: String) -> R<String> {
    let current = app.package_info().version.to_string();
    if !is_newer(&version, &current) {
        return Err(format!("Coffre-fort {current} est déjà à jour"));
    }
    if let Some((v, _)) = STAGED.lock().unwrap().as_ref() {
        if *v == version {
            return Ok(version);
        }
    }
    match mode() {
        "portable" => {
            let data = fetch_verified(&app, &version, "Coffre-fort-portable.exe", b"MZ").await?;
            let exe = replace_exe(&data)?;
            *STAGED.lock().unwrap() = Some((version.clone(), exe));
            Ok(version)
        }
        "android" => {
            let data = fetch_verified(&app, &version, "Coffre-fort.apk", b"PK\x03\x04").await?;
            let path = apk_path()?;
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, &data).map_err(|e| e.to_string())?;
            *STAGED.lock().unwrap() = Some((version.clone(), path));
            Ok(version)
        }
        "installer" => Err("La version installée se met à jour avec l'installeur intégré".into()),
        _ => Err("Mise à jour automatique indisponible sur ce système".into()),
    }
}

/// Termine la mise à jour préparée : relance l'exe (portable) ou ouvre
/// l'installeur d'Android. Renvoie "ok", ou "permission" si Android demande
/// d'abord d'autoriser l'installation d'applications.
#[tauri::command]
pub fn apply_update(app: AppHandle) -> R<String> {
    let staged = STAGED.lock().unwrap().clone();
    let Some((_, path)) = staged else { return Err("Aucune mise à jour prête".into()) };
    #[cfg(target_os = "android")]
    {
        let _ = &app;
        return install_apk(&path);
    }
    #[allow(unreachable_code)]
    {
        std::process::Command::new(&path).spawn().map_err(|e| format!("Relance impossible : {e}"))?;
        app.exit(0);
        Ok("ok".into())
    }
}

/// Préfixe des anciens exe gardés le temps que le processus se termine.
const OLD_SUFFIX: &str = ".ancienne-version";

/// Remplace l'exe en cours d'exécution par `data`, renvoie son chemin.
fn replace_exe(data: &[u8]) -> R<std::path::PathBuf> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Dossier de l'app introuvable")?.to_path_buf();
    let name = exe.file_name().ok_or("Nom de l'app introuvable")?.to_string_lossy().to_string();
    let tmp = dir.join(format!("{name}.maj"));
    std::fs::write(&tmp, data).map_err(|e| format!("Écriture impossible dans {} : {e}", dir.display()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let old = dir.join(format!("{name}{OLD_SUFFIX}-{stamp}"));
    if let Err(e) = std::fs::rename(&exe, &old) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Remplacement impossible : {e}"));
    }
    if let Err(e) = std::fs::rename(&tmp, &exe) {
        let _ = std::fs::rename(&old, &exe);
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Remplacement impossible : {e}"));
    }
    Ok(exe)
}

/// Au démarrage : supprime les anciens exe laissés par une mise à jour portable.
pub fn cleanup_old_exe() {
    let Ok(exe) = std::env::current_exe() else { return };
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name()) else { return };
    let prefix = format!("{}{OLD_SUFFIX}", name.to_string_lossy());
    let tmp = format!("{}.maj", name.to_string_lossy());
    if let Ok(rd) = std::fs::read_dir(dir) {
        for f in rd.flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            if n.starts_with(&prefix) || n == tmp {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
}

#[cfg(target_os = "android")]
fn apk_path() -> R<std::path::PathBuf> {
    let dir = crate::autofill::with_android(|env, activity| {
        let f = env.call_method(activity, "getCacheDir", "()Ljava/io/File;", &[])?.l()?;
        let s = env.call_method(&f, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?;
        let s: String = env.get_string(&jni::objects::JString::from(s))?.into();
        Ok(s)
    })?;
    Ok(std::path::PathBuf::from(dir).join("maj").join("Coffre-fort.apk"))
}

#[cfg(not(target_os = "android"))]
fn apk_path() -> R<std::path::PathBuf> {
    Err("Disponible seulement sur Android".into())
}

/// Ouvre l'installeur d'Android (voir app/android/java/UpdateInstaller.kt).
#[cfg(target_os = "android")]
fn install_apk(path: &std::path::Path) -> R<String> {
    let path = path.to_string_lossy().to_string();
    crate::autofill::with_android(|env, activity| {
        // Les classes de l'app ne sont visibles que par le class loader de l'activité.
        let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("fr.orhuk.coffrefort.UpdateInstaller")?;
        let cls = env
            .call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[(&name).into()])?
            .l()?;
        let cls = jni::objects::JClass::from(cls);
        let p = env.new_string(&path)?;
        let r = env
            .call_static_method(
                &cls,
                "install",
                "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                &[activity.into(), (&p).into()],
            )?
            .l()?;
        let r: String = env.get_string(&jni::objects::JString::from(r))?.into();
        Ok(r)
    })
    .and_then(|r| if r == "ok" || r == "permission" { Ok(r) } else { Err(format!("Installation impossible : {r}")) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("2.1.0", "2.0.9"));
        assert!(is_newer("10.0.0", "9.9.9"));
        assert!(!is_newer("2.0.2", "2.0.2"));
        assert!(!is_newer("2.0.1", "2.0.2"));
        assert!(!is_newer("2.1.0/../x", "2.0.0"));
        assert!(!is_newer("2.1", "2.0.0"));
        assert!(!is_newer("2.1.0-beta", "2.0.0"));
    }

    #[test]
    fn signature() {
        // Paire de clés de test générée avec `tauri signer generate` (sans mot de passe).
        let pk = include_str!("../tests/maj/cle.pub").trim();
        let sig = include_str!("../tests/maj/fichier.txt.sig").trim();
        let data = include_bytes!("../tests/maj/fichier.txt");
        verify_with(pk, data, sig).unwrap();
        let mut bad = data.to_vec();
        bad[0] ^= 1;
        assert!(verify_with(pk, &bad, sig).is_err());
        // La clé de production refuse un fichier signé par une autre clé.
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let prod = conf["plugins"]["updater"]["pubkey"].as_str().unwrap();
        assert!(verify_with(prod, data, sig).is_err());
    }
}
