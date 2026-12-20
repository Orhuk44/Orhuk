//! Commandes appelées par l'interface.

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use uuid::Uuid;
use vault_core::audit::{self, AuditReport, StrengthReport};
use vault_core::generator::{self, GeneratorOptions, PassphraseOptions};
use vault_core::import::{self, ImportResult};
use vault_core::model::{EntryKind, Settings};
use vault_core::{now_ms, totp, Entry, EntryInput, UnlockedVault};

type R<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[derive(Serialize)]
pub struct Status {
    pub vault_name: String,
    pub vault_count: usize,
    pub exists: bool,
    pub unlocked: bool,
    pub totp_required: bool,
    pub path: String,
    pub pin_enabled: bool,
    pub has_recovery: bool,
    pub has_emergency: bool,
}

#[tauri::command]
pub fn status(state: State<AppState>) -> R<Status> {
    let s = &state.0;
    let file = s.read_file()?;
    let idx = s.index();
    let cur = s.current.lock().unwrap().clone();
    Ok(Status {
        vault_name: idx.vaults.iter().find(|v| v.id == cur).map(|v| v.name.clone()).unwrap_or_else(|| "Personnel".into()),
        vault_count: idx.vaults.len(),
        exists: file.is_some(),
        unlocked: s.vault.lock().unwrap().is_some(),
        totp_required: file.as_ref().map(|f| f.header.totp).unwrap_or(false),
        has_recovery: file.as_ref().map(|f| f.header.has_recovery()).unwrap_or(false),
        has_emergency: file.as_ref().map(|f| f.header.has_emergency()).unwrap_or(false),
        path: s.vault_path().display().to_string(),
        pin_enabled: s.pin_path().exists(),
    })
}

#[tauri::command]
pub async fn create_vault(state: State<'_, AppState>, password: String) -> R<()> {
    let s = state.0.clone();
    if s.read_file()?.is_some() {
        return Err("Un coffre existe déjà".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut v = UnlockedVault::create(&password).map_err(e)?;
        let enc = v.seal().map_err(e)?;
        s.write_file(&enc)?;
        *s.vault.lock().unwrap() = Some(v);
        s.touch();
        Ok(())
    })
    .await
    .map_err(e)?
}

#[tauri::command]
pub async fn unlock(state: State<'_, AppState>, password: String, totp_code: Option<String>) -> R<()> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || s.unlock_password(&password, totp_code.as_deref()))
    .await
    .map_err(e)?
}

#[tauri::command]
pub fn lock(state: State<AppState>) -> R<()> {
    *state.0.vault.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
pub fn touch(state: State<AppState>) {
    state.0.touch();
}

#[derive(Serialize)]
pub struct EntrySummary {
    pub id: Uuid,
    pub kind: EntryKind,
    pub title: String,
    pub username: String,
    pub url: Option<String>,
    pub tags: Vec<String>,
    pub folder: String,
    pub favorite: bool,
    pub has_totp: bool,
    pub modified: i64,
    pub archived: bool,
}

fn summary(x: &Entry) -> EntrySummary {
    EntrySummary {
        id: x.id,
        kind: x.kind.clone(),
        title: x.title.clone(),
        username: x.username.clone(),
        url: x.urls.first().cloned(),
        tags: x.tags.clone(),
        folder: x.folder.clone(),
        favorite: x.favorite,
        has_totp: x.totp.is_some(),
        modified: x.modified,
        archived: x.archived,
    }
}

#[derive(Serialize, Default)]
pub struct Counts {
    pub wifi: usize,
    pub license: usize,
    pub document: usize,
    pub archived: usize,
    pub all: usize,
    pub login: usize,
    pub bookmark: usize,
    pub identity: usize,
    pub card: usize,
    pub note: usize,
    pub ssh: usize,
    pub favorite: usize,
    pub trash: usize,
}

#[derive(Serialize)]
pub struct ListResult {
    pub entries: Vec<EntrySummary>,
    pub tags: Vec<String>,
    pub folders: Vec<String>,
    pub counts: Counts,
    pub total: usize,
}

fn kind_name(k: &EntryKind) -> &'static str {
    match k {
        EntryKind::Login => "login",
        EntryKind::Bookmark => "bookmark",
        EntryKind::Identity => "identity",
        EntryKind::Card => "card",
        EntryKind::Note => "note",
        EntryKind::Ssh => "ssh",
        EntryKind::Wifi => "wifi",
        EntryKind::License => "license",
        EntryKind::Document => "document",
    }
}

