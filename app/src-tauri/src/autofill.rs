//! Remplissage automatique dans les applications Android.
//!
//! Le service Android (Kotlin, `CoffreAutofillService`) et sa fenêtre de choix
//! (`AutofillActivity`) appellent une seule fonction native, `AutofillBridge.call`,
//! avec le nom d'une opération et ses paramètres en JSON. La réponse est un JSON
//! `{"ok": …}` ou `{"err": "message"}`.
//!
//! L'état du coffre est celui de l'application (`AppState::shared`) : un
//! déverrouillage depuis le remplissage déverrouille aussi l'application, et
//! inversement. Le service peut démarrer sans la fenêtre : le verrouillage
//! automatique est alors vérifié à chaque appel.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use crate::state::AppState;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use uuid::Uuid;
use vault_core::crypto::Key;
use vault_core::model::{Entry, EntryInput, EntryKind};

fn summary(e: &Entry) -> Value {
    let site = e.domains().into_iter().find(|d| !d.contains("androidapp")).unwrap_or_default();
    json!({ "id": e.id, "title": e.title, "username": e.username, "site": site })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Args {
    password: String,
    totp: Option<String>,
    pin: String,
    key: String,
    package: String,
    domain: String,
    query: String,
    id: Option<Uuid>,
    username: String,
}

/// Nom lisible pour une nouvelle entrée : le site, sinon le nom du paquet.
fn title_for(domain: &str, package: &str) -> String {
    if !domain.is_empty() {
        return vault_core::model::registrable(domain).unwrap_or_else(|| domain.to_string());
    }
    let generic = ["com", "org", "net", "fr", "android", "app", "mobile"];
    package
        .split('.')
        .filter(|p| !generic.contains(p))
        .max_by_key(|p| p.len())
        .map(|p| {
            let mut c = p.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .unwrap_or_else(|| package.to_string())
}

fn matches<'a>(v: &'a vault_core::model::VaultData, a: &Args) -> Vec<&'a Entry> {
    let mut out = if !a.domain.is_empty() {
        v.for_domain(&a.domain)
    } else {
        v.for_android_app(&a.package)
    };
    out.retain(|e| e.kind == EntryKind::Login);
    out
}

pub fn call(state: &AppState, method: &str, args: &str) -> Result<Value, String> {
    let s = &state.0;
    s.lock_if_idle();
    if method.starts_with("passkey_") {
        let a: crate::android_passkey::PkArgs = serde_json::from_str(if args.trim().is_empty() { "{}" } else { args }).map_err(|e| e.to_string())?;
        return crate::android_passkey::call(s, method, &a);
    }
    let a: Args = serde_json::from_str(if args.trim().is_empty() { "{}" } else { args }).map_err(|e| e.to_string())?;
    match method {
        "status" => {
            let unlocked = s.vault.lock().unwrap().is_some();
            let enc = s.read_file()?;
            let bio = std::fs::read_to_string(s.bio_path())
                .ok()
                .and_then(|r| serde_json::from_str::<Value>(&r).ok())
                .filter(|b| b["kind"] == "android")
                .map(|b| b["data"].clone());
            Ok(json!({
                "exists": enc.is_some(),
                "unlocked": unlocked,
                "totp": enc.map(|e| e.header.totp).unwrap_or(false),
                "pin": s.pin_path().exists(),
                "bio": bio,
            }))
        }
        "unlock" => s.unlock_password(&a.password, a.totp.as_deref().filter(|t| !t.trim().is_empty())).map(|_| json!(true)),
        "unlock_pin" => s.unlock_pin(&a.pin).map(|_| json!(true)),
        "unlock_key" => {
            let bytes = B64.decode(a.key.trim()).map_err(|e| e.to_string())?;
            let key = Key::from_slice(&bytes).ok_or("Clé invalide")?;
            s.unlock_data_key(&key).map(|_| json!(true))
        }
        "lock" => {
            *s.vault.lock().unwrap() = None;
            Ok(json!(true))
        }
        "search" => s.with_vault(|v| {
            let found = matches(&v.data, &a);
            let q = a.query.trim();
            let others: Vec<Value> = if q.is_empty() {
                Vec::new()
            } else {
                v.data
                    .fillable()
                    .filter(|e| e.kind == EntryKind::Login && e.matches(q) && !found.iter().any(|f| f.id == e.id))
                    .take(50)
                    .map(summary)
                    .collect()
            };
            Ok(json!({
                "matches": found.iter().map(|e| summary(e)).collect::<Vec<_>>(),
                "others": others,
                "title": title_for(&a.domain, &a.package),
            }))
        }),
        "fill" => s.with_vault(|v| {
            let e = v.data.get(a.id.ok_or("Entrée manquante")?).ok_or("Entrée introuvable")?;
            let totp = e
                .totp
                .as_ref()
                .and_then(|t| vault_core::totp::code_at(t, vault_core::now_ms() / 1000).ok())
                .map(|c| c.code);
            Ok(json!({ "username": e.username, "password": e.password, "totp": totp, "title": e.title }))
        }),
        // Mémorise que cette app utilise cette entrée (lien androidapp://).
        "link" => {
            let id = a.id.ok_or("Entrée manquante")?;
            if a.package.trim().is_empty() || !a.domain.is_empty() {
                return Ok(json!(false));
            }
            let link = format!("androidapp://{}", a.package.trim().to_lowercase());
            s.mutate(|v| {
                let e = v.data.get(id).ok_or("Entrée introuvable")?;
                if e.urls.iter().any(|u| u.trim().eq_ignore_ascii_case(&link)) {
                    return Ok(json!(false));
                }
                let mut input = e.to_input();
                input.urls.push(link);
                v.data.update(id, input).map_err(|e| e.to_string())?;
                Ok(json!(true))
            })
        }
        // Enregistre un identifiant saisi dans une app ou un site.
        "save" => {
            if a.password.is_empty() {
                return Err("Aucun mot de passe à enregistrer".into());
            }
            s.mutate(|v| {
                let existing = matches(&v.data, &a)
                    .into_iter()
                    .find(|e| e.username.eq_ignore_ascii_case(a.username.trim()))
                    .map(|e| e.id);
                if let Some(id) = existing {
                    let mut input = v.data.get(id).ok_or("Entrée introuvable")?.to_input();
                    if input.password == a.password {
                        return Ok(json!({ "id": id, "updated": false, "unchanged": true }));
                    }
                    input.password = a.password.clone();
                    v.data.update(id, input).map_err(|e| e.to_string())?;
                    return Ok(json!({ "id": id, "updated": true }));
                }
                let url = if !a.domain.is_empty() {
                    format!("https://{}", a.domain)
                } else {
                    format!("androidapp://{}", a.package.trim().to_lowercase())
                };
                let id = v
                    .data
                    .add(EntryInput {
                        kind: EntryKind::Login,
                        title: title_for(&a.domain, &a.package),
                        username: a.username.trim().to_string(),
                        password: a.password.clone(),
                        urls: vec![url],
                        ..Default::default()
                    })
                    .id;
                Ok(json!({ "id": id, "updated": false }))
            })
        }
        other => Err(format!("Opération inconnue : {other}")),
    }
}

/// Point d'entrée commun (testable hors Android).
pub fn call_json(data_dir: &str, method: &str, args: &str) -> String {
    let state = AppState::shared(PathBuf::from(data_dir));
    match call(&state, method, args) {
        Ok(v) => json!({ "ok": v }).to_string(),
        Err(e) => json!({ "err": e }).to_string(),
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_fr_orhuk_coffrefort_AutofillBridge_call<'local>(
    mut env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    data_dir: jni::objects::JString<'local>,
    method: jni::objects::JString<'local>,
    args: jni::objects::JString<'local>,
) -> jni::sys::jstring {
    let read = |env: &mut jni::JNIEnv<'local>, s: &jni::objects::JString<'local>| -> String {
        env.get_string(s).map(|s| s.into()).unwrap_or_default()
    };
    let dir = read(&mut env, &data_dir);
    let m = read(&mut env, &method);
    let a = read(&mut env, &args);
    let out = std::panic::catch_unwind(|| call_json(&dir, &m, &a))
        .unwrap_or_else(|_| json!({ "err": "Erreur interne" }).to_string());
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[derive(serde::Serialize)]
pub struct AutofillStatus {
    /// Android 8 ou plus.
    pub supported: bool,
    /// Coffre-fort est le service de saisie automatique choisi.
    pub enabled: bool,
}

#[cfg(target_os = "android")]
pub(crate) fn with_android<T>(
    f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let activity = unsafe { jni::objects::JObject::from_raw(ctx.context().cast()) };
    let out = f(&mut env, &activity);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    out.map_err(|e| e.to_string())
}

#[cfg(target_os = "android")]
fn sdk_int(env: &mut jni::JNIEnv) -> jni::errors::Result<i32> {
    env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()
}

#[tauri::command]
pub fn autofill_status() -> AutofillStatus {
    #[cfg(target_os = "android")]
    {
        let r = with_android(|env, activity| {
            if sdk_int(env)? < 26 {
                return Ok(AutofillStatus { supported: false, enabled: false });
            }
            let class = env.find_class("android/view/autofill/AutofillManager")?;
            let am = env
                .call_method(activity, "getSystemService", "(Ljava/lang/Class;)Ljava/lang/Object;", &[(&class).into()])?
                .l()?;
            if am.is_null() {
                return Ok(AutofillStatus { supported: false, enabled: false });
            }
            let supported = env.call_method(&am, "isAutofillSupported", "()Z", &[])?.z()?;
            let enabled = env.call_method(&am, "hasEnabledAutofillServices", "()Z", &[])?.z()?;
            Ok(AutofillStatus { supported, enabled })
        });
        return r.unwrap_or(AutofillStatus { supported: false, enabled: false });
    }
    #[allow(unreachable_code)]
    AutofillStatus { supported: false, enabled: false }
}

/// Ouvre l'écran d'Android 14+ qui choisit les fournisseurs de clés d'accès
/// (Mots de passe, clés d'accès et comptes). Renvoie false avant Android 14.
#[tauri::command]
pub fn passkey_provider_settings() -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        return with_android(|env, activity| {
            if sdk_int(env)? < 34 {
                return Ok(false);
            }
            let pkg = env.call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
            let pkg: String = env.get_string(&jni::objects::JString::from(pkg))?.into();
            let action = env.new_string("android.settings.CREDENTIAL_PROVIDER")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[(&action).into()])?;
            let uri_s = env.new_string(format!("package:{pkg}"))?;
            let uri = env
                .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[(&uri_s).into()])?
                .l()?;
            env.call_method(&intent, "setData", "(Landroid/net/Uri;)Landroid/content/Intent;", &[(&uri).into()])?;
            env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[0x1000_0000i32.into()])?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[(&intent).into()])?;
            Ok(true)
        });
    }
    #[allow(unreachable_code)]
    Err("Disponible seulement sur Android".into())
}

