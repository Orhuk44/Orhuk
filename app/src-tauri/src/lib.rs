//! Application Coffre-fort (Windows et Android).

mod commands;
#[cfg(desktop)]
mod bridge;
mod state;
mod sync;

use state::AppState;
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let state = AppState::new(dir);
            app.manage(state.clone());
            start_auto_lock(app.handle().clone(), state.clone());
            #[cfg(desktop)]
            {
                bridge::start(state, app.handle().clone());
                register_global_shortcut(app)?;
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
            commands::save_entry,
            commands::delete_entry,
            commands::totp_code,
            commands::copy_field,
            commands::copy_text,
            commands::generate_password,
            commands::generate_passphrase,
            commands::password_strength,
            commands::run_audit,
            commands::import_file,
            commands::import_text,
            commands::export_csv,
            commands::export_backup,
            commands::get_settings,
            commands::set_timers,
            commands::change_master_password,
            commands::totp_setup_begin,
            commands::totp_setup_confirm,
            commands::totp_disable,
            commands::is_desktop,
            sync::sync_now,
            sync::sync_configure,
            sync::sync_disable,
            sync::sync_restore,
            bridge_commands::bridge_info,
            bridge_commands::bridge_new_token,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Coffre-fort");
}

/// Ctrl+Maj+Espace : affiche la fenêtre et ouvre la recherche rapide.
#[cfg(desktop)]
fn register_global_shortcut(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
    let quick = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);
    app.handle().plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(move |app, shortcut, event| {
                if shortcut == &quick && event.state() == ShortcutState::Pressed {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.unminimize();
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                    let _ = app.emit("quick-search", ());
                }
            })
            .build(),
    )?;
    // Si le raccourci est déjà pris par une autre appli, on continue sans lui.
    let _ = app.global_shortcut().register(quick);
    Ok(())
}

/// Verrouille le coffre après la durée d'inactivité réglée.
fn start_auto_lock(app: tauri::AppHandle, state: AppState) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let idle = state.0.last_activity.lock().unwrap().elapsed().as_secs();
        let mut g = state.0.vault.lock().unwrap();
        let limit = g.as_ref().map(|v| v.data.settings.auto_lock_secs).unwrap_or(0);
        if limit > 0 && idle >= limit as u64 && g.is_some() {
            *g = None;
            drop(g);
            let _ = app.emit("vault-locked", ());
        }
    });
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
