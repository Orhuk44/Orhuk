//! Partage ponctuel sécurisé : l'entrée est chiffrée (AES-256-GCM, clé dérivée
//! par PBKDF2-SHA256 d'une phrase secrète aléatoire) dans un fichier HTML autonome.
//! Le destinataire ouvre le fichier dans n'importe quel navigateur et saisit la
//! phrase, transmise par un autre canal. Rien ne passe par un serveur.

use crate::state::AppState;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;
use vault_core::crypto::random_bytes;
use vault_core::generator::{self, PassphraseOptions};
use vault_core::model::EntryKind;
use zeroize::Zeroize;

const ITERATIONS: u32 = 600_000;

#[derive(Deserialize)]
pub struct ShareOptions {
    pub include_notes: bool,
    pub include_totp: bool,
    pub include_fields: bool,
    /// Durée de validité indicative, en heures (0 = aucune).
    pub expires_hours: u32,
}

#[derive(Serialize)]
pub struct ShareResult {
    pub passphrase: String,
}

#[derive(Serialize)]
struct Row {
    label: String,
    value: String,
    secret: bool,
}

#[derive(Serialize)]
struct Payload {
    title: String,
    rows: Vec<Row>,
    expires: i64,
}

fn row(rows: &mut Vec<Row>, label: &str, value: &str, secret: bool) {
    if !value.trim().is_empty() {
        rows.push(Row { label: label.into(), value: value.into(), secret });
    }
}

fn build_payload(state: &State<AppState>, id: Uuid, options: &ShareOptions) -> Result<Payload, String> {
    state.0.with_vault(|v| {
        let x = v.data.get(id).ok_or_else(|| "Entrée introuvable".to_string())?;
        let mut rows = Vec::new();
        match x.kind {
            EntryKind::Card => {
                row(&mut rows, "Titulaire", &x.username, false);
                row(&mut rows, "Numéro", &x.password, true);
            }
            _ => {
                row(&mut rows, "Identifiant", &x.username, false);
                row(&mut rows, "Mot de passe", &x.password, true);
            }
        }
        for u in &x.urls {
            row(&mut rows, "Adresse", u, false);
        }
        if let Some(i) = &x.identity {
            let name = format!("{} {} {}", i.civility, i.first_name, i.last_name);
            row(&mut rows, "Nom", name.trim(), false);
            row(&mut rows, "E-mail", &i.email, false);
            row(&mut rows, "Téléphone", &i.phone, false);
            row(&mut rows, "Société", &i.company, false);
            let addr = [&i.address1, &i.address2, &format!("{} {}", i.postal_code, i.city), &i.region, &i.country]
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            row(&mut rows, "Adresse postale", &addr, false);
            row(&mut rows, "Date de naissance", &i.birth_date, false);
        }
        row(&mut rows, "Clé publique SSH", &x.ssh_public_key, false);
        if options.include_totp {
            if let Some(t) = &x.totp {
                row(&mut rows, "Secret 2FA (TOTP)", t, true);
            }
        }
        if options.include_fields {
            for f in &x.fields {
                row(&mut rows, &f.name, &f.value, f.hidden);
            }
        }
        if options.include_notes {
            row(&mut rows, "Notes", &x.notes, false);
        }
        let expires = if options.expires_hours > 0 {
            vault_core::now_ms() + options.expires_hours as i64 * 3_600_000
        } else {
            0
        };
        Ok(Payload { title: x.title.clone(), rows, expires })
    })
}

#[tauri::command]
pub fn share_entry(app: tauri::AppHandle, state: State<AppState>, id: Uuid, options: ShareOptions, path: String) -> Result<ShareResult, String> {
    let payload = build_payload(&state, id, &options)?;

    let passphrase = generator::passphrase(&PassphraseOptions { words: 5, separator: "-".into(), capitalize: false, add_number: true })
        .map_err(|e| e.to_string())?;
    let mut plain = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let html = seal_html(&plain, &passphrase, ITERATIONS);
    plain.zeroize();
    let html = html?;
    crate::files::write_out(&app, &path, html.as_bytes())?;
    Ok(ShareResult { passphrase })
}