/// Ouvre l'écran d'Android qui choisit le service de saisie automatique.
#[tauri::command]
pub fn autofill_settings() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        return with_android(|env, activity| {
            let pkg = env.call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
            let pkg: String = env.get_string(&jni::objects::JString::from(pkg))?.into();
            let action = env.new_string("android.settings.REQUEST_SET_AUTOFILL_SERVICE")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[(&action).into()])?;
            let uri_s = env.new_string(format!("package:{pkg}"))?;
            let uri = env
                .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[(&uri_s).into()])?
                .l()?;
            env.call_method(&intent, "setData", "(Landroid/net/Uri;)Landroid/content/Intent;", &[(&uri).into()])?;
            env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[0x1000_0000i32.into()])?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[(&intent).into()])?;
            Ok(())
        });
    }
    #[allow(unreachable_code)]
    Err("Disponible seulement sur Android".into())
}

/// Appelle une méthode statique `(Context, String…) -> String` de `BrowserAutofill.kt`.
#[cfg(target_os = "android")]
fn browser_call(method: &str, pkg: Option<&str>) -> Result<String, String> {
    with_android(|env, activity| {
        // Les classes de l'app ne sont visibles que par le class loader de l'activité.
        let loader = env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("fr.orhuk.coffrefort.BrowserAutofill")?;
        let cls = env
            .call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[(&name).into()])?
            .l()?;
        let cls = jni::objects::JClass::from(cls);
        let r = match pkg {
            Some(p) => {
                let p = env.new_string(p)?;
                env.call_static_method(
                    &cls,
                    method,
                    "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                    &[activity.into(), (&p).into()],
                )?
            }
            None => env.call_static_method(&cls, method, "(Landroid/content/Context;)Ljava/lang/String;", &[activity.into()])?,
        }
        .l()?;
        let r: String = env.get_string(&jni::objects::JString::from(r))?.into();
        Ok(r)
    })
}

