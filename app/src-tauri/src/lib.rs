//! Application Coffre-fort (Windows et Android).

mod autofill;
mod android_passkey;
mod autoupdate;
mod autotype;
mod commands;
mod winsys;
#[cfg(desktop)]
mod bridge;
mod state;
mod backup;
mod biometric;
mod share;
mod sshagent;
mod sync;
mod ux;
mod prefs;
mod diag;
mod files;
mod travel;
mod identity;
mod securitykey;
mod cli;
mod sharing;

use state::AppState;
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_fs::init());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_autostart::init(
        tauri_plugin_autostart::MacosLauncher::LaunchAgent,
        Some(vec!["--minimized"]),
    ));
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init()).plugin(tauri_plugin_biometric::init());
    builder
        .setup(|app| {
            #[cfg(windows)]
            autoupdate::cleanup_old_exe();
            let dir = data_dir(app)?;
            std::fs::create_dir_all(&dir)?;
            diag::init(&dir);
            let state = AppState::shared(dir);
            app.manage(state.clone());
            start_auto_lock(app.handle().clone(), state.clone());
            #[cfg(desktop)]
            {
                sshagent::autostart(state.clone(), app.handle().clone());
                bridge::start(state.clone(), app.handle().clone());
                hotkeys::register(app)?;
                build_tray(app)?;
                close_to_tray(app, state.clone());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::status,
            commands::create_vault,
            commands::unlock,
            commands::lock,
            commands::touch,
            commands::list_entries,
            commands::open_entry_url,
            commands::get_entry,
            commands::passkey_delete,
            commands::attachment_add,
            commands::attachment_get,
            commands::attachment_remove,
            commands::restore_version,
            commands::merge_duplicates,
            commands::save_entry,
            commands::delete_entry,
            commands::restore_entry,
            commands::delete_forever,
            commands::empty_trash,
            commands::check_breaches,
            commands::check_email_breaches,
            commands::set_hibp_key,
            share::share_entry,
            share::share_link,
            commands::open_releases,
            commands::import_kdbx,
            autoupdate::update_info,
            autoupdate::download_update,
            autoupdate::apply_update,
            backup::backup_get,
            backup::backup_set,
            backup::backup_now,
            sync::restore_file,
            autofill::autofill_status,
            sharing::identity_info,
            sharing::identity_fingerprint,
            sharing::sharing_status,
            sharing::member_add,
            sharing::member_remove,
            sharing::vault_open_with_identity,
            sharing::delayed_add,
            sharing::delayed_remove,
            sharing::delayed_requests,
            sharing::delayed_open,
            sharing::shared_join,
            cli::cli_status,
            cli::cli_revoke,
            cli::cli_log_clear,
            securitykey::seckey_status,
            securitykey::seckey_add,
            securitykey::seckey_remove,
            securitykey::unlock_seckey,
            autofill::passkey_provider_settings,
            autofill::autofill_settings,
            autofill::autofill_browsers,
            autofill::autofill_browser_open,
            biometric::bio_status,
            biometric::bio_enable,
            biometric::bio_disable,
            biometric::unlock_bio,
            sshagent::ssh_agent_status,
            sshagent::ssh_agent_set,
            commands::totp_code,
            commands::copy_field,
            commands::copy_text,
            commands::generate_password,
            commands::generate_passphrase,
            commands::gen_history,
            commands::gen_remember,
            commands::gen_history_clear,
            commands::wifi_qr,
            commands::password_strength,
            commands::run_audit,
            commands::import_file,
            commands::import_text,
            commands::export_csv,
            commands::export_cxf,
            commands::export_backup,
            commands::get_settings,
            commands::set_timers,
            commands::change_master_password,
            commands::totp_setup_begin,
            commands::totp_setup_confirm,
            commands::totp_disable,
            commands::is_desktop,
            commands::vault_list,
            commands::vault_select,
            commands::vault_add,
            commands::vault_rename,
            commands::vault_remove,
            commands::decode_qr_image,
            sync::sync_transfer_qr,
            commands::recovery_create,
            commands::recovery_remove,
            commands::emergency_create,
            commands::emergency_info,
            commands::emergency_remove,
            commands::recover_and_reset,
            commands::pin_set,
            commands::pin_clear,
            commands::unlock_pin,
            sync::sync_now,
            sync::sync_configure,
            sync::sync_disable,
            sync::sync_restore,
            bridge_commands::bridge_info,
            bridge_commands::bridge_new_token,
            autotype::autotype_entry,
            autotype::autotype_candidates,
            ux::entries_bulk,
            ux::clipboard_clear,
            ux::favicon,
            ux::favicon_clear,
            ux::show_main,
            ux::hide_mini,
            ux::fix_begin,
            ux::fix_commit,
            ux::launch_action,
            prefs::prefs_get,
            prefs::prefs_set,
            shortcuts_set,
            travel::travel_status,
            travel::travel_enable,
            travel::travel_restore,
            identity::alias_settings_get,
            identity::alias_settings_set,
            identity::alias_create,
            identity::tfa_missing,
            identity::ssh_generate,
            diag::diag_log,
            diag::diag_get,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Coffre-fort");
}

/// Raccourcis globaux (personnalisables dans les Réglages) :
/// recherche rapide (Ctrl+Maj+Espace) et saisie automatique (Ctrl+Alt+A).
#[cfg(desktop)]
pub mod hotkeys {
    use super::*;
    use std::str::FromStr;
    use std::sync::Mutex;
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

    pub const QUICK_DEFAULT: &str = "Ctrl+Shift+Space";
    pub const AUTOTYPE_DEFAULT: &str = "Ctrl+Alt+A";
    static CURRENT: Mutex<Option<(Shortcut, Shortcut)>> = Mutex::new(None);

    pub fn parse(text: &str) -> Result<Shortcut, String> {
        let s = Shortcut::from_str(text.trim()).map_err(|_| format!("Raccourci invalide : « {text} » (exemple : Ctrl+Shift+Space)"))?;
        if s.mods.is_empty() {
            return Err("Le raccourci doit contenir Ctrl, Alt, Maj ou Win".into());
        }
        Ok(s)
    }

    pub fn register(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
        app.handle().plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let Some((quick, autotype)) = *CURRENT.lock().unwrap() else { return };
                    if shortcut == &quick {
                        super::show_main(app);
                        let _ = app.emit("quick-search", ());
                    } else if shortcut == &autotype {
                        autotype::on_hotkey(app);
                    }
                })
                .build(),
        )?;
        let p = prefs::load(&app.state::<AppState>().0);
        let quick = parse(&p.quick_shortcut).or_else(|_| parse(QUICK_DEFAULT))?;
        let autotype = parse(&p.autotype_shortcut).or_else(|_| parse(AUTOTYPE_DEFAULT))?;
        apply(app.handle(), quick, autotype);
        Ok(())
    }

    /// Remplace les raccourcis enregistrés. Si l'un est déjà pris par une autre
    /// appli, on continue sans lui.
    pub fn apply(app: &tauri::AppHandle, quick: Shortcut, autotype: Shortcut) -> Vec<String> {
        let gs = app.global_shortcut();
        if let Some((q, a)) = CURRENT.lock().unwrap().take() {
            let _ = gs.unregister(q);
            let _ = gs.unregister(a);
        }
        let mut busy = Vec::new();
        if gs.register(quick).is_err() {
            busy.push(quick.into_string());
        }
        if gs.register(autotype).is_err() {
            busy.push(autotype.into_string());
        }
        *CURRENT.lock().unwrap() = Some((quick, autotype));
        busy
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn parses_captured_shortcuts() {
            assert_eq!(super::parse("Ctrl+Shift+Space").unwrap(), super::parse(super::QUICK_DEFAULT).unwrap());
            assert!(super::parse("Ctrl+Alt+A").is_ok());
            assert!(super::parse("Alt+Shift+F5").is_ok());
            assert!(super::parse("Super+Digit1").is_ok() || super::parse("Super+1").is_ok());
            assert!(super::parse("A").is_err(), "sans modificateur");
            assert!(super::parse("Ctrl+Banane").is_err());
        }
    }
}

