//! Format d'échange standard FIDO « Credential Exchange Format » (CXF 1.0) :
//! passer d'un gestionnaire de mots de passe à un autre (Bitwarden, 1Password,
//! Dashlane, Apple…) avec les passkeys et les codes 2FA, sans CSV bricolé.
//! Le fichier produit n'est pas chiffré : à supprimer après usage.

use crate::error::{Error, Result};
use crate::import::ImportResult;
use crate::model::{CustomField, EntryInput, EntryKind, Identity, VaultData};
use crate::passkey::Passkey;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use serde_json::{json, Value};

fn b64url_id(id: &uuid::Uuid) -> String {
    URL_SAFE_NO_PAD.encode(id.as_bytes())
}

fn field(kind: &str, value: &str) -> Value {
    json!({ "fieldType": kind, "value": value })
}

/// Paramètres d'un secret TOTP (base32 brut ou otpauth://).
fn totp_json(t: &str, username: &str) -> Option<Value> {
    if t.starts_with("steam://") {
        return None;
    }
    let cfg = crate::totp::parse(t).ok()?;
    let algo = match cfg.algorithm {
        crate::totp::Algo::Sha1 => "sha1",
        crate::totp::Algo::Sha256 => "sha256",
        crate::totp::Algo::Sha512 => "sha512",
    };
    let secret = data_encoding::BASE32_NOPAD.encode(&cfg.secret);
    Some(json!({ "type": "totp", "secret": secret, "period": cfg.period, "digits": cfg.digits, "algorithm": algo, "username": username }))
}

