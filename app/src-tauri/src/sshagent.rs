#![cfg_attr(not(windows), allow(dead_code))]
//! Agent SSH : les clés SSH du coffre servent directement à `ssh`, `git`… sans
//! fichier de clé sur le disque. Sous Windows, il écoute sur le tube nommé
//! d'OpenSSH (`\\.\pipe\openssh-ssh-agent`) ; le service « OpenSSH Authentication
//! Agent » de Windows doit donc être arrêté. Rien n'est servi coffre verrouillé.

use crate::state::Inner;
use ssh_key::{PrivateKey, Signature};
use std::sync::atomic::{AtomicBool, Ordering};

pub static ENABLED: AtomicBool = AtomicBool::new(false);
pub static RUNNING: AtomicBool = AtomicBool::new(false);

const FAILURE: u8 = 5;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;

pub struct AgentKey {
    pub blob: Vec<u8>,
    pub comment: String,
    pub key: PrivateKey,
}

/// Clés SSH du coffre déverrouillé (déchiffrées avec la phrase de passe d'un champ personnalisé).
pub fn load_keys(s: &Inner) -> Vec<AgentKey> {
    let g = s.vault.lock().unwrap();
    let Some(v) = g.as_ref() else { return vec![] };
    let mut out = Vec::new();
    for e in v.data.active().filter(|e| e.kind == vault_core::model::EntryKind::Ssh) {
        let Ok(mut key) = PrivateKey::from_openssh(e.password.trim()) else { continue };
        if key.is_encrypted() {
            let pass = e.fields.iter().find(|f| {
                let n = f.name.to_lowercase();
                n.contains("phrase") || n.contains("passphrase") || n.contains("mot de passe")
            });
            match pass.and_then(|p| key.decrypt(p.value.as_bytes()).ok()) {
                Some(k) => key = k,
                None => continue,
            }
        }
        let Ok(blob) = key.public_key().to_bytes() else { continue };
        out.push(AgentKey { blob, comment: e.title.clone(), key });
    }
    out
}

fn put_string(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
    out.extend_from_slice(b);
}

fn read_string<'a>(buf: &mut &'a [u8]) -> Option<&'a [u8]> {
    if buf.len() < 4 {
        return None;
    }
    let n = u32::from_be_bytes(buf[..4].try_into().ok()?) as usize;
    if buf.len() < 4 + n {
        return None;
    }
    let s = &buf[4..4 + n];
    *buf = &buf[4 + n..];
    Some(s)
}

/// Traite un message de l'agent (sans l'en-tête de longueur) et renvoie la réponse.
/// `on_sign` est appelé avec le nom de la clé utilisée.
pub fn handle(msg: &[u8], keys: &[AgentKey], on_sign: &dyn Fn(&str)) -> Vec<u8> {
    let mut out = Vec::new();
    match msg.first().copied() {
        Some(REQUEST_IDENTITIES) => {
            out.push(IDENTITIES_ANSWER);
            out.extend_from_slice(&(keys.len() as u32).to_be_bytes());
            for k in keys {
                put_string(&mut out, &k.blob);
                put_string(&mut out, k.comment.as_bytes());
            }
        }
        Some(SIGN_REQUEST) => {
            let mut rest = &msg[1..];
            let (Some(blob), Some(data)) = (read_string(&mut rest), read_string(&mut rest)) else {
                return vec![FAILURE];
            };
            let Some(k) = keys.iter().find(|k| k.blob == blob) else { return vec![FAILURE] };
            let sig: Signature = match signature::Signer::try_sign(&k.key, data) {
                Ok(s) => s,
                Err(_) => return vec![FAILURE],
            };
            let mut sig_blob = Vec::new();
            if ssh_encoding::Encode::encode(&sig, &mut sig_blob).is_err() {
                return vec![FAILURE];
            }
            on_sign(&k.comment);
            out.push(SIGN_RESPONSE);
            put_string(&mut out, &sig_blob);
        }
        _ => out.push(FAILURE),
    }
    out
}

/// Boucle de dialogue sur une connexion (messages préfixés par leur longueur).
pub fn serve_stream<S: std::io::Read + std::io::Write>(mut st: S, s: &Inner, on_sign: &dyn Fn(&str)) {
    loop {
        let mut len = [0u8; 4];
        if st.read_exact(&mut len).is_err() {
            return;
        }
        let n = u32::from_be_bytes(len) as usize;
        if n == 0 || n > 256 * 1024 {
            return;
        }
        let mut msg = vec![0u8; n];
        if st.read_exact(&mut msg).is_err() {
            return;
        }
        let keys = if ENABLED.load(Ordering::SeqCst) { load_keys(s) } else { vec![] };
        let resp = handle(&msg, &keys, on_sign);
        let mut framed = (resp.len() as u32).to_be_bytes().to_vec();
        framed.extend_from_slice(&resp);
        if st.write_all(&framed).is_err() || st.flush().is_err() {
            return;
        }
    }
}