/// `kind` : login, bookmark, identity, card, note ou fav ; `folder` inclut les sous-dossiers.
#[tauri::command]
pub fn list_entries(
    state: State<AppState>,
    query: Option<String>,
    kind: Option<String>,
    folder: Option<String>,
    tag: Option<String>,
) -> R<ListResult> {
    state.0.with_vault(|v| {
        let q = query.unwrap_or_default();
        let mut counts = Counts { all: v.data.active().count(), ..Default::default() };
        counts.trash = v.data.entries.len() - counts.all;
        for x in v.data.active() {
            if x.archived {
                counts.archived += 1;
                continue;
            }
            match x.kind {
                EntryKind::Login => counts.login += 1,
                EntryKind::Bookmark => counts.bookmark += 1,
                EntryKind::Identity => counts.identity += 1,
                EntryKind::Card => counts.card += 1,
                EntryKind::Note => counts.note += 1,
                EntryKind::Ssh => counts.ssh += 1,
                EntryKind::Wifi => counts.wifi += 1,
                EntryKind::License => counts.license += 1,
                EntryKind::Document => counts.document += 1,
            }
            if x.favorite {
                counts.favorite += 1;
            }
        }
        counts.all -= counts.archived;
        let mut entries: Vec<EntrySummary> = v
            .data
            .entries
            .iter()
            .filter(|x| x.matches(&q))
            .filter(|x| (kind.as_deref() == Some("trash")) == x.trashed.is_some())
            // Les entrées archivées n'apparaissent que dans la vue « Archivées ».
            .filter(|x| x.trashed.is_some() || (kind.as_deref() == Some("archived")) == x.archived)
            .filter(|x| match kind.as_deref() {
                None | Some("") | Some("all") | Some("trash") | Some("archived") => true,
                Some("fav") => x.favorite,
                Some(k) => kind_name(&x.kind) == k,
            })
            .filter(|x| folder.as_ref().is_none_or(|f| x.folder == *f || x.folder.starts_with(&format!("{f}/"))))
            .filter(|x| tag.as_ref().is_none_or(|t| x.tags.iter().any(|y| y == t)))
            .map(summary)
            .collect();
        entries.sort_by(|a, b| b.favorite.cmp(&a.favorite).then(a.title.to_lowercase().cmp(&b.title.to_lowercase())));
        Ok(ListResult {
            entries,
            tags: v.data.all_tags(),
            folders: v.data.all_folders(),
            total: counts.all,
            counts,
        })
    })
}

/// Ouvre l'adresse d'une entrée dans le navigateur par défaut
/// (l'extension s'occupe ensuite du remplissage).
#[tauri::command]
pub fn open_entry_url(app: AppHandle, state: State<AppState>, id: Uuid) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let url = state.0.with_vault(|v| v.data.get(id).and_then(|x| x.urls.first().cloned()).ok_or_else(|| "Pas d'adresse".to_string()))?;
    let url = if url.contains("://") { url } else { format!("https://{url}") };
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Adresse non prise en charge".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(e)
}

/// L'entrée complète, sans le contenu des pièces jointes (chargé à la demande).
#[tauri::command]
pub fn get_entry(state: State<AppState>, id: Uuid) -> R<Entry> {
    state.0.with_vault(|v| {
        let mut x = v.data.get(id).cloned().ok_or_else(|| "Entrée introuvable".to_string())?;
        for a in x.attachments.iter_mut() {
            a.data.clear();
        }
        // Les clés privées des passkeys ne quittent jamais le cœur.
        for p in x.passkeys.iter_mut() {
            p.private_key.clear();
        }
        Ok(x)
    })
}

#[tauri::command]
pub fn passkey_delete(state: State<AppState>, id: Uuid, credential_id: String) -> R<()> {
    state.0.mutate(|v| {
        let e = v.data.entries.iter_mut().find(|e| e.id == id).ok_or("Entrée introuvable")?;
        let before = e.passkeys.len();
        e.passkeys.retain(|p| p.credential_id != credential_id);
        if e.passkeys.len() == before {
            return Err("Clé d'accès introuvable".into());
        }
        e.modified = now_ms();
        Ok(())
    })
}

#[tauri::command]
pub fn attachment_add(state: State<AppState>, id: Uuid, name: String, mime: String, data_base64: String) -> R<Uuid> {
    state.0.mutate(|v| v.data.add_attachment(id, &name, &mime, data_base64).map_err(e))
}

#[tauri::command]
pub fn attachment_get(state: State<AppState>, id: Uuid, att: Uuid) -> R<String> {
    state.0.with_vault(|v| {
        v.data
            .get(id)
            .and_then(|x| x.attachments.iter().find(|a| a.id == att))
            .map(|a| a.data.clone())
            .ok_or_else(|| "Pièce jointe introuvable".into())
    })
}

#[tauri::command]
pub fn attachment_remove(state: State<AppState>, id: Uuid, att: Uuid) -> R<()> {
    state.0.mutate(|v| v.data.remove_attachment(id, att).map_err(e))
}

#[tauri::command]
pub fn restore_version(state: State<AppState>, id: Uuid, index: usize) -> R<()> {
    state.0.mutate(|v| v.data.restore_version(id, index).map_err(e))
}

#[tauri::command]
pub fn merge_duplicates(state: State<AppState>, ids: Vec<Uuid>) -> R<Uuid> {
    state.0.mutate(|v| v.data.merge_duplicates(&ids).map_err(e))
}