/// Exporte le coffre (hors corbeille) au format CXF.
pub fn export(v: &VaultData, now_secs: i64) -> Result<String> {
    let mut items = Vec::new();
    for e in v.active() {
        let mut creds: Vec<Value> = Vec::new();
        let mut extra: Vec<Value> = e
            .fields
            .iter()
            .map(|f| json!({ "fieldType": if f.hidden { "concealed-string" } else { "string" }, "value": f.value, "label": f.name }))
            .collect();
        match e.kind {
            EntryKind::Login | EntryKind::Bookmark => {
                if !e.username.is_empty() || !e.password.is_empty() {
                    creds.push(json!({ "type": "basic-auth", "username": field("string", &e.username), "password": field("concealed-string", &e.password) }));
                }
                if let Some(t) = e.totp.as_deref() {
                    match totp_json(t, &e.username) {
                        Some(j) => creds.push(j),
                        None => extra.push(json!({ "fieldType": "concealed-string", "value": t, "label": "TOTP" })),
                    }
                }
                for p in &e.passkeys {
                    let key = STANDARD.decode(&p.private_key).map(|k| URL_SAFE_NO_PAD.encode(k)).unwrap_or_default();
                    creds.push(json!({
                        "type": "passkey", "credentialId": p.credential_id, "rpId": p.rp_id,
                        "username": p.user_name, "userDisplayName": p.user_display_name,
                        "userHandle": p.user_handle, "key": key,
                    }));
                }
            }
            EntryKind::Card => {
                let mut c = json!({ "type": "credit-card", "number": field("concealed-string", &e.password), "fullName": field("string", &e.username) });
                extra.retain(|f| {
                    let label = f["label"].as_str().unwrap_or("").to_lowercase();
                    let value = f["value"].as_str().unwrap_or("").to_string();
                    if label.contains("expir") {
                        // MM/AA → AAAA-MM
                        let parts: Vec<&str> = value.split(['/', '-', ' ']).filter(|p| !p.is_empty()).collect();
                        if let [m, y] = parts[..] {
                            let y = if y.len() == 2 { format!("20{y}") } else { y.to_string() };
                            c["expiryDate"] = field("year-month", &format!("{y}-{m:0>2}"));
                            return false;
                        }
                    } else if label.contains("sécurité") || label.contains("cvc") || label.contains("cvv") {
                        c["verificationNumber"] = field("concealed-string", &value);
                        return false;
                    }
                    true
                });
                creds.push(c);
            }
            EntryKind::Wifi => {
                let sec = e.fields.iter().find(|f| f.name.to_lowercase().starts_with("sécurité")).map(|f| f.value.to_lowercase()).unwrap_or_default();
                let sec = if sec.contains("wep") { "wep" } else if sec.contains("aucun") || sec.contains("ouvert") { "unsecured" } else if sec.contains("3") { "wpa3-personal" } else { "wpa2-personal" };
                extra.retain(|f| !f["label"].as_str().unwrap_or("").to_lowercase().starts_with("sécurité"));
                creds.push(json!({ "type": "wifi", "ssid": field("string", &e.username), "passphrase": field("concealed-string", &e.password), "networkSecurityType": field("wifi-network-security-type", sec) }));
            }
            EntryKind::Identity => {
                if let Some(i) = &e.identity {
                    creds.push(json!({
                        "type": "address",
                        "streetAddress": field("string", &[i.address1.as_str(), i.address2.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("\n")),
                        "postalCode": field("string", &i.postal_code), "city": field("string", &i.city), "tel": field("string", &i.phone),
                    }));
                    for (label, value, kind) in [("Prénom", &i.first_name, "string"), ("Nom", &i.last_name, "string"), ("E-mail", &i.email, "email"), ("Société", &i.company, "string"), ("Pays", &i.country, "string"), ("Région", &i.region, "string"), ("Date de naissance", &i.birth_date, "date"), ("Civilité", &i.civility, "string")] {
                        if !value.is_empty() {
                            extra.push(json!({ "fieldType": kind, "value": value, "label": label }));
                        }
                    }
                }
            }
            EntryKind::Document => {
                creds.push(json!({ "type": "identity-document", "documentNumber": field("string", &e.username) }));
            }
            EntryKind::License => {
                creds.push(json!({ "type": "api-key", "key": field("concealed-string", &e.password), "username": field("string", &e.username), "keyType": field("string", "licence") }));
            }
            EntryKind::Ssh => {
                // CXF demande une clé PKCS#8 : la clé OpenSSH est gardée telle quelle en champ masqué.
                extra.push(json!({ "fieldType": "concealed-string", "value": e.password, "label": "Clé privée SSH (OpenSSH)" }));
                extra.push(json!({ "fieldType": "string", "value": e.ssh_public_key, "label": "Clé publique SSH" }));
                if !e.username.is_empty() {
                    extra.push(json!({ "fieldType": "string", "value": e.username, "label": "Utilisateur / hôte" }));
                }
            }
            EntryKind::Note => {}
        }
        if !e.notes.is_empty() {
            creds.push(json!({ "type": "note", "content": field("string", &e.notes) }));
        }
        if !extra.is_empty() {
            creds.push(json!({ "type": "custom-fields", "fields": extra }));
        }
        let mut item = json!({
            "id": b64url_id(&e.id), "creationAt": e.created / 1000, "modifiedAt": e.modified / 1000,
            "title": e.title, "favorite": e.favorite, "credentials": creds,
        });
        if !e.urls.is_empty() {
            item["scope"] = json!({ "urls": e.urls, "androidApps": [] });
        }
        let mut tags = e.tags.clone();
        if !e.folder.is_empty() {
            tags.push(format!("dossier:{}", e.folder));
        }
        if !tags.is_empty() {
            item["tags"] = json!(tags);
        }
        items.push(item);
    }
    let doc = json!({
        "version": { "major": 1, "minor": 0 },
        "exporterRpId": "coffre-fort.local",
        "exporterDisplayName": "Coffre-fort",
        "timestamp": now_secs,
        "accounts": [{ "id": URL_SAFE_NO_PAD.encode(b"coffre-fort"), "username": "", "email": "", "collections": [], "items": items }],
    });
    serde_json::to_string_pretty(&doc).map_err(|e| Error::Import(e.to_string()))
}

/// Le contenu ressemble-t-il à un export CXF ?
pub fn looks_like(content: &str) -> bool {
    let t = content.trim_start_matches('\u{feff}').trim_start();
    t.starts_with('{') && t.contains("\"accounts\"") && t.contains("\"exporterRpId\"")
}

fn val(f: &Value) -> String {
    f.get("value").and_then(Value::as_str).or_else(|| f.as_str()).unwrap_or("").to_string()
}

/// Importe un fichier CXF : connexions, passkeys, codes 2FA, cartes, Wi-Fi, notes…
pub fn import(v: &mut VaultData, content: &str) -> Result<ImportResult> {
    let doc: Value = serde_json::from_str(content.trim_start_matches('\u{feff}')).map_err(|e| Error::Import(format!("fichier CXF illisible : {e}")))?;
    if doc["version"]["major"].as_u64() != Some(1) {
        return Err(Error::Import("version de CXF non prise en charge (1.x attendue)".into()));
    }
    let mut res = ImportResult { format: format!("CXF ({})", doc["exporterDisplayName"].as_str().unwrap_or("export standard")), ..Default::default() };
    for acc in doc["accounts"].as_array().into_iter().flatten() {
        for it in acc["items"].as_array().into_iter().flatten() {
            let mut input = EntryInput { title: it["title"].as_str().unwrap_or("").to_string(), favorite: it["favorite"].as_bool().unwrap_or(false), ..Default::default() };
            input.urls = it["scope"]["urls"].as_array().into_iter().flatten().filter_map(|u| u.as_str().map(str::to_string)).collect();
            for t in it["tags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                match t.strip_prefix("dossier:") {
                    Some(f) => input.folder = f.to_string(),
                    None => input.tags.push(t.to_string()),
                }
            }
            let mut passkeys = Vec::new();
            let mut kind: Option<EntryKind> = None;
            let mut notes: Vec<String> = Vec::new();
            for c in it["credentials"].as_array().into_iter().flatten() {
                match c["type"].as_str().unwrap_or("") {
                    "basic-auth" => {
                        input.username = val(&c["username"]);
                        input.password = val(&c["password"]);
                        kind.get_or_insert(EntryKind::Login);
                    }
                    "totp" => {
                        let secret = c["secret"].as_str().unwrap_or("");
                        let (period, digits, algo) = (c["period"].as_u64().unwrap_or(30), c["digits"].as_u64().unwrap_or(6), c["algorithm"].as_str().unwrap_or("sha1"));
                        input.totp = Some(if period == 30 && digits == 6 && algo == "sha1" {
                            secret.to_string()
                        } else {
                            format!("otpauth://totp/{}?secret={secret}&period={period}&digits={digits}&algorithm={}", input.title.replace(' ', "%20"), algo.to_uppercase())
                        });
                        kind.get_or_insert(EntryKind::Login);
                    }
                    "passkey" => {
                        let key = URL_SAFE_NO_PAD.decode(c["key"].as_str().unwrap_or("").trim_end_matches('=')).map(|k| STANDARD.encode(k)).unwrap_or_default();
                        if key.is_empty() {
                            continue;
                        }
                        let rp = c["rpId"].as_str().unwrap_or("").to_string();
                        if input.urls.is_empty() && !rp.is_empty() {
                            input.urls.push(format!("https://{rp}"));
                        }
                        passkeys.push(Passkey {
                            credential_id: c["credentialId"].as_str().unwrap_or("").to_string(),
                            rp_id: rp.clone(),
                            rp_name: rp,
                            user_handle: c["userHandle"].as_str().unwrap_or("").to_string(),
                            user_name: c["username"].as_str().unwrap_or("").to_string(),
                            user_display_name: c["userDisplayName"].as_str().unwrap_or("").to_string(),
                            private_key: key,
                            created: crate::now_ms(),
                            last_used: 0,
                        });
                        if input.username.is_empty() {
                            input.username = c["username"].as_str().unwrap_or("").to_string();
                        }
                        kind.get_or_insert(EntryKind::Login);
                    }
                    "note" => notes.push(val(&c["content"])),
                    "credit-card" => {
                        kind = Some(EntryKind::Card);
                        input.password = val(&c["number"]);
                        input.username = val(&c["fullName"]);
                        let exp = val(&c["expiryDate"]);
                        if let Some((y, m)) = exp.split_once('-') {
                            input.fields.push(CustomField { name: "Expiration (MM/AA)".into(), value: format!("{m}/{}", &y[y.len().saturating_sub(2)..]), hidden: false });
                        }
                        let cvc = val(&c["verificationNumber"]);
                        if !cvc.is_empty() {
                            input.fields.push(CustomField { name: "Code de sécurité".into(), value: cvc, hidden: true });
                        }
                    }
                    "wifi" => {
                        kind = Some(EntryKind::Wifi);
                        input.username = val(&c["ssid"]);
                        input.password = val(&c["passphrase"]);
                        let sec = val(&c["networkSecurityType"]);
                        let sec = match sec.as_str() { "unsecured" => "aucune", "wep" => "WEP", "wpa3-personal" => "WPA3", _ => "WPA2" };
                        input.fields.push(CustomField { name: "Sécurité (WPA, WEP ou aucune)".into(), value: sec.into(), hidden: false });
                    }
                    "address" => {
                        kind = Some(EntryKind::Identity);
                        let id = input.identity.get_or_insert_with(Identity::default);
                        let street = val(&c["streetAddress"]);
                        let mut lines = street.splitn(2, '\n');
                        id.address1 = lines.next().unwrap_or("").to_string();
                        id.address2 = lines.next().unwrap_or("").to_string();
                        id.postal_code = val(&c["postalCode"]);
                        id.city = val(&c["city"]);
                        id.phone = val(&c["tel"]);
                        id.country = val(&c["country"]);
                    }
                    "identity-document" => {
                        kind = Some(EntryKind::Document);
                        input.username = val(&c["documentNumber"]);
                        for (k, label) in [("fullName", "Nom sur le document"), ("issueDate", "Délivré le"), ("expiryDate", "Expire le"), ("issuingCountry", "Pays"), ("issuingAuthority", "Autorité")] {
                            let x = val(&c[k]);
                            if !x.is_empty() {
                                input.fields.push(CustomField { name: label.into(), value: x, hidden: false });
                            }
                        }
                    }
                    "api-key" => {
                        kind.get_or_insert(EntryKind::License);
                        input.password = val(&c["key"]);
                        input.username = val(&c["username"]);
                    }
                    "ssh-key" => {
                        // PKCS#8 brut : gardé en champ (conversion OpenSSH non disponible ici).
                        kind = Some(EntryKind::Note);
                        input.fields.push(CustomField { name: format!("Clé privée {} (PKCS#8, base64url)", c["keyType"].as_str().unwrap_or("SSH")), value: c["privateKey"].as_str().unwrap_or("").into(), hidden: true });
                    }
                    "generated-password" => {
                        if input.password.is_empty() {
                            input.password = c["password"].as_str().unwrap_or("").to_string();
                            kind.get_or_insert(EntryKind::Login);
                        }
                    }
                    "custom-fields" => {
                        for f in c["fields"].as_array().into_iter().flatten() {
                            let label = f["label"].as_str().unwrap_or("Champ").to_string();
                            let value = val(f);
                            let id = input.identity.get_or_insert_with(Identity::default);
                            match label.as_str() {
                                "Prénom" => id.first_name = value,
                                "Nom" => id.last_name = value,
                                "E-mail" => id.email = value,
                                "Société" => id.company = value,
                                "Région" => id.region = value,
                                "Date de naissance" => id.birth_date = value,
                                "Civilité" => id.civility = value,
                                "Clé privée SSH (OpenSSH)" => { kind = Some(EntryKind::Ssh); input.password = value; }
                                "Clé publique SSH" => input.ssh_public_key = value,
                                "Utilisateur / hôte" => input.username = value,
                                "TOTP" => input.totp = Some(value),
                                _ => input.fields.push(CustomField { hidden: f["fieldType"].as_str() == Some("concealed-string"), name: label, value }),
                            }
                        }
                    }
                    _ => {}
                }
            }
            input.kind = kind.unwrap_or(EntryKind::Note);
            if input.kind != EntryKind::Identity {
                input.identity = input.identity.filter(|i| *i != Identity::default());
                if let Some(i) = input.identity.take() {
                    // Champs d'identité sur un autre type d'élément : gardés en champs personnalisés.
                    for (n, x) in [("Prénom", i.first_name), ("Nom", i.last_name), ("E-mail", i.email), ("Société", i.company)] {
                        if !x.is_empty() {
                            input.fields.push(CustomField { name: n.into(), value: x, hidden: false });
                        }
                    }
                }
            }
            input.notes = notes.join("\n\n");
            let dup = v.entries.iter().any(|e| e.title == input.title && e.username == input.username && e.password == input.password && e.urls.first() == input.urls.first());
            if dup || (input.title.is_empty() && input.password.is_empty() && passkeys.is_empty() && input.notes.is_empty()) {
                res.skipped += 1;
                continue;
            }
            let id = v.add(input).id;
            if !passkeys.is_empty() {
                if let Some(e) = v.entries.iter_mut().find(|e| e.id == id) {
                    e.passkeys = passkeys;
                }
            }
            res.imported += 1;
        }
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_keeps_everything() {
        let mut v = VaultData::default();
        let id = v
            .add(EntryInput {
                title: "GitHub".into(), username: "moi".into(), password: "S3cret!".into(), urls: vec!["https://github.com".into()],
                totp: Some("JBSWY3DPEHPK3PXP".into()), notes: "note".into(), tags: vec!["dev".into()], folder: "Travail".into(),
                fields: vec![CustomField { name: "PIN".into(), value: "1234".into(), hidden: true }], ..Default::default()
            })
            .id;
        v.entries.iter_mut().find(|e| e.id == id).unwrap().passkeys.push(Passkey {
            credential_id: "Y3JlZA".into(), rp_id: "github.com".into(), rp_name: "GitHub".into(), user_handle: "dXNlcg".into(),
            user_name: "moi".into(), user_display_name: "Moi".into(), private_key: STANDARD.encode([1u8, 2, 3]), created: 0, last_used: 0,
        });
        v.add(EntryInput { kind: EntryKind::Card, title: "Visa".into(), username: "MOI".into(), password: "4111111111111111".into(),
            fields: vec![CustomField { name: "Expiration (MM/AA)".into(), value: "05/27".into(), hidden: false }, CustomField { name: "Code de sécurité".into(), value: "123".into(), hidden: true }], ..Default::default() });
        v.add(EntryInput { kind: EntryKind::Wifi, title: "Maison".into(), username: "Box".into(), password: "wifi-pass".into(),
            fields: vec![CustomField { name: "Sécurité (WPA, WEP ou aucune)".into(), value: "WPA2".into(), hidden: false }], ..Default::default() });
        let text = export(&v, 1_766_000_000).unwrap();
        assert!(looks_like(&text));
        let j: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(j["accounts"][0]["items"][0]["credentials"][0]["type"], "basic-auth");
        assert_eq!(j["accounts"][0]["items"][1]["credentials"][0]["expiryDate"]["value"], "2027-05");

        let mut w = VaultData::default();
        let r = import(&mut w, &text).unwrap();
        assert_eq!(r.imported, 3);
        let g = &w.entries[0];
        assert_eq!((g.username.as_str(), g.password.as_str(), g.folder.as_str()), ("moi", "S3cret!", "Travail"));
        assert_eq!(g.totp.as_deref(), Some("JBSWY3DPEHPK3PXP"));
        assert_eq!(g.tags, vec!["dev".to_string()]);
        assert_eq!(g.passkeys.len(), 1);
        assert_eq!(g.passkeys[0].private_key, STANDARD.encode([1u8, 2, 3]));
        assert_eq!(g.fields[0].name, "PIN");
        assert!(g.fields[0].hidden);
        assert_eq!(g.notes, "note");
        let c = &w.entries[1];
        assert_eq!(c.kind, EntryKind::Card);
        assert!(c.fields.iter().any(|f| f.value == "05/27"));
        assert_eq!(w.entries[2].kind, EntryKind::Wifi);
        // Réimporter ne crée pas de doublons.
        assert_eq!(import(&mut w, &text).unwrap().skipped, 3);
    }

    #[test]
    fn imports_foreign_export() {
        let text = r#"{"version":{"major":1,"minor":0},"exporterRpId":"bitwarden.com","exporterDisplayName":"Bitwarden","timestamp":1,
          "accounts":[{"id":"YQ","username":"","email":"a@b.c","collections":[],"items":[
            {"id":"aQ","title":"Exemple","scope":{"urls":["https://exemple.fr"],"androidApps":[]},"credentials":[
              {"type":"basic-auth","username":{"fieldType":"string","value":"u"},"password":{"fieldType":"concealed-string","value":"p"}},
              {"type":"totp","secret":"JBSWY3DPEHPK3PXP","period":60,"digits":8,"algorithm":"sha256"}]}]}]}"#;
        let mut v = VaultData::default();
        let r = import(&mut v, text).unwrap();
        assert_eq!(r.format, "CXF (Bitwarden)");
        let t = v.entries[0].totp.clone().unwrap();
        assert!(t.contains("period=60") && t.contains("digits=8") && t.contains("SHA256"));
        assert!(crate::totp::code_at(&t, 0).unwrap().code.len() == 8);
    }
}
