//! Commandes de confort de l'interface : actions groupées, effacement du
//! presse-papier, logos des sites et mini-fenêtre de la zone de notification.

use crate::state::AppState;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use uuid::Uuid;
use vault_core::now_ms;

type R<T> = Result<T, String>;

/// Applique une même action à plusieurs entrées : `move` (valeur = dossier),
/// `trash`, `restore`, `delete`, `favorite` (valeur « 1 » ou « 0 »), `tag`
/// (ajoute le tag) ou `untag`. Renvoie le nombre d'entrées touchées.
#[tauri::command]
pub fn entries_bulk(state: State<AppState>, ids: Vec<Uuid>, action: String, value: Option<String>) -> R<usize> {
    bulk(&state, &ids, &action, value.as_deref().unwrap_or(""))
}

pub fn bulk(state: &AppState, ids: &[Uuid], action: &str, value: &str) -> R<usize> {
    let value = value.trim().trim_matches('/').to_string();
    if matches!(action, "tag" | "untag") && value.is_empty() {
        return Err("Indique le nom du tag".into());
    }
    state.0.mutate(|v| {
        let mut n = 0;
        for id in ids {
            let done = match action {
                "trash" => v.data.trash(*id).is_ok(),
                "restore" => v.data.restore(*id).is_ok(),
                "delete" => v.data.delete(*id).is_ok(),
                "archive" => v.data.get(*id).is_some_and(|x| !x.archived) && v.data.set_archived(*id, true).is_ok(),
                "unarchive" => v.data.get(*id).is_some_and(|x| x.archived) && v.data.set_archived(*id, false).is_ok(),
                "move" | "favorite" | "tag" | "untag" => {
                    let Some(x) = v.data.entries.iter_mut().find(|x| x.id == *id) else { continue };
                    let changed = match action {
                        "move" => std::mem::replace(&mut x.folder, value.clone()) != value,
                        "favorite" => std::mem::replace(&mut x.favorite, value == "1") != (value == "1"),
                        "tag" if !x.tags.contains(&value) => {
                            x.tags.push(value.clone());
                            true
                        }
                        "untag" => {
                            let before = x.tags.len();
                            x.tags.retain(|t| *t != value);
                            before != x.tags.len()
                        }
                        _ => false,
                    };
                    if changed {
                        x.modified = now_ms();
                    }
                    changed
                }
                _ => return Err(format!("Action inconnue : {action}")),
            };
            if done {
                n += 1;
            }
        }
        Ok(n)
    })
}

/// Adresse de la page « changer de mot de passe » d'un site (norme
/// `/.well-known/change-password`, redirigée par les sites qui la prennent en charge).
pub fn change_password_url(url: &str) -> Option<String> {
    let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    if host.is_empty() {
        return None;
    }
    Some(format!("https://{host}/.well-known/change-password"))
}

#[derive(serde::Serialize)]
pub struct FixStart {
    pub password: String,
    pub opened: bool,
}

/// « Corriger en 1 clic » : génère un mot de passe fort, le copie et ouvre la
/// page de changement du site. Rien n'est modifié dans le coffre avant
/// `fix_commit`, pour ne pas perdre l'ancien mot de passe si l'utilisateur abandonne.
#[tauri::command]
pub fn fix_begin(app: AppHandle, state: State<AppState>, id: Uuid) -> R<FixStart> {
    use tauri_plugin_opener::OpenerExt;
    let url = state.0.with_vault(|v| Ok(v.data.get(id).ok_or("Entrée introuvable")?.urls.first().cloned()))?;
    let password = vault_core::generator::generate(&Default::default()).map_err(|e| e.to_string())?;
    crate::commands::copy_and_clear(&app, &state, password.clone())?;
    let site = url.as_deref().and_then(vault_core::model::host_of).unwrap_or_default();
    crate::commands::remember_generated(&state.0, &password, &site);
    let opened = match url.as_deref().and_then(change_password_url) {
        Some(u) => app.opener().open_url(u, None::<&str>).is_ok(),
        None => false,
    };
    Ok(FixStart { password, opened })
}