#[tauri::command]
pub fn save_entry(state: State<AppState>, id: Option<Uuid>, input: EntryInput) -> R<Uuid> {
    if input.title.trim().is_empty() {
        return Err("Le titre est obligatoire".into());
    }
    if let Some(t) = &input.totp {
        if !t.trim().is_empty() {
            totp::parse(t).map_err(e)?;
        }
    }
    state.0.mutate(|v| match id {
        Some(id) => v.data.update(id, input).map(|x| x.id).map_err(e),
        None => Ok(v.data.add(input).id),
    })
}

/// Met à la corbeille.
#[tauri::command]
pub fn delete_entry(state: State<AppState>, id: Uuid) -> R<()> {
    state.0.mutate(|v| v.data.trash(id).map_err(e))
}

#[tauri::command]
pub fn restore_entry(state: State<AppState>, id: Uuid) -> R<()> {
    state.0.mutate(|v| v.data.restore(id).map_err(e))
}

#[tauri::command]
pub fn delete_forever(state: State<AppState>, id: Uuid) -> R<()> {
    state.0.mutate(|v| v.data.delete(id).map_err(e))
}

#[tauri::command]
pub fn empty_trash(state: State<AppState>) -> R<usize> {
    state.0.mutate(|v| Ok(v.data.purge_trash(0)))
}

/// Vérifie les mots de passe auprès de Have I Been Pwned par k-anonymat :
/// seuls les 5 premiers caractères de l'empreinte SHA-1 sont envoyés.
#[derive(Serialize)]
pub struct Breach {
    pub id: Uuid,
    pub title: String,
    pub count: u64,
}

#[tauri::command]
pub async fn check_breaches(state: State<'_, AppState>) -> R<Vec<Breach>> {
    use sha1::{Digest, Sha1};
    use std::collections::HashMap;
    let items: Vec<(Uuid, String, String)> = state.0.with_vault(|v| {
        Ok(v.data
            .active()
            .filter(|x| x.kind == EntryKind::Login && !x.password.is_empty())
            .map(|x| (x.id, x.title.clone(), format!("{:X}", Sha1::digest(x.password.as_bytes()))))
            .collect())
    })?;
    let mut by_prefix: HashMap<String, Vec<(Uuid, String, String)>> = HashMap::new();
    for (id, title, hash) in items {
        by_prefix.entry(hash[..5].to_string()).or_default().push((id, title, hash[5..].to_string()));
    }
    let client = reqwest::Client::builder()
        .user_agent("coffre-fort")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(e)?;
    let mut out = Vec::new();
    for (prefix, group) in by_prefix {
        let body = client
            .get(format!("https://api.pwnedpasswords.com/range/{prefix}"))
            .header("Add-Padding", "true")
            .send()
            .await
            .map_err(|err| format!("Have I Been Pwned injoignable : {err}"))?
            .text()
            .await
            .map_err(e)?;
        let counts: HashMap<&str, u64> = body
            .lines()
            .filter_map(|l| l.trim().split_once(':'))
            .map(|(suffix, n)| (suffix, n.parse().unwrap_or(0)))
            .collect();
        for (id, title, suffix) in group {
            if let Some(&n) = counts.get(suffix.as_str()) {
                if n > 0 {
                    out.push(Breach { id, title, count: n });
                }
            }
        }
    }
    out.sort_by(|a, b| b.count.cmp(&a.count));
    Ok(out)
}

#[tauri::command]
pub fn totp_code(state: State<AppState>, id: Uuid) -> R<totp::TotpCode> {
    state.0.with_vault(|v| {
        let x = v.data.get(id).ok_or("Entrée introuvable")?;
        let secret = x.totp.as_ref().ok_or("Pas de 2FA sur cette entrée")?;
        totp::code_at(secret, now_ms() / 1000).map_err(e)
    })
}

/// Copie dans le presse-papier puis l'efface après le délai réglé,
/// seulement si son contenu n'a pas changé entre-temps.
pub fn copy_and_clear(app: &AppHandle, state: &AppState, text: String) -> R<u32> {
    let secs = state
        .0
        .vault
        .lock()
        .unwrap()
        .as_ref()
        .map(|v| v.data.settings.clipboard_clear_secs)
        .unwrap_or(20);
    if !crate::winsys::copy_secret(&text) {
        app.clipboard().write_text(text.clone()).map_err(e)?;
    }
    let gen = state.0.clipboard_gen.fetch_add(1, Ordering::SeqCst) + 1;
    if secs > 0 {
        let app = app.clone();
        let st = state.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(secs as u64));
            if st.0.clipboard_gen.load(Ordering::SeqCst) == gen {
                if app.clipboard().read_text().map(|c| c == text).unwrap_or(false) {
                    let _ = app.clipboard().write_text(String::new());
                }
            }
        });
    }
    Ok(secs)
}