#[derive(serde::Serialize)]
pub struct ShortcutsInfo {
    pub quick: String,
    pub autotype: String,
    pub busy: Vec<String>,
}

/// Change les raccourcis globaux (vide = valeur par défaut).
#[tauri::command]
fn shortcuts_set(app: tauri::AppHandle, state: tauri::State<AppState>, quick: String, autotype: String) -> Result<ShortcutsInfo, String> {
    #[cfg(desktop)]
    {
        let quick = if quick.trim().is_empty() { hotkeys::QUICK_DEFAULT.to_string() } else { quick.trim().to_string() };
        let autotype = if autotype.trim().is_empty() { hotkeys::AUTOTYPE_DEFAULT.to_string() } else { autotype.trim().to_string() };
        let (q, a) = (hotkeys::parse(&quick)?, hotkeys::parse(&autotype)?);
        if q == a {
            return Err("Les deux raccourcis doivent être différents".into());
        }
        let busy = hotkeys::apply(&app, q, a);
        let mut p = prefs::load(&state.0);
        p.quick_shortcut = quick.clone();
        p.autotype_shortcut = autotype.clone();
        prefs::store(&state.0, &p)?;
        Ok(ShortcutsInfo { quick, autotype, busy })
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, state, quick, autotype);
        Err("Indisponible sur mobile".into())
    }
}