/// Enregistre le nouveau mot de passe une fois changé sur le site (l'ancien
/// reste dans l'historique de l'entrée).
#[tauri::command]
pub fn fix_commit(state: State<AppState>, id: Uuid, password: String) -> R<()> {
    if password.is_empty() {
        return Err("Mot de passe vide".into());
    }
    state.0.mutate(|v| {
        let x = v.data.get(id).ok_or("Entrée introuvable")?;
        let input = vault_core::EntryInput { password, ..x.to_input() };
        v.data.update(id, input).map(|_| ()).map_err(|e| e.to_string())
    })
}

/// Action demandée par le widget ou la tuile Android (« search »), lue une seule fois.
#[tauri::command]
pub fn launch_action(state: State<AppState>) -> Option<String> {
    let f = state.0.dir.join("action.txt");
    let a = std::fs::read_to_string(&f).ok()?;
    let _ = std::fs::remove_file(&f);
    let a = a.trim().to_string();
    (a == "search").then_some(a)
}

/// Efface tout de suite le presse-papier (bouton « Effacer maintenant »).
#[tauri::command]
pub fn clipboard_clear(app: AppHandle, state: State<AppState>) -> R<()> {
    state.0.clipboard_gen.fetch_add(1, Ordering::SeqCst);
    app.clipboard().write_text(String::new()).map_err(|e| e.to_string())
}

/// Nom d'hôte acceptable pour aller chercher un logo : pas d'adresse IP,
/// pas de machine locale, uniquement lettres, chiffres, points et tirets.
pub fn valid_host(host: &str) -> bool {
    let h = host.trim_end_matches('.');
    h.len() <= 253
        && h.contains('.')
        && h.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && !h.split('.').next_back().unwrap_or("").chars().all(|c| c.is_ascii_digit())
        && !h.ends_with(".local")
        && !h.ends_with(".localhost")
        && !h.ends_with(".internal")
}

/// Cherche l'adresse de l'icône dans la page d'accueil (`<link rel="icon">`,
/// de préférence `apple-touch-icon`, plus grande).
pub fn icon_href(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut best: Option<(u8, String)> = None;
    let mut i = 0;
    while let Some(p) = lower[i..].find("<link") {
        let start = i + p;
        let end = lower[start..].find('>').map(|e| start + e).unwrap_or(lower.len());
        let tag = &html[start..end];
        let ltag = &lower[start..end];
        i = end;
        let Some(rel) = attr(ltag, tag, "rel") else { continue };
        let rel = rel.to_ascii_lowercase();
        let score = if rel.contains("apple-touch-icon") {
            3
        } else if rel.split_whitespace().any(|r| r == "icon") {
            if ltag.contains(".svg") {
                1
            } else {
                2
            }
        } else {
            continue;
        };
        if let Some(href) = attr(ltag, tag, "href") {
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, href));
            }
        }
    }
    best.map(|(_, h)| h.replace("&amp;", "&"))
}

fn attr(ltag: &str, tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(p) = ltag[from..].find(name) {
        let at = from + p;
        from = at + name.len();
        let before_ok = at == 0 || ltag.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = ltag[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let vstart = ltag.len() - rest.len() + 1;
        let raw = tag[vstart..].trim_start();
        let (q, body) = match raw.chars().next()? {
            '"' => ('"', &raw[1..]),
            '\'' => ('\'', &raw[1..]),
            _ => (' ', raw),
        };
        let end = body.find(|c: char| c == q || (q == ' ' && (c == '>' || c.is_whitespace()))).unwrap_or(body.len());
        return Some(body[..end].trim().to_string());
    }
    None
}

fn resolve(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        href.to_string()
    } else if let Some(rest) = href.strip_prefix("//") {
        format!("https://{rest}")
    } else if href.starts_with('/') {
        format!("{base}{href}")
    } else {
        format!("{base}/{href}")
    }
}

fn mime_of(bytes: &[u8], ctype: &str) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        Some("image/x-icon")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if ctype.contains("svg") || String::from_utf8_lossy(&bytes[..bytes.len().min(300)]).contains("<svg") {
        Some("image/svg+xml")
    } else {
        None
    }
}