#[tauri::command]
pub fn copy_field(app: AppHandle, state: State<AppState>, id: Uuid, field: String) -> R<u32> {
    let text = state.0.with_vault(|v| {
        let x = v.data.get(id).ok_or("Entrée introuvable")?;
        Ok(match field.as_str() {
            "username" => x.username.clone(),
            "password" => x.password.clone(),
            "url" => x.urls.first().cloned().unwrap_or_default(),
            "notes" => x.notes.clone(),
            f if f.starts_with("identity:") => {
                let i = x.identity.as_ref().ok_or("Pas d'identité")?;
                match &f[9..] {
                    "email" => i.email.clone(),
                    "phone" => i.phone.clone(),
                    "address" => [i.address1.as_str(), i.address2.as_str(), &format!("{} {}", i.postal_code, i.city), i.country.as_str()]
                        .iter()
                        .map(|l| l.trim())
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    "name" => format!("{} {}", i.first_name, i.last_name).trim().to_string(),
                    _ => return Err("Champ inconnu".into()),
                }
            }
            "totp" => totp::code_at(x.totp.as_deref().ok_or("Pas de 2FA")?, now_ms() / 1000).map_err(e)?.code,
            f if f.starts_with("field:") => {
                let i: usize = f[6..].parse().map_err(e)?;
                x.fields.get(i).map(|c| c.value.clone()).ok_or("Champ introuvable")?
            }
            _ => return Err("Champ inconnu".into()),
        })
    })?;
    copy_and_clear(&app, &state, text)
}

#[tauri::command]
pub fn copy_text(app: AppHandle, state: State<AppState>, text: String) -> R<u32> {
    copy_and_clear(&app, &state, text)
}

#[tauri::command]
pub fn generate_password(state: State<AppState>, options: GeneratorOptions, remember: Option<bool>) -> R<String> {
    let p = generator::generate(&options).map_err(e)?;
    if remember == Some(true) {
        remember_generated(&state.0, &p, "");
    }
    Ok(p)
}

#[tauri::command]
pub fn generate_passphrase(options: PassphraseOptions) -> R<String> {
    generator::passphrase(&options).map_err(e)
}

/// Le mot de passe affiché par le générateur vient d'être copié : on le garde.
#[tauri::command]
pub fn gen_remember(state: State<AppState>, password: String) -> R<()> {
    if password.is_empty() {
        return Ok(());
    }
    remember_generated(&state.0, &password, "");
    Ok(())
}

/// Garde le mot de passe généré 30 jours dans le coffre (s'il est ouvert).
pub fn remember_generated(s: &crate::state::Inner, password: &str, site: &str) {
    if s.vault.lock().unwrap().is_some() {
        let _ = s.mutate(|v| {
            v.data.remember_generated(password, site);
            Ok::<_, String>(())
        });
    }
}

#[derive(Serialize)]
pub struct GeneratedItem {
    pub password: String,
    pub at: i64,
    pub site: String,
}

/// Historique du générateur (30 derniers jours).
#[tauri::command]
pub fn gen_history(state: State<AppState>) -> R<Vec<GeneratedItem>> {
    state.0.with_vault(|v| {
        Ok(v.data.recent_generated().into_iter().map(|g| GeneratedItem { password: g.password.clone(), at: g.at, site: g.site.clone() }).collect())
    })
}

#[tauri::command]
pub fn gen_history_clear(state: State<AppState>) -> R<()> {
    state.0.mutate(|v| {
        v.data.generated.clear();
        Ok(())
    })
}

/// QR code de connexion à un réseau Wi-Fi (format reconnu par Android et iPhone).
#[tauri::command]
pub fn wifi_qr(state: State<AppState>, id: Uuid) -> R<String> {
    let text = state.0.with_vault(|v| {
        let x = v.data.get(id).ok_or("Entrée introuvable")?;
        let sec = x
            .fields
            .iter()
            .find(|f| f.name.to_lowercase().contains("sécurité"))
            .map(|f| f.value.to_uppercase())
            .unwrap_or_else(|| "WPA".into());
        Ok::<_, String>(wifi_qr_text(&x.username, &x.password, &sec))
    })?;
    let code = qrcode::QrCode::new(text.as_bytes()).map_err(e)?;
    Ok(code.render::<qrcode::render::svg::Color>().min_dimensions(220, 220).build())
}

pub fn wifi_qr_text(ssid: &str, password: &str, security: &str) -> String {
    let esc = |s: &str| s.chars().flat_map(|c| if "\\;,:\"".contains(c) { vec!['\\', c] } else { vec![c] }).collect::<String>();
    let t = if security.contains("WEP") {
        "WEP"
    } else if password.is_empty() || security.contains("AUCUN") || security.contains("OUVERT") {
        "nopass"
    } else {
        "WPA"
    };
    if t == "nopass" {
        format!("WIFI:T:nopass;S:{};;", esc(ssid))
    } else {
        format!("WIFI:T:{t};S:{};P:{};;", esc(ssid), esc(password))
    }
}