/// La croix range l'app dans la zone de notification (l'extension continue
/// de fonctionner) ; « Quitter » reste dans le menu de l'icône.
#[cfg(desktop)]
fn close_to_tray(app: &mut tauri::App, state: AppState) {
    let Some(w) = app.get_webview_window("main") else { return };
    let w2 = w.clone();
    let handle = app.handle().clone();
    w.on_window_event(move |ev| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
            let mut p = prefs::load(&state.0);
            if !p.close_to_tray {
                return;
            }
            api.prevent_close();
            let _ = w2.hide();
            if !p.close_hint_shown {
                use tauri_plugin_notification::NotificationExt;
                let _ = handle
                    .notification()
                    .builder()
                    .title("Coffre-fort reste ouvert")
                    .body("Il continue de remplir tes mots de passe depuis la zone de notification. Pour le fermer vraiment : clic droit sur l'icône › Quitter.")
                    .show();
                p.close_hint_shown = true;
                let _ = prefs::store(&state.0, &p);
            }
        }
    });
}

/// Affiche la fenêtre principale au premier plan.
#[cfg(desktop)]
pub fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Verrouille le coffre après la durée d'inactivité réglée.
fn start_auto_lock(app: tauri::AppHandle, state: AppState) {
    std::thread::spawn(move || {
      let mut last_tick = std::time::SystemTime::now();
      loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        // Un saut d'horloge de plus de 20 s signifie que l'ordinateur sortait de veille.
        let now = std::time::SystemTime::now();
        let slept = now.duration_since(last_tick).map(|d| d.as_secs() > 20).unwrap_or(false);
        last_tick = now;
        let idle = state.0.last_activity.lock().unwrap().elapsed().as_secs();
        let mut g = state.0.vault.lock().unwrap();
        let limit = g.as_ref().map(|v| v.data.settings.auto_lock_secs).unwrap_or(0);
        let idle_lock = limit > 0 && idle >= limit as u64;
        let system_lock = g.is_some() && (slept || winsys::session_locked());
        if (idle_lock || system_lock) && g.is_some() {
            *g = None;
            drop(g);
            let _ = app.emit("vault-locked", ());
        }
      }
    });
}

/// Mode portable : si un fichier `portable.txt` est à côté de l'exécutable,
/// le coffre est rangé dans un dossier `donnees` à côté de lui (clé USB).
fn data_dir(app: &tauri::App) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        if exe_dir.join("portable.txt").exists() {
            return Ok(exe_dir.join("donnees"));
        }
    }
    Ok(app.path().app_data_dir()?)
}

/// Icône dans la zone de notification : ouvrir, verrouiller, quitter.
#[cfg(desktop)]
fn build_tray(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::with_id(app, "open", "Ouvrir Coffre-fort", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", "Recherche rapide", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Verrouiller", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &mini, &lock, &quit])?;
    let show = |app: &tauri::AppHandle| {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    };
    TrayIconBuilder::new()
        .icon(app.default_window_icon().cloned().ok_or("icône manquante")?)
        .tooltip("Coffre-fort")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => show(app),
            "mini" => ux::toggle_mini(app, None),
            "lock" => {
                let st = app.state::<AppState>();
                *st.0.vault.lock().unwrap() = None;
                let _ = app.emit("vault-locked", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            // Clic gauche : mini-fenêtre de recherche ; double-clic : fenêtre principale.
            match event {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, position, .. } => {
                    ux::toggle_mini(tray.app_handle(), Some((position.x, position.y)));
                }
                TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => show(tray.app_handle()),
                _ => {}
            }
        })
        .build(app)?;
    // Lancé au démarrage de Windows : on reste dans la zone de notification.
    if std::env::args().any(|a| a == "--minimized") {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
        }
    }
    Ok(())
}

/// Commandes de l'extension navigateur (inertes sur mobile).
mod bridge_commands {
    use crate::state::AppState;
    use tauri::State;

    #[derive(serde::Serialize)]
    pub struct BridgeInfo {
        pub available: bool,
        pub port: u16,
        pub token: Option<String>,
    }

    #[tauri::command]
    pub fn bridge_info(state: State<AppState>) -> BridgeInfo {
        #[cfg(desktop)]
        {
            BridgeInfo { available: true, port: crate::bridge::PORT, token: crate::bridge::read_token(&state.0) }
        }
        #[cfg(not(desktop))]
        {
            let _ = state;
            BridgeInfo { available: false, port: 0, token: None }
        }
    }

    #[tauri::command]
    pub fn bridge_new_token(state: State<AppState>) -> Result<String, String> {
        #[cfg(desktop)]
        {
            crate::bridge::new_token(&state.0)
        }
        #[cfg(not(desktop))]
        {
            let _ = state;
            Err("Indisponible sur mobile".into())
        }
    }
}