async fn fetch_icon(host: &str) -> Option<String> {
    use base64::Engine;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::limited(4))
        .user_agent("Mozilla/5.0 (Coffre-fort)")
        .build()
        .ok()?;
    let base = format!("https://{host}");
    let mut candidates = Vec::new();
    if let Ok(r) = client.get(&base).send().await {
        let final_base = {
            let u = r.url();
            format!("{}://{}", u.scheme(), u.host_str().unwrap_or(host))
        };
        if let Ok(text) = r.text().await {
            if let Some(h) = icon_href(&text[..text.len().min(200_000)]) {
                candidates.push(resolve(&final_base, &h));
            }
        }
    }
    candidates.push(format!("{base}/favicon.ico"));
    for url in candidates {
        if !url.starts_with("https://") {
            continue;
        }
        let Ok(r) = client.get(&url).send().await else { continue };
        if !r.status().is_success() {
            continue;
        }
        let ctype = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let Ok(bytes) = r.bytes().await else { continue };
        if bytes.len() < 40 || bytes.len() > 300_000 {
            continue;
        }
        if let Some(m) = mime_of(&bytes, &ctype) {
            return Some(format!("data:{m};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)));
        }
    }
    None
}

/// Logo d'un site, mis en cache sur l'appareil (fichier nommé par une
/// empreinte du nom de domaine). Renvoie une adresse `data:` ou rien.
#[tauri::command]
pub async fn favicon(state: State<'_, AppState>, host: String) -> R<Option<String>> {
    use sha2::{Digest, Sha256};
    let host = host.trim().trim_start_matches("www.").to_ascii_lowercase();
    if !valid_host(&host) {
        return Ok(None);
    }
    let dir = state.0.dir.join("logos");
    let hash: String = Sha256::digest(host.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect();
    let file = dir.join(hash);
    if let Ok(meta) = std::fs::metadata(&file) {
        let fresh = meta.modified().ok().and_then(|m| m.elapsed().ok()).map(|d| d.as_secs() < 30 * 86400).unwrap_or(false);
        if let Ok(s) = std::fs::read_to_string(&file) {
            if s.starts_with("data:") {
                return Ok(Some(s));
            }
            if fresh {
                return Ok(None); // « pas de logo », retenté après 30 jours
            }
        }
    }
    let got = fetch_icon(&host).await;
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&file, got.as_deref().unwrap_or("none"));
    Ok(got)
}

/// Supprime les logos mis en cache.
#[tauri::command]
pub fn favicon_clear(state: State<AppState>) -> R<()> {
    let _ = std::fs::remove_dir_all(state.0.dir.join("logos"));
    Ok(())
}

/// Depuis la mini-fenêtre : affiche la fenêtre principale (et cache la mini).
#[tauri::command]
pub fn show_main(app: AppHandle, search: Option<bool>) {
    #[cfg(desktop)]
    {
        use tauri::{Emitter, Manager};
        if let Some(m) = app.get_webview_window("mini") {
            let _ = m.hide();
        }
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
        if search.unwrap_or(false) {
            let _ = app.emit("quick-search", ());
        }
    }
    #[cfg(not(desktop))]
    let _ = (app, search);
}

/// Cache la mini-fenêtre (Échap ou après une copie).
#[tauri::command]
pub fn hide_mini(app: AppHandle) {
    #[cfg(desktop)]
    {
        use tauri::Manager;
        if let Some(m) = app.get_webview_window("mini") {
            let _ = m.hide();
        }
    }
    #[cfg(not(desktop))]
    let _ = app;
}

/// Ouvre ou ferme la mini-fenêtre près de l'icône de la zone de notification.
#[cfg(desktop)]
pub fn toggle_mini(app: &AppHandle, at: Option<(f64, f64)>) {
    use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
    const W: f64 = 360.0;
    const H: f64 = 480.0;
    let win = match app.get_webview_window("mini") {
        Some(w) => {
            if w.is_visible().unwrap_or(false) {
                let _ = w.hide();
                return;
            }
            w
        }
        None => {
            let Ok(w) = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html#mini".into()))
                .title("Coffre-fort")
                .inner_size(W, H)
                .resizable(false)
                .decorations(false)
                .skip_taskbar(true)
                .always_on_top(true)
                .visible(false)
                .build()
            else {
                return;
            };
            let w2 = w.clone();
            w.on_window_event(move |ev| {
                if let tauri::WindowEvent::Focused(false) = ev {
                    let _ = w2.hide();
                }
            });
            w
        }
    };
    // Position : au-dessus du clic (barre des tâches en bas), sans sortir de l'écran.
    if let (Some((x, y)), Ok(Some(mon))) = (at, win.current_monitor()) {
        let scale = mon.scale_factor();
        let (mw, mh) = (mon.size().width as f64, mon.size().height as f64);
        let (mx, my) = (mon.position().x as f64, mon.position().y as f64);
        let (w, h) = (W * scale, H * scale);
        let px = (x - w / 2.0).clamp(mx + 8.0, mx + mw - w - 8.0);
        let py = if y > my + mh / 2.0 { y - h - 12.0 } else { y + 12.0 };
        let _ = win.set_position(tauri::PhysicalPosition::new(px, py.clamp(my, my + mh - h)));
    }
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit_to("mini", "mini-shown", ());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_urls() {
        assert_eq!(change_password_url("https://www.amazon.fr/ap/signin?x=1").as_deref(), Some("https://www.amazon.fr/.well-known/change-password"));
        assert_eq!(change_password_url("github.com").as_deref(), Some("https://github.com/.well-known/change-password"));
        assert_eq!(change_password_url("androidapp://com.x"), None);
    }

    #[test]
    fn hosts() {
        assert!(valid_host("github.com"));
        assert!(valid_host("accounts.google.fr"));
        assert!(!valid_host("localhost"));
        assert!(!valid_host("192.168.1.1"));
        assert!(!valid_host("nas.local"));
        assert!(!valid_host("evil.com/../x"));
        assert!(!valid_host("a b.com"));
    }

    #[test]
    fn icon_links() {
        let html = r#"<head><link rel="stylesheet" href="/a.css"><link rel="shortcut icon" href="/fav.ico"><LINK REL='apple-touch-icon' sizes="180x180" HREF='/apple.png'></head>"#;
        assert_eq!(icon_href(html).as_deref(), Some("/apple.png"));
        assert_eq!(icon_href(r#"<link href="https://cdn.x/i.png" rel=icon>"#).as_deref(), Some("https://cdn.x/i.png"));
        assert_eq!(icon_href("<p>rien</p>"), None);
        assert_eq!(resolve("https://a.com", "/i.png"), "https://a.com/i.png");
        assert_eq!(resolve("https://a.com", "//cdn.b/i.png"), "https://cdn.b/i.png");
    }

    #[test]
    fn bulk_actions() {
        let dir = std::env::temp_dir().join(format!("cf-bulk-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let st = AppState::new(dir.clone());
        let v = vault_core::UnlockedVault::create_with("motdepasse-test-1", vault_core::KdfParams::new_default()).unwrap();
        *st.0.vault.lock().unwrap() = Some(v);
        let ids: Vec<Uuid> = st
            .0
            .mutate(|v| {
                Ok((0..3)
                    .map(|i| v.data.add(vault_core::EntryInput { title: format!("E{i}"), ..Default::default() }).id)
                    .collect())
            })
            .unwrap();
        assert_eq!(bulk(&st, &ids[..2], "move", "Travail/Banque/").unwrap(), 2);
        assert_eq!(bulk(&st, &ids, "favorite", "1").unwrap(), 3);
        assert_eq!(bulk(&st, &ids, "tag", "perso").unwrap(), 3);
        assert_eq!(bulk(&st, &ids, "tag", "perso").unwrap(), 0);
        assert_eq!(bulk(&st, &ids[2..], "trash", "").unwrap(), 1);
        st.0.with_vault(|v| {
            let e0 = v.data.get(ids[0]).unwrap();
            assert_eq!(e0.folder, "Travail/Banque");
            assert!(e0.favorite && e0.tags == vec!["perso".to_string()]);
            assert!(v.data.get(ids[2]).unwrap().trashed.is_some());
            Ok(())
        })
        .unwrap();
        assert!(bulk(&st, &ids, "tag", " ").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