#[tauri::command]
pub fn password_strength(password: String) -> StrengthReport {
    audit::strength(&password)
}

#[tauri::command]
pub fn run_audit(state: State<AppState>) -> R<AuditReport> {
    state.0.with_vault(|v| Ok(audit::audit(&v.data, now_ms())))
}

#[tauri::command]
pub fn import_file(state: State<AppState>, path: String) -> R<ImportResult> {
    let content = std::fs::read_to_string(&path).map_err(|err| format!("Lecture impossible : {err}"))?;
    state.0.mutate(|v| import::import_into(&mut v.data, &content).map_err(e))
}

/// Import depuis un contenu déjà lu par l'interface (utile sur Android).
#[tauri::command]
pub fn import_text(state: State<AppState>, content: String) -> R<ImportResult> {
    state.0.mutate(|v| import::import_into(&mut v.data, &content).map_err(e))
}

#[tauri::command]
pub fn export_csv(app: tauri::AppHandle, state: State<AppState>, path: String) -> R<()> {
    let csv = state.0.with_vault(|v| import::export_csv(&v.data).map_err(e))?;
    crate::files::write_out(&app, &path, csv.as_bytes())
}

/// Export au format standard CXF 1.0 (FIDO Alliance), non chiffré.
#[tauri::command]
pub fn export_cxf(app: tauri::AppHandle, state: State<AppState>, path: String) -> R<()> {
    let now = (vault_core::now_ms() / 1000) as i64;
    let json = state.0.with_vault(|v| vault_core::cxf::export(&v.data, now).map_err(e))?;
    crate::files::write_out(&app, &path, json.as_bytes())
}

#[tauri::command]
pub fn export_backup(app: tauri::AppHandle, state: State<AppState>, path: String) -> R<()> {
    let enc = state.0.with_vault(|v| v.seal().map_err(e))?;
    crate::files::write_out(&app, &path, enc.to_json().map_err(e)?.as_bytes())
}

#[derive(Serialize, Deserialize)]
pub struct PublicSettings {
    pub auto_lock_secs: u32,
    pub clipboard_clear_secs: u32,
    pub totp_enabled: bool,
    pub sync_repo: Option<String>,
    pub sync_path: Option<String>,
    pub last_sync: i64,
    pub hibp_key_set: bool,
}

fn public(s: &Settings) -> PublicSettings {
    PublicSettings {
        auto_lock_secs: s.auto_lock_secs,
        clipboard_clear_secs: s.clipboard_clear_secs,
        totp_enabled: s.unlock_totp_secret.is_some(),
        sync_repo: s.sync.as_ref().map(|x| x.repo.clone()),
        sync_path: s.sync.as_ref().map(|x| x.path.clone()),
        last_sync: s.sync.as_ref().map(|x| x.last_sync).unwrap_or(0),
        hibp_key_set: s.hibp_api_key.is_some(),
    }
}

#[tauri::command]
pub fn set_hibp_key(state: State<AppState>, key: String) -> R<PublicSettings> {
    let key = key.trim().to_string();
    if !key.is_empty() && (key.len() > 64 || !key.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err("Clé API invalide".into());
    }
    state.0.mutate(|v| {
        v.data.settings.hibp_api_key = if key.is_empty() { None } else { Some(key) };
        v.data.settings_modified = now_ms();
        Ok(public(&v.data.settings))
    })
}

#[derive(Serialize)]
pub struct EmailBreach {
    pub name: String,
    pub title: String,
    pub date: String,
    pub data: Vec<String>,
}

#[derive(Serialize)]
pub struct EmailReport {
    pub email: String,
    pub breaches: Vec<EmailBreach>,
}