/// Navigateurs installés et état de leur option « Remplir avec un autre service »
/// (`state` : on, off ou unknown).
#[tauri::command]
pub fn autofill_browsers() -> Value {
    #[cfg(target_os = "android")]
    {
        return browser_call("status", None)
            .ok()
            .and_then(|r| serde_json::from_str(&r).ok())
            .unwrap_or_else(|| json!([]));
    }
    #[allow(unreachable_code)]
    json!([])
}

/// Ouvre l'écran de saisie automatique d'un navigateur (ou le navigateur s'il n'a pas de raccourci).
/// Renvoie "ok" ou "app".
#[tauri::command]
pub fn autofill_browser_open(package: String) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        let r = browser_call("open", Some(&package))?;
        return if r == "ok" || r == "app" { Ok(r) } else { Err(r) };
    }
    #[allow(unreachable_code)]
    {
        let _ = package;
        Err("Disponible seulement sur Android".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(state: &AppState, m: &str, a: Value) -> Value {
        call(state, m, &a.to_string()).unwrap()
    }

    #[test]
    fn flow() {
        let dir = std::env::temp_dir().join(format!("cf-autofill-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new(dir.clone());
        let mut v = vault_core::UnlockedVault::create_with("Mot de passe très long 42!", vault_core::KdfParams::new_default()).unwrap();
        v.data.add(EntryInput {
            title: "Insta".into(),
            username: "moi".into(),
            password: "pw1".into(),
            urls: vec!["https://instagram.com".into()],
            ..Default::default()
        });
        let enc = v.seal().unwrap();
        state.0.write_file(&enc).unwrap();

        let st = ok(&state, "status", json!({}));
        assert_eq!(st["exists"], true);
        assert_eq!(st["unlocked"], false);
        assert!(call(&state, "search", "{}").is_err());
        assert!(call(&state, "unlock", &json!({"password": "faux"}).to_string()).is_err());
        ok(&state, "unlock", json!({"password": "Mot de passe très long 42!"}));

        let r = ok(&state, "search", json!({"package": "com.instagram.android"}));
        assert_eq!(r["matches"].as_array().unwrap().len(), 1);
        assert_eq!(r["title"], "Instagram");
        let id = r["matches"][0]["id"].as_str().unwrap().to_string();
        let f = ok(&state, "fill", json!({"id": id}));
        assert_eq!(f["password"], "pw1");

        // Lien explicite pour une app au nom différent.
        assert_eq!(ok(&state, "link", json!({"id": id, "package": "com.exemple.photos"})), true);
        let r = ok(&state, "search", json!({"package": "com.exemple.photos"}));
        assert_eq!(r["matches"][0]["title"], "Insta");
        let r = ok(&state, "search", json!({"package": "org.inconnu", "query": "insta"}));
        assert_eq!(r["matches"].as_array().unwrap().len(), 0);
        assert_eq!(r["others"].as_array().unwrap().len(), 1);

        // Enregistrement : mise à jour puis création.
        let s1 = ok(&state, "save", json!({"package": "com.instagram.android", "username": "moi", "password": "pw2"}));
        assert_eq!(s1["updated"], true);
        let s2 = ok(&state, "save", json!({"domain": "www.exemple.fr", "username": "a@b.fr", "password": "x"}));
        assert_eq!(s2["updated"], false);
        let r = ok(&state, "search", json!({"domain": "exemple.fr"}));
        assert_eq!(r["matches"][0]["title"], "exemple.fr");

        // Les changements sont bien enregistrés dans le fichier.
        ok(&state, "lock", json!({}));
        ok(&state, "unlock", json!({"password": "Mot de passe très long 42!"}));
        let f = ok(&state, "fill", json!({"id": id}));
        assert_eq!(f["password"], "pw2");
        let _ = std::fs::remove_dir_all(dir);
    }
}