/// Adresse de la page de lecture (GitHub Pages du dépôt de l'app). Le contenu
/// chiffré et la clé sont dans le fragment (#…), que le navigateur n'envoie
/// jamais au serveur.
pub const LINK_BASE: &str = "https://orhuk44.github.io/Orhuk/partage/";
const LINK_MAX: usize = 7000;

#[derive(Serialize)]
pub struct LinkResult {
    pub url: String,
    pub passphrase: Option<String>,
}

/// Lien de partage : AES-256-GCM avec une clé aléatoire placée dans le lien,
/// renforcée en option par une phrase secrète à transmettre à part.
#[tauri::command]
pub fn share_link(state: State<AppState>, id: Uuid, options: ShareOptions, with_passphrase: bool) -> Result<LinkResult, String> {
    let payload = build_payload(&state, id, &options)?;
    let mut plain = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let passphrase = if with_passphrase {
        Some(
            generator::passphrase(&PassphraseOptions { words: 4, separator: "-".into(), capitalize: false, add_number: true })
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let frag = seal_link(&plain, passphrase.as_deref(), ITERATIONS);
    plain.zeroize();
    let frag = frag?;
    let url = format!("{LINK_BASE}#{frag}");
    if url.len() > LINK_MAX {
        return Err("Trop de contenu pour un lien (notes trop longues ?) : décoche les notes ou utilise le fichier chiffré".into());
    }
    Ok(LinkResult { url, passphrase })
}

/// `v1.<iv>.<chiffré>.<clé>[.<sel>]` en base64url. Avec une phrase secrète, la clé
/// réelle est SHA-256(clé du lien ‖ PBKDF2-SHA256(phrase, sel)).
fn seal_link(plain: &[u8], passphrase: Option<&str>, iterations: u32) -> Result<String, String> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64U;
    use sha2::{Digest, Sha256};
    let link_key = random_bytes::<32>();
    let iv = random_bytes::<12>();
    let mut key = link_key;
    let mut salt_part = String::new();
    if let Some(p) = passphrase {
        let salt = random_bytes::<16>();
        let mut pk = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(p.as_bytes(), &salt, iterations, &mut pk);
        let mut h = Sha256::new();
        h.update(link_key);
        h.update(pk);
        key.copy_from_slice(&h.finalize());
        pk.zeroize();
        salt_part = format!(".{}", B64U.encode(salt));
    }
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    key.zeroize();
    let ct = cipher.encrypt(Nonce::from_slice(&iv), plain).map_err(|_| "Chiffrement impossible".to_string())?;
    Ok(format!("v1.{}.{}.{}{}", B64U.encode(iv), B64U.encode(ct), B64U.encode(link_key), salt_part))
}

fn seal_html(plain: &[u8], passphrase: &str, iterations: u32) -> Result<String, String> {
    let salt = random_bytes::<16>();
    let iv = random_bytes::<12>();
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(passphrase.as_bytes(), &salt, iterations, &mut key);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    key.zeroize();
    let ct = cipher.encrypt(Nonce::from_slice(&iv), plain).map_err(|_| "Chiffrement impossible".to_string())?;
    Ok(TEMPLATE
        .replace("__SALT__", &B64.encode(salt))
        .replace("__IV__", &B64.encode(iv))
        .replace("__CT__", &B64.encode(ct))
        .replace("__ITER__", &iterations.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn link_format() {
        let f = super::seal_link(b"{}", None, 1000).unwrap();
        assert_eq!(f.split('.').count(), 4);
        let h = super::seal_link(b"{}", Some("a-b"), 1000).unwrap();
        assert_eq!(h.split('.').count(), 5);
        if let Ok(p) = std::env::var("LINK_OUT") {
            let f = super::seal_link(br#"{"title":"Sans phrase","rows":[{"label":"Identifiant","value":"moi","secret":false}],"expires":0}"#, None, 1000).unwrap();
            let g = super::seal_link(br#"{"title":"Test","rows":[{"label":"Mot de passe","value":"s3cr3t","secret":true}],"expires":0}"#, Some("chat-lune-7"), super::ITERATIONS).unwrap();
            std::fs::write(p, format!("{f}\n{g}")).unwrap();
        }
    }

    #[test]
    fn writes_html() {
        let html = super::seal_html(br#"{"title":"Test <b>","rows":[{"label":"Mot de passe","value":"s3cr3t","secret":true}],"expires":0}"#, "abc-def", 1000).unwrap();
        assert!(!html.contains("s3cr3t"));
        if let Ok(p) = std::env::var("SHARE_OUT") {
            std::fs::write(p, html).unwrap();
        }
    }
}

const TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'">
<title>Élément partagé</title>
<style>
body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#111418;color:#e6e8eb;font:15px system-ui,sans-serif}
.card{background:#1b2027;border:1px solid #2b323c;border-radius:14px;padding:28px;width:min(440px,92vw);box-shadow:0 10px 40px #0008}
h1{font-size:19px;margin:0 0 6px}p{color:#9aa4b1;margin:0 0 18px;line-height:1.45}
input{width:100%;box-sizing:border-box;padding:11px 12px;border-radius:9px;border:1px solid #39424e;background:#0f1216;color:inherit;font:inherit}
button{margin-top:12px;width:100%;padding:11px;border:0;border-radius:9px;background:#3d7cf5;color:#fff;font:inherit;font-weight:600;cursor:pointer}
.row{border-top:1px solid #2b323c;padding:10px 0;display:flex;gap:10px;align-items:center}
.row div{flex:1;min-width:0}.l{font-size:12px;color:#9aa4b1}.v{word-break:break-all;white-space:pre-wrap}
.row button{width:auto;margin:0;padding:6px 10px;font-size:13px;background:#2b323c}
.err{color:#ff7b72;margin-top:10px;min-height:1em}.warn{color:#f2cc60}
</style></head><body><div class="card" id="c">
<h1>🔒 Élément partagé</h1>
<p>Saisissez la phrase secrète qu'on vous a transmise séparément pour afficher le contenu. Le déchiffrement se fait dans votre navigateur, rien n'est envoyé sur Internet.</p>
<form id="f"><input id="p" type="password" placeholder="Phrase secrète" autocomplete="off" autofocus><button>Afficher</button><div class="err" id="e"></div></form>
</div>
<script>
const D={salt:"__SALT__",iv:"__IV__",ct:"__CT__",iter:__ITER__};
const b=s=>Uint8Array.from(atob(s),c=>c.charCodeAt(0));
function el(t,c,x){const e=document.createElement(t);if(c)e.className=c;if(x!=null)e.textContent=x;return e}
document.getElementById("f").addEventListener("submit",async ev=>{ev.preventDefault();const E=document.getElementById("e");E.textContent="Déchiffrement…";
try{const k=await crypto.subtle.importKey("raw",new TextEncoder().encode(document.getElementById("p").value.trim()),"PBKDF2",false,["deriveKey"]);
const key=await crypto.subtle.deriveKey({name:"PBKDF2",salt:b(D.salt),iterations:D.iter,hash:"SHA-256"},k,{name:"AES-GCM",length:256},false,["decrypt"]);
const pt=await crypto.subtle.decrypt({name:"AES-GCM",iv:b(D.iv)},key,b(D.ct));const P=JSON.parse(new TextDecoder().decode(pt));
const C=document.getElementById("c");C.replaceChildren(el("h1",null,P.title||"Élément partagé"));
if(P.expires&&Date.now()>P.expires)C.append(el("p","warn","Attention : ce partage a dépassé sa date d'expiration. Demandez à l'expéditeur si ces informations sont toujours valables."));
else if(P.expires)C.append(el("p",null,"Valable jusqu'au "+new Date(P.expires).toLocaleString("fr-FR")+". Supprimez ce fichier après usage."));
else C.append(el("p",null,"Supprimez ce fichier après usage."));
for(const r of P.rows){const R=el("div","row"),d=el("div");d.append(el("div","l",r.label));const v=el("div","v",r.secret?"••••••••":r.value);d.append(v);R.append(d);
if(r.secret){const s=el("button",null,"Afficher");s.type="button";s.addEventListener("click",()=>{const h=v.textContent!==r.value;v.textContent=h?r.value:"••••••••";s.textContent=h?"Masquer":"Afficher"});R.append(s)}
const c=el("button",null,"Copier");c.type="button";c.addEventListener("click",async()=>{await navigator.clipboard.writeText(r.value);c.textContent="Copié";setTimeout(()=>c.textContent="Copier",1500)});R.append(c);C.append(R)}
}catch(x){E.textContent="Phrase secrète incorrecte."}});
</script></body></html>
"##;