/// Adresses e-mail du coffre (identifiants et identités), sans doublon.
fn vault_emails(v: &UnlockedVault) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in v.data.active() {
        let mut cands = vec![x.username.clone()];
        if let Some(i) = &x.identity {
            cands.push(i.email.clone());
        }
        for c in cands {
            let c = c.trim().to_lowercase();
            let ok = c.len() <= 254
                && c.split_once('@').map(|(a, d)| !a.is_empty() && d.contains('.') && !d.starts_with('.')).unwrap_or(false)
                && !c.contains(char::is_whitespace);
            if ok && !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out.sort();
    out
}

/// Interroge Have I Been Pwned pour chaque adresse e-mail du coffre
/// (clé API personnelle requise ; les adresses sont envoyées à HIBP).
#[tauri::command]
pub async fn check_email_breaches(state: State<'_, AppState>) -> R<Vec<EmailReport>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Api {
        name: String,
        title: String,
        breach_date: String,
        #[serde(default)]
        data_classes: Vec<String>,
    }
    let (key, emails) = state.0.with_vault(|v| Ok((v.data.settings.hibp_api_key.clone(), vault_emails(v))))?;
    let client = reqwest::Client::builder()
        .user_agent("coffre-fort-gestionnaire")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(e)?;
    let Some(key) = key else {
        return xposedornot(&client, &emails).await;
    };
    let mut out = Vec::new();
    for (i, email) in emails.iter().enumerate() {
        if i > 0 {
            // Offre de base : 10 requêtes par minute.
            tokio_sleep(6_500).await;
        }
        let mut attempt = 0;
        loop {
            let resp = client
                .get(format!("https://haveibeenpwned.com/api/v3/breachedaccount/{}", url_encode(email)))
                .query(&[("truncateResponse", "false")])
                .header("hibp-api-key", &key)
                .send()
                .await
                .map_err(|err| format!("Have I Been Pwned injoignable : {err}"))?;
            match resp.status().as_u16() {
                200 => {
                    let list: Vec<Api> = resp.json().await.map_err(e)?;
                    out.push(EmailReport {
                        email: email.clone(),
                        breaches: list
                            .into_iter()
                            .map(|b| EmailBreach { name: b.name, title: b.title, date: b.breach_date, data: b.data_classes })
                            .collect(),
                    });
                    break;
                }
                404 => {
                    out.push(EmailReport { email: email.clone(), breaches: vec![] });
                    break;
                }
                401 => return Err("Clé API Have I Been Pwned refusée".into()),
                429 if attempt < 3 => {
                    let wait = resp
                        .headers()
                        .get("retry-after")
                        .and_then(|h| h.to_str().ok())
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(7);
                    attempt += 1;
                    tokio_sleep(wait.min(60) * 1000 + 500).await;
                }
                code => return Err(format!("Have I Been Pwned a répondu {code}")),
            }
        }
    }
    Ok(out)
}

/// Service gratuit et sans clé (XposedOrNot, limite : 25 requêtes par heure).
async fn xposedornot(client: &reqwest::Client, emails: &[String]) -> R<Vec<EmailReport>> {
    const MAX: usize = 25;
    if emails.len() > MAX {
        return Err(format!(
            "{} adresses e-mail : le service gratuit en accepte {MAX} par heure. Ajoute une clé Have I Been Pwned pour tout vérifier.",
            emails.len()
        ));
    }
    let mut out = Vec::new();
    for (i, email) in emails.iter().enumerate() {
        if i > 0 {
            tokio_sleep(700).await;
        }
        let resp = client
            .get(format!("https://api.xposedornot.com/v1/check-email/{}", url_encode(email)))
            .send()
            .await
            .map_err(|err| format!("XposedOrNot injoignable : {err}"))?;
        match resp.status().as_u16() {
            200 => {
                let v: serde_json::Value = resp.json().await.map_err(e)?;
                // Réponse : {"breaches": [["Adobe", "LinkedIn"]], ...}
                let mut names: Vec<String> = Vec::new();
                if let Some(arr) = v["breaches"].as_array() {
                    for item in arr {
                        match item {
                            serde_json::Value::Array(inner) => names.extend(inner.iter().filter_map(|x| x.as_str().map(String::from))),
                            serde_json::Value::String(s) => names.push(s.clone()),
                            _ => {}
                        }
                    }
                }
                out.push(EmailReport {
                    email: email.clone(),
                    breaches: names
                        .into_iter()
                        .map(|n| EmailBreach { title: n.clone(), name: n, date: String::new(), data: vec![] })
                        .collect(),
                });
            }
            404 => out.push(EmailReport { email: email.clone(), breaches: vec![] }),
            429 => return Err("Limite du service gratuit atteinte (25 vérifications par heure) : réessaie plus tard".into()),
            code => return Err(format!("XposedOrNot a répondu {code}")),
        }
    }
    Ok(out)
}

async fn tokio_sleep(ms: u64) {
    let (tx, rx) = tauri::async_runtime::channel::<()>(1);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms));
        let _ = tx.blocking_send(());
    });
    let mut rx = rx;
    let _ = rx.recv().await;
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}


#[tauri::command]
pub fn get_settings(state: State<AppState>) -> R<PublicSettings> {
    state.0.with_vault(|v| Ok(public(&v.data.settings)))
}

#[tauri::command]
pub fn set_timers(state: State<AppState>, auto_lock_secs: u32, clipboard_clear_secs: u32) -> R<PublicSettings> {
    state.0.mutate(|v| {
        v.data.settings.auto_lock_secs = auto_lock_secs.min(24 * 3600);
        v.data.settings.clipboard_clear_secs = clipboard_clear_secs.min(600);
        v.data.settings_modified = now_ms();
        Ok(public(&v.data.settings))
    })
}

#[tauri::command]
pub async fn change_master_password(state: State<'_, AppState>, current: String, new_password: String) -> R<()> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let enc = s.read_file()?.ok_or("Aucun coffre")?;
        enc.unlock(&current).map_err(|_| "Mot de passe actuel incorrect".to_string())?;
        s.mutate(|v| v.change_password(&new_password).map_err(e))
    })
    .await
    .map_err(e)?
}