#[cfg(windows)]
mod pipe {
    use std::io::{Read, Write};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{FlushFileBuffers, ReadFile, WriteFile, PIPE_ACCESS_DUPLEX};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };

    pub struct Pipe(pub HANDLE);
    unsafe impl Send for Pipe {}

    impl Read for Pipe {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let mut n = 0u32;
            let ok = unsafe { ReadFile(self.0, buf.as_mut_ptr(), buf.len() as u32, &mut n, std::ptr::null_mut()) };
            if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(n as usize) }
        }
    }
    impl Write for Pipe {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let mut n = 0u32;
            let ok = unsafe { WriteFile(self.0, buf.as_ptr(), buf.len() as u32, &mut n, std::ptr::null_mut()) };
            if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(n as usize) }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            unsafe { FlushFileBuffers(self.0) };
            Ok(())
        }
    }
    impl Drop for Pipe {
        fn drop(&mut self) {
            unsafe {
                DisconnectNamedPipe(self.0);
                CloseHandle(self.0);
            }
        }
    }

    /// Crée une instance du tube ; `first` exige d'en être le seul propriétaire.
    pub fn create(first: bool) -> Option<Pipe> {
        const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
        let name: Vec<u16> = r"\\.\pipe\openssh-ssh-agent".encode_utf16().chain(std::iter::once(0)).collect();
        let open_mode = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
        let h = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                std::ptr::null(),
            )
        };
        if h == INVALID_HANDLE_VALUE { None } else { Some(Pipe(h)) }
    }

    pub fn wait(p: &Pipe) -> bool {
        let ok = unsafe { ConnectNamedPipe(p.0, std::ptr::null_mut()) };
        ok != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED
    }
}

/// Démarre l'écoute (une fois). Renvoie une erreur si le tube est déjà pris.
pub fn start(state: crate::state::AppState, app: tauri::AppHandle) -> Result<(), String> {
    if RUNNING.load(Ordering::SeqCst) {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let Some(mut next) = pipe::create(true) else {
            return Err("Le tube de l'agent SSH est déjà utilisé : arrête le service Windows « OpenSSH Authentication Agent » (services.msc), puis réessaie.".into());
        };
        RUNNING.store(true, Ordering::SeqCst);
        std::thread::spawn(move || loop {
            if !pipe::wait(&next) {
                continue;
            }
            let conn = next;
            next = match pipe::create(false) {
                Some(p) => p,
                None => {
                    RUNNING.store(false, Ordering::SeqCst);
                    return;
                }
            };
            let st = state.clone();
            let app = app.clone();
            std::thread::spawn(move || {
                serve_stream(conn, &st.0, &|name| notify_use(&app, name));
            });
        });
        return Ok(());
    }
    #[allow(unreachable_code)]
    {
        let _ = (state, app);
        Err("L'agent SSH n'est disponible que sous Windows".into())
    }
}

#[allow(dead_code)]
fn notify_use(app: &tauri::AppHandle, name: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title("Clé SSH utilisée").body(format!("« {name} » vient de signer une connexion.")).show();
}

fn flag_path(s: &Inner) -> std::path::PathBuf {
    s.dir.join("agent-ssh.txt")
}

pub fn autostart(state: crate::state::AppState, app: tauri::AppHandle) {
    if flag_path(&state.0).exists() {
        ENABLED.store(true, Ordering::SeqCst);
        let _ = start(state, app);
    }
}

#[derive(serde::Serialize)]
pub struct AgentStatus {
    pub supported: bool,
    pub enabled: bool,
    pub running: bool,
    pub keys: usize,
}

#[tauri::command]
pub fn ssh_agent_status(state: tauri::State<crate::state::AppState>) -> AgentStatus {
    AgentStatus {
        supported: cfg!(windows),
        enabled: ENABLED.load(Ordering::SeqCst),
        running: RUNNING.load(Ordering::SeqCst),
        keys: load_keys(&state.0).len(),
    }
}

#[tauri::command]
pub fn ssh_agent_set(app: tauri::AppHandle, state: tauri::State<crate::state::AppState>, enabled: bool) -> Result<AgentStatus, String> {
    if enabled {
        start(state.inner().clone(), app)?;
        std::fs::write(flag_path(&state.0), "1").map_err(|e| e.to_string())?;
    } else {
        let _ = std::fs::remove_file(flag_path(&state.0));
    }
    ENABLED.store(enabled, Ordering::SeqCst);
    Ok(ssh_agent_status(state))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Teste le protocole avec les vrais outils OpenSSH (ssh-add, ssh-keygen) via un socket Unix.
    #[test]
    fn with_openssh_tools() {
        if std::process::Command::new("ssh-keygen").arg("-?").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("agent-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let kp = dir.join("k");
        std::process::Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "phrase", "-C", "test", "-f"]).arg(&kp).status().unwrap();
        let pem = std::fs::read_to_string(&kp).unwrap();
        let state = crate::state::AppState::new(dir.clone());
        let mut v = vault_core::UnlockedVault::create_with("motdepasse-test", vault_core::KdfParams::new_default()).unwrap();
        v.data.add(vault_core::EntryInput {
            kind: vault_core::model::EntryKind::Ssh,
            title: "Serveur".into(),
            password: pem,
            fields: vec![vault_core::model::CustomField { name: "Phrase de passe".into(), value: "phrase".into(), hidden: true }],
            ..Default::default()
        });
        *state.0.vault.lock().unwrap() = Some(v);
        ENABLED.store(true, Ordering::SeqCst);
        let sock = dir.join("agent.sock");
        let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let st = state.clone();
        std::thread::spawn(move || {
            for c in listener.incoming().flatten() {
                let st = st.clone();
                std::thread::spawn(move || serve_stream(c, &st.0, &|_| {}));
            }
        });
        let list = std::process::Command::new("ssh-add").arg("-L").env("SSH_AUTH_SOCK", &sock).output().unwrap();
        let listed = String::from_utf8_lossy(&list.stdout);
        assert!(listed.contains("ssh-ed25519") && listed.contains("Serveur"), "{listed}");
        // Signature d'un fichier avec la clé de l'agent, puis vérification.
        let pubf = dir.join("k.pub");
        let msg = dir.join("msg.txt");
        std::fs::write(&msg, "bonjour").unwrap();
        let out = std::process::Command::new("ssh-keygen")
            .args(["-Y", "sign", "-n", "file", "-f"])
            .arg(&pubf)
            .arg(&msg)
            .env("SSH_AUTH_SOCK", &sock)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(dir.join("msg.txt.sig").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