#[derive(Serialize)]
pub struct TotpSetup {
    pub secret: String,
    pub uri: String,
    pub qr_svg: String,
}

#[tauri::command]
pub fn totp_setup_begin() -> R<TotpSetup> {
    let secret = totp::new_secret();
    let uri = totp::provisioning_uri(&secret, "coffre");
    let qr_svg = qr_svg(&uri)?;
    Ok(TotpSetup { secret, uri, qr_svg })
}

#[tauri::command]
pub fn totp_setup_confirm(state: State<AppState>, secret: String, code: String) -> R<()> {
    if !totp::verify(&secret, &code, now_ms() / 1000).map_err(e)? {
        return Err("Code incorrect : vérifie l'heure du téléphone et réessaie".into());
    }
    state.0.mutate(|v| {
        v.data.settings.unlock_totp_secret = Some(secret);
        v.data.settings_modified = now_ms();
        Ok(())
    })
}

#[tauri::command]
pub fn totp_disable(state: State<AppState>, code: String) -> R<()> {
    state.0.mutate(|v| {
        v.verify_totp(Some(&code)).map_err(e)?;
        v.data.settings.unlock_totp_secret = None;
        v.data.settings_modified = now_ms();
        Ok(())
    })
}

#[tauri::command]
pub fn is_desktop() -> bool {
    cfg!(desktop)
}

// --- Clé de récupération (kit d'urgence) --------------------------------------

#[tauri::command]
pub fn recovery_create(state: State<AppState>) -> R<String> {
    state.0.mutate(|v| v.new_recovery_key().map_err(e))
}

/// Accès d'urgence : renvoie une part par proche (à imprimer et remettre).
#[tauri::command]
pub fn emergency_create(state: State<AppState>, threshold: u8, holders: Vec<String>) -> R<Vec<String>> {
    let holders: Vec<String> = holders.into_iter().map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).collect();
    if holders.len() < 2 {
        return Err("Indique au moins deux proches".into());
    }
    state.0.mutate(|v| v.new_emergency_access(threshold, holders).map_err(e))
}

#[tauri::command]
pub fn emergency_info(state: State<AppState>) -> R<Option<vault_core::model::EmergencyInfo>> {
    state.0.with_vault(|v| Ok(v.data.settings.emergency.clone()))
}

#[tauri::command]
pub fn emergency_remove(state: State<AppState>) -> R<()> {
    state.0.mutate(|v| {
        v.remove_emergency_access();
        Ok(())
    })
}

#[tauri::command]
pub fn recovery_remove(state: State<AppState>) -> R<()> {
    state.0.mutate(|v| {
        v.remove_recovery_key();
        Ok(())
    })
}

/// Mot de passe oublié : déverrouille avec la clé de récupération et définit un nouveau mot de passe.
#[tauri::command]
pub async fn recover_and_reset(state: State<'_, AppState>, code: String, new_password: String) -> R<()> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let enc = s.read_file()?.ok_or("Aucun coffre")?;
        // Clé de récupération, ou parts d'accès d'urgence (une par ligne).
        let shares: Vec<String> = code.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        let mut v = if shares.iter().any(|l| l.to_uppercase().starts_with("CF-")) {
            enc.unlock_with_emergency(&shares).map_err(e)?
        } else {
            enc.unlock_with_recovery(&code).map_err(e)?
        };
        v.change_password(&new_password).map_err(e)?;
        let sealed = v.seal().map_err(e)?;
        s.write_file(&sealed)?;
        let _ = std::fs::remove_file(s.pin_path());
        *s.vault.lock().unwrap() = Some(v);
        s.touch();
        Ok(())
    })
    .await
    .map_err(e)?
}

// --- Déverrouillage rapide par code PIN (propre à l'appareil) -----------------

#[tauri::command]
pub async fn pin_set(state: State<'_, AppState>, pin: String) -> R<()> {
    let s = state.0.clone();
    let key = s.with_vault(|v| Ok(v.data_key().clone()))?;
    tauri::async_runtime::spawn_blocking(move || {
        let blob = vault_core::vault::PinBlob::new(&pin, &key).map_err(e)?;
        std::fs::write(s.pin_path(), serde_json::to_string(&blob).map_err(e)?).map_err(e)
    })
    .await
    .map_err(e)?
}

#[tauri::command]
pub fn pin_clear(state: State<AppState>) -> R<()> {
    let _ = std::fs::remove_file(state.0.pin_path());
    Ok(())
}

#[tauri::command]
pub async fn unlock_pin(state: State<'_, AppState>, pin: String) -> R<()> {
    let s = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || s.unlock_pin(&pin))
    .await
    .map_err(e)?
}

/// Lit un QR code dans une image (capture d'écran d'un QR 2FA ou de transfert).
#[tauri::command]
pub fn decode_qr_image(data_base64: String) -> R<String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data_base64.trim()).map_err(e)?;
    let img = image::load_from_memory(&bytes).map_err(|err| format!("Image illisible : {err}"))?.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(img);
    for grid in prepared.detect_grids() {
        if let Ok((_, content)) = grid.decode() {
            return Ok(content);
        }
    }
    Err("Aucun QR code trouvé dans l'image".into())
}

/// Rendu SVG d'un QR code (fond blanc).
pub fn qr_svg(text: &str) -> R<String> {
    let qr = qrcode::QrCode::new(text.as_bytes()).map_err(e)?;
    Ok(qr
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .dark_color(qrcode::render::svg::Color("#000000"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

// --- Coffres multiples ---------------------------------------------------------

#[derive(Serialize)]
pub struct VaultInfo {
    pub id: String,
    pub name: String,
    pub exists: bool,
}

#[derive(Serialize)]
pub struct VaultList {
    pub current: String,
    pub vaults: Vec<VaultInfo>,
}

#[tauri::command]
pub fn vault_list(state: State<AppState>) -> VaultList {
    let s = &state.0;
    let idx = s.index();
    let current = s.current.lock().unwrap().clone();
    let vaults = idx
        .vaults
        .iter()
        .map(|v| {
            let path = if v.id == "principal" { s.dir.join("coffre.cfv") } else { s.dir.join("coffres").join(format!("{}.cfv", v.id)) };
            VaultInfo { id: v.id.clone(), name: v.name.clone(), exists: path.exists() }
        })
        .collect();
    VaultList { current, vaults }
}

#[tauri::command]
pub fn vault_select(state: State<AppState>, id: String) -> R<()> {
    state.0.select(&id)
}

/// Ajoute un coffre vide et le sélectionne (l'écran de création s'affiche ensuite).
#[tauri::command]
pub fn vault_add(state: State<AppState>, name: String) -> R<String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Donne un nom au coffre".into());
    }
    let mut idx = state.0.index();
    let id = Uuid::new_v4().simple().to_string()[..12].to_string();
    idx.vaults.push(crate::state::VaultRef { id: id.clone(), name, ..Default::default() });
    state.0.save_index(&idx)?;
    state.0.select(&id)?;
    Ok(id)
}

#[tauri::command]
pub fn vault_rename(state: State<AppState>, id: String, name: String) -> R<()> {
    let mut idx = state.0.index();
    let v = idx.vaults.iter_mut().find(|v| v.id == id).ok_or("Coffre inconnu")?;
    v.name = name.trim().to_string();
    state.0.save_index(&idx)
}

/// Retire un coffre de la liste ; son fichier est déplacé dans « coffres/retires ».
#[tauri::command]
pub fn vault_remove(state: State<AppState>, id: String) -> R<()> {
    if id == "principal" {
        return Err("Le coffre principal ne peut pas être retiré".into());
    }
    let s = &state.0;
    let mut idx = s.index();
    idx.vaults.retain(|v| v.id != id);
    let file = s.dir.join("coffres").join(format!("{id}.cfv"));
    if file.exists() {
        let dest = s.dir.join("coffres").join("retires");
        std::fs::create_dir_all(&dest).map_err(e)?;
        std::fs::rename(&file, dest.join(format!("{id}-{}.cfv", now_ms()))).map_err(e)?;
    }
    let _ = std::fs::remove_file(s.dir.join("coffres").join(format!("{id}.pin.json")));
    if *s.current.lock().unwrap() == id {
        idx.current = "principal".into();
        s.save_index(&idx)?;
        s.select("principal")?;
    } else {
        s.save_index(&idx)?;
    }
    Ok(())
}

/// Ouvre la page de la dernière version publiée dans le navigateur.
#[tauri::command]
pub fn open_releases(app: AppHandle) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url("https://github.com/Orhuk44/Orhuk/releases/latest", None::<&str>).map_err(e)
}

#[tauri::command]
pub async fn import_kdbx(state: State<'_, AppState>, data_base64: String, password: String, keyfile_base64: Option<String>) -> R<ImportResult> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let bytes = b64.decode(data_base64.trim()).map_err(e)?;
    if bytes.len() > 50 * 1024 * 1024 {
        return Err("Fichier trop gros".into());
    }
    let keyfile = match keyfile_base64.filter(|k| !k.trim().is_empty()) {
        Some(k) => Some(b64.decode(k.trim()).map_err(e)?),
        None => None,
    };
    state.0.mutate(|v| import::import_kdbx_with(&mut v.data, &bytes, &password, keyfile.as_deref()).map_err(e))
}


#[cfg(test)]
mod tests_wifi {
    #[test]
    fn wifi_text() {
        assert_eq!(super::wifi_qr_text("Maison", "a;b", "WPA2"), "WIFI:T:WPA;S:Maison;P:a\\;b;;");
        assert_eq!(super::wifi_qr_text("Café", "", ""), "WIFI:T:nopass;S:Café;;");
    }
}
