//! Import depuis Chrome/Edge/Firefox (CSV), Bitwarden (CSV/JSON non chiffré),
//! KeePass / KeePassXC (CSV ou XML) et CSV générique ; export CSV.

use crate::error::{Error, Result};
use crate::model::{CustomField, EntryInput, EntryKind, VaultData};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Csv,
    BitwardenJson,
    KeepassXml,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportResult {
    pub imported: usize,
    pub skipped: usize,
    pub format: String,
}

/// Devine le format d'après le contenu.
pub fn detect(content: &str) -> Source {
    let t = content.trim_start_matches('\u{feff}').trim_start();
    if t.starts_with('{') {
        Source::BitwardenJson
    } else if t.starts_with('<') {
        Source::KeepassXml
    } else {
        Source::Csv
    }
}

pub fn parse(content: &str) -> Result<(Vec<EntryInput>, String)> {
    let content = content.trim_start_matches('\u{feff}');
    match detect(content) {
        Source::BitwardenJson => Ok((parse_bitwarden_json(content)?, "Bitwarden (JSON)".into())),
        Source::KeepassXml => Ok((parse_keepass_xml(content)?, "KeePass (XML)".into())),
        Source::Csv => parse_csv(content),
    }
}

/// Importe dans le coffre en ignorant les doublons exacts.
pub fn import_into(v: &mut VaultData, content: &str) -> Result<ImportResult> {
    if crate::cxf::looks_like(content) {
        return crate::cxf::import(v, content);
    }
    let (items, format) = parse(content)?;
    Ok(add_items(v, items, format))
}

fn add_items(v: &mut VaultData, items: Vec<EntryInput>, format: String) -> ImportResult {
    let mut res = ImportResult { format, ..Default::default() };
    for it in items {
        let dup = v.entries.iter().any(|e| {
            e.title == it.title && e.username == it.username && e.password == it.password && e.urls.first() == it.urls.first()
        });
        if dup || (it.title.is_empty() && it.username.is_empty() && it.password.is_empty() && it.notes.is_empty()) {
            res.skipped += 1;
        } else {
            v.add(it);
            res.imported += 1;
        }
    }
    res
}

/// Import direct d'un fichier KeePass / KeePassXC (.kdbx, versions 3 et 4).
pub fn import_kdbx(v: &mut VaultData, bytes: &[u8], password: &str) -> Result<ImportResult> {
    import_kdbx_with(v, bytes, password, None)
}

/// Comme [`import_kdbx`], avec en plus un fichier-clé KeePass (`.key`, `.keyx`)
/// quand la base en demande un. Le mot de passe peut alors être vide.
pub fn import_kdbx_with(v: &mut VaultData, bytes: &[u8], password: &str, keyfile: Option<&[u8]>) -> Result<ImportResult> {
    let mut key = keepass::DatabaseKey::new();
    if !password.is_empty() || keyfile.is_none() {
        key = key.with_password(password);
    }
    if let Some(kf) = keyfile {
        key = key
            .with_keyfile(&mut std::io::Cursor::new(kf))
            .map_err(|e| Error::Import(format!("fichier-clé illisible : {e}")))?;
    }
    let db = keepass::Database::open(&mut std::io::Cursor::new(bytes), key).map_err(|e| {
        let m = e.to_string();
        if m.to_lowercase().contains("key") || m.to_lowercase().contains("hmac") || m.to_lowercase().contains("password") {
            Error::Import(if keyfile.is_some() { "mot de passe ou fichier-clé KeePass incorrect" } else { "mot de passe KeePass incorrect (fichier-clé manquant ?)" }.into())
        } else {
            Error::Import(format!("fichier KeePass illisible : {m}"))
        }
    })?;
    let recycle = db.meta.recyclebin_uuid;
    let root_id = db.root().id().uuid();
    let groups: std::collections::HashMap<_, _> = db
        .iter_all_groups()
        .map(|g| (g.id().uuid(), (g.name.clone(), g.parent().map(|p| p.id().uuid()))))
        .collect();
    let mut items = Vec::new();
    for e in db.iter_all_entries() {
        // Chemin du groupe (sans le groupe racine) ; la corbeille KeePass est ignorée.
        let mut path: Vec<String> = Vec::new();
        let mut in_bin = false;
        let mut g = Some(e.parent().id().uuid());
        let mut depth = 0;
        while let Some(id) = g {
            depth += 1;
            if Some(id) == recycle {
                in_bin = true;
            }
            let Some((name, parent)) = groups.get(&id) else { break };
            if id != root_id {
                path.push(name.clone());
            }
            g = if depth > 64 { None } else { *parent };
        }
        if in_bin {
            continue;
        }
        path.reverse();
        let get = |k: &str| e.get(k).unwrap_or("").to_string();
        let mut input = EntryInput {
            title: get("Title"),
            username: get("UserName"),
            password: get("Password"),
            urls: Some(get("URL")).filter(|u| !u.trim().is_empty()).into_iter().collect(),
            notes: get("Notes"),
            folder: path.join("/"),
            tags: e.tags.clone(),
            ..Default::default()
        };
        if let Some(otp) = e.get_raw_otp_value() {
            if crate::totp::parse(otp).is_ok() {
                input.totp = Some(otp.to_string());
            }
        }
        for (k, val) in e.fields.iter() {
            if ["Title", "UserName", "Password", "URL", "Notes", "otp"].contains(&k.as_str()) || k.starts_with("TimeOtp") || k.starts_with("HmacOtp") {
                continue;
            }
            let value = e.get(k).unwrap_or("").to_string();
            if !value.is_empty() {
                input.fields.push(crate::model::CustomField { name: k.clone(), value, hidden: val.is_protected() });
            }
        }
        items.push(input);
    }
    Ok(add_items(v, items, "KeePass (.kdbx)".into()))
}

#[derive(Default)]
struct Cols {
    title: Option<usize>,
    username: Option<usize>,
    password: Option<usize>,
    url: Option<usize>,
    notes: Option<usize>,
    totp: Option<usize>,
    tags: Option<usize>,
    folder: Option<usize>,
    favorite: Option<usize>,
    kind: Option<usize>,
    fields: Option<usize>,
}

fn parse_csv(content: &str) -> Result<(Vec<EntryInput>, String)> {
    let delim = sniff_delimiter(content);
    let mut rdr = csv::ReaderBuilder::new().delimiter(delim).flexible(true).from_reader(content.as_bytes());
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| Error::Import(e.to_string()))?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    // Le premier nom de la liste est prioritaire (ex. « username » avant « email »).
    let find = |names: &[&str]| names.iter().find_map(|n| headers.iter().position(|h| h == n));
    let c = Cols {
        title: find(&["name", "title", "account", "titre", "nom"]),
        username: find(&["username", "login_username", "login name", "user", "user name", "login", "identifiant", "email", "username2"]),
        password: find(&["password", "login_password", "mot de passe", "pass", "pwd"]),
        url: find(&["url", "login_uri", "web site", "website", "uri", "site", "matchurl"]),
        notes: find(&["note", "notes", "comments", "comment", "extra"]),
        totp: find(&["totp", "login_totp", "otpauth", "one-time password", "otpurl", "otpsecret", "otp"]),
        tags: find(&["tags", "labels"]),
        folder: find(&["folder", "group", "grouping", "dossier", "groupe", "category", "vault"]),
        favorite: find(&["favorite", "fav", "favorite status"]),
        kind: find(&["type"]),
        fields: find(&["fields"]),
    };
    if c.password.is_none() && c.notes.is_none() {
        return Err(Error::Import("colonnes non reconnues (il faut au moins « password » ou « notes »)".into()));
    }
    let has = |n: &str| headers.iter().any(|h| h == n);
    let format = if has("login_uri") {
        "Bitwarden (CSV)"
    } else if has("rffieldsv2") || (has("pwd") && has("matchurl")) {
        "RoboForm (CSV)"
    } else if has("otpsecret") || has("username2") {
        "Dashlane (CSV)"
    } else if has("grouping") && has("extra") {
        "LastPass (CSV)"
    } else if has("vault") && has("createtime") {
        "Proton Pass (CSV)"
    } else if has("one-time password") || has("archived status") || has("otpauth") {
        "1Password (CSV)"
    } else if headers.iter().any(|h| h == "login name") || (headers.iter().any(|h| h == "group") && headers.iter().any(|h| h == "title")) {
        "KeePass (CSV)"
    } else if headers.iter().any(|h| h == "httprealm") {
        "Firefox (CSV)"
    } else if headers == ["name", "url", "username", "password"] || headers == ["name", "url", "username", "password", "note"] {
        "Chrome / Edge (CSV)"
    } else {
        "CSV"
    };
    let mut out = Vec::new();
    for rec in rdr.records() {
        let rec = rec.map_err(|e| Error::Import(e.to_string()))?;
        let get = |i: Option<usize>| i.and_then(|i| rec.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
        let url = get(c.url);
        let mut title = get(c.title);
        if title.is_empty() {
            title = crate::model::host_of(&url).unwrap_or_else(|| get(c.username));
        }
        let kind = match get(c.kind).to_lowercase().as_str() {
            "note" | "securenote" => EntryKind::Note,
            "card" => EntryKind::Card,
            "identity" => EntryKind::Identity,
            "bookmark" => EntryKind::Bookmark,
            "ssh" => EntryKind::Ssh,
            "wifi" => EntryKind::Wifi,
            "license" => EntryKind::License,
            "document" => EntryKind::Document,
            _ => EntryKind::Login,
        };
        let tags = get(c.tags).split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
        let folder = get(c.folder)
            .split(['/', '\\'])
            .map(str::trim)
            .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("root") && !t.eq_ignore_ascii_case("racine"))
            .collect::<Vec<_>>()
            .join("/");
        let fields = get(c.fields)
            .lines()
            .filter_map(|l| l.split_once(": "))
            .map(|(n, v)| CustomField { name: n.into(), value: v.into(), hidden: false })
            .collect();
        let totp = Some(get(c.totp)).filter(|t| !t.is_empty());
        out.push(EntryInput {
            kind,
            title,
            username: get(c.username),
            password: get(c.password),
            urls: if url.is_empty() { vec![] } else { vec![url] },
            notes: get(c.notes),
            tags,
            folder,
            totp,
            favorite: matches!(get(c.favorite).to_lowercase().as_str(), "1" | "true" | "yes" | "oui"),
            fields,
            identity: None,
            ssh_public_key: String::new(),
            expires_days: 0,
        });
    }
    Ok((out, format.into()))
}

fn sniff_delimiter(content: &str) -> u8 {
    let first = content.lines().next().unwrap_or("");
    [b',', b';', b'\t']
        .into_iter()
        .max_by_key(|d| first.bytes().filter(|b| b == d).count())
        .unwrap_or(b',')
}

fn parse_bitwarden_json(content: &str) -> Result<Vec<EntryInput>> {
    let v: serde_json::Value = serde_json::from_str(content)?;
    if v.get("encrypted").and_then(|e| e.as_bool()) == Some(true) {
        return Err(Error::Import("export Bitwarden chiffré : exporte en JSON non chiffré".into()));
    }
    let folders: std::collections::HashMap<String, String> = v
        .get("folders")
        .and_then(|f| f.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|f| Some((f.get("id")?.as_str()?.to_string(), f.get("name")?.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let items = v.get("items").and_then(|i| i.as_array()).ok_or_else(|| Error::Import("pas de champ « items »".into()))?;
    let s = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut out = Vec::new();
    for it in items {
        let typ = it.get("type").and_then(|t| t.as_i64()).unwrap_or(1);
        let login = it.get("login").cloned().unwrap_or(serde_json::Value::Null);
        let urls = login
            .get("uris")
            .and_then(|u| u.as_array())
            .map(|a| a.iter().map(|u| s(u, "uri")).filter(|u| !u.is_empty()).collect())
            .unwrap_or_default();
        let mut fields: Vec<CustomField> = it
            .get("fields")
            .and_then(|f| f.as_array())
            .map(|a| {
                a.iter()
                    .map(|f| CustomField {
                        name: s(f, "name"),
                        value: s(f, "value"),
                        hidden: f.get("type").and_then(|t| t.as_i64()) == Some(1),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut username = s(&login, "username");
        let mut password = s(&login, "password");
        if typ == 3 {
            if let Some(card) = it.get("card") {
                username = s(card, "cardholderName");
                password = s(card, "number");
                for (k, label) in [("expMonth", "Mois d'expiration"), ("expYear", "Année d'expiration"), ("code", "Code de sécurité"), ("brand", "Marque")] {
                    let val = s(card, k);
                    if !val.is_empty() {
                        fields.push(CustomField { name: label.into(), value: val, hidden: k == "code" });
                    }
                }
            }
        }
        let folder = it
            .get("folderId")
            .and_then(|f| f.as_str())
            .and_then(|f| folders.get(f))
            .cloned()
            .unwrap_or_default();
        let identity = it.get("identity").filter(|_| typ == 4).map(|i| crate::model::Identity {
            civility: s(i, "title"),
            first_name: s(i, "firstName"),
            last_name: s(i, "lastName"),
            email: s(i, "email"),
            phone: s(i, "phone"),
            company: s(i, "company"),
            address1: s(i, "address1"),
            address2: s(i, "address2"),
            postal_code: s(i, "postalCode"),
            city: s(i, "city"),
            region: s(i, "state"),
            country: s(i, "country"),
            birth_date: String::new(),
        });
        out.push(EntryInput {
            kind: match typ {
                2 => EntryKind::Note,
                3 => EntryKind::Card,
                4 => EntryKind::Identity,
                _ => EntryKind::Login,
            },
            title: s(it, "name"),
            username,
            password,
            urls,
            notes: s(it, "notes"),
            tags: Vec::new(),
            folder,
            identity,
            ssh_public_key: String::new(),
            expires_days: 0,
            totp: Some(s(&login, "totp")).filter(|t| !t.is_empty()),
            favorite: it.get("favorite").and_then(|f| f.as_bool()).unwrap_or(false),
            fields,
        });
    }
    Ok(out)
}

fn parse_keepass_xml(content: &str) -> Result<Vec<EntryInput>> {
    let mut r = Reader::from_str(content);
    r.config_mut().trim_text(true);
    let mut out = Vec::new();
    let mut path: Vec<String> = Vec::new(); // pile des éléments
    let mut groups: Vec<String> = Vec::new(); // pile des noms de groupes
    let mut in_history = 0usize;
    let mut cur: Option<EntryInput> = None;
    let (mut key, mut val) = (String::new(), String::new());
    loop {
        match r.read_event().map_err(|e| Error::Import(format!("XML : {e}")))? {
            Event::Start(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Group" => groups.push(String::new()),
                    "History" => in_history += 1,
                    "Entry" if in_history == 0 => cur = Some(EntryInput::default()),
                    "String" => {
                        key.clear();
                        val.clear();
                    }
                    _ => {}
                }
                path.push(name);
            }
            Event::Text(t) => {
                let text = t.unescape().map_err(|e| Error::Import(e.to_string()))?.to_string();
                let parent = path.get(path.len().wrapping_sub(2)).map(String::as_str);
                match (path.last().map(String::as_str), parent) {
                    (Some("Name"), Some("Group")) => {
                        if let Some(g) = groups.last_mut() {
                            *g = text;
                        }
                    }
                    (Some("Key"), Some("String")) => key = text,
                    (Some("Value"), Some("String")) => val = text,
                    _ => {}
                }
            }
            Event::End(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                path.pop();
                match name.as_str() {
                    "Group" => {
                        groups.pop();
                    }
                    "History" => in_history -= 1,
                    "String" if in_history == 0 => {
                        if let Some(c) = cur.as_mut() {
                            match key.as_str() {
                                "Title" => c.title = val.clone(),
                                "UserName" => c.username = val.clone(),
                                "Password" => c.password = val.clone(),
                                "URL" => {
                                    if !val.is_empty() {
                                        c.urls.push(val.clone())
                                    }
                                }
                                "Notes" => c.notes = val.clone(),
                                "otp" | "TOTP Seed" => c.totp = Some(val.clone()).filter(|v| !v.is_empty()),
                                _ if !val.is_empty() => c.fields.push(CustomField { name: key.clone(), value: val.clone(), hidden: false }),
                                _ => {}
                            }
                        }
                    }
                    "Entry" if in_history == 0 => {
                        if let Some(mut c) = cur.take() {
                            let trash = groups.iter().any(|g| g == "Recycle Bin" || g == "Corbeille");
                            if !trash {
                                // Le premier groupe est la racine du fichier : on l'ignore.
                                c.folder = groups.iter().skip(1).filter(|g| !g.is_empty()).cloned().collect::<Vec<_>>().join("/");
                                out.push(c);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

/// Export CSV en clair (attention : à supprimer après usage).
pub fn export_csv(v: &VaultData) -> Result<String> {
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(["type", "name", "username", "password", "url", "notes", "totp", "tags", "folder", "favorite"])
        .map_err(|e| Error::Import(e.to_string()))?;
    for e in v.active() {
        let kind = match e.kind {
            EntryKind::Login => "login",
            EntryKind::Note => "note",
            EntryKind::Card => "card",
            EntryKind::Identity => "identity",
            EntryKind::Bookmark => "bookmark",
            EntryKind::Ssh => "ssh",
            EntryKind::Wifi => "wifi",
            EntryKind::License => "license",
            EntryKind::Document => "document",
        };
        w.write_record([
            kind,
            &e.title,
            &e.username,
            &e.password,
            &e.urls.join(" "),
            &e.notes,
            e.totp.as_deref().unwrap_or(""),
            &e.tags.join(","),
            &e.folder,
            if e.favorite { "1" } else { "0" },
        ])
        .map_err(|e| Error::Import(e.to_string()))?;
    }
    String::from_utf8(w.into_inner().map_err(|e| Error::Import(e.to_string()))?).map_err(|e| Error::Import(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kdbx_roundtrip() {
        let mut db = keepass::Database::new();
        {
            let mut root = db.root_mut();
            let mut g = root.add_group();
            g.name = "Banque".into();
            let mut e = g.add_entry();
            e.set_unprotected("Title", "Ma banque");
            e.set_unprotected("UserName", "moi");
            e.set_protected("Password", "S3cret!");
            e.set_unprotected("URL", "https://banque.fr");
            e.set_protected("Code client", "1234");
        }
        let mut buf = Vec::new();
        db.save(&mut buf, keepass::DatabaseKey::new().with_password("kp")).unwrap();
        let mut v = VaultData::default();
        assert!(import_kdbx(&mut v, &buf, "faux").is_err());
        let r = import_kdbx(&mut v, &buf, "kp").unwrap();
        assert_eq!(r.imported, 1);
        let e = &v.entries[0];
        assert_eq!((e.title.as_str(), e.password.as_str(), e.folder.as_str()), ("Ma banque", "S3cret!", "Banque"));
        assert_eq!(e.fields[0].name, "Code client");
        assert!(e.fields[0].hidden);
    }

    #[test]
    fn kdbx_with_keyfile() {
        let mut db = keepass::Database::new();
        db.root_mut().add_entry().set_unprotected("Title", "Avec fichier-clé");
        let keyfile = b"une cle aleatoire de test pour keepass 0123456789".to_vec();
        let key = keepass::DatabaseKey::new()
            .with_password("kp")
            .with_keyfile(&mut std::io::Cursor::new(&keyfile))
            .unwrap();
        let mut buf = Vec::new();
        db.save(&mut buf, key).unwrap();
        let mut v = VaultData::default();
        assert!(import_kdbx(&mut v, &buf, "kp").is_err(), "fichier-clé exigé");
        let r = import_kdbx_with(&mut v, &buf, "kp", Some(&keyfile)).unwrap();
        assert_eq!(r.imported, 1);
    }

    #[test]
    fn chrome_csv() {
        let csv = "name,url,username,password,note\nGitHub,https://github.com/login,moi,s3cret,\n,https://www.free.fr,a,b,n\n";
        let (items, f) = parse(csv).unwrap();
        assert_eq!(f, "Chrome / Edge (CSV)");
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].title, "free.fr");
    }

    #[test]
    fn bitwarden_csv() {
        let csv = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
                   Perso,1,login,Mail,,\"PIN: 1234\",0,https://mail.com,me,pw,JBSWY3DPEHPK3PXP\n,,note,Note,texte,,0,,,,\n";
        let (items, f) = parse(csv).unwrap();
        assert_eq!(f, "Bitwarden (CSV)");
        assert!(items[0].favorite);
        assert_eq!(items[0].folder, "Perso");
        assert_eq!(items[0].fields[0].value, "1234");
        assert_eq!(items[0].totp.as_deref(), Some("JBSWY3DPEHPK3PXP"));
        assert_eq!(items[1].kind, EntryKind::Note);
    }

    #[test]
    fn keepass_csv_semicolon() {
        let csv = "\"Group\";\"Title\";\"Username\";\"Password\";\"URL\";\"Notes\"\n\"Root/Banque\";\"BNP\";\"u\";\"p\";\"bnp.fr\";\"\"\n";
        let (items, f) = parse(csv).unwrap();
        assert_eq!(f, "KeePass (CSV)");
        assert_eq!(items[0].folder, "Banque");
    }

    #[test]
    fn bitwarden_json() {
        let j = r#"{"encrypted":false,"folders":[{"id":"f1","name":"Jeux"}],"items":[
          {"type":1,"name":"Steam","folderId":"f1","favorite":false,"notes":null,
           "login":{"username":"gamer","password":"pw","totp":null,"uris":[{"uri":"https://store.steampowered.com"}]}},
          {"type":3,"name":"Visa","card":{"cardholderName":"MOI","number":"4111","code":"123"}}]}"#;
        let (items, _) = parse(j).unwrap();
        assert_eq!(items[0].folder, "Jeux");
        assert_eq!(items[0].urls.len(), 1);
        assert_eq!(items[1].kind, EntryKind::Card);
        assert!(items[1].fields.iter().any(|f| f.hidden));
    }

    #[test]
    fn keepass_xml() {
        let x = r#"<?xml version="1.0"?><KeePassFile><Root><Group><Name>Base</Name>
          <Group><Name>Web</Name><Entry><String><Key>Title</Key><Value>Forum</Value></String>
          <String><Key>Password</Key><Value>a&amp;b</Value></String><String><Key>URL</Key><Value>forum.fr</Value></String>
          <History><Entry><String><Key>Title</Key><Value>Vieux</Value></String></Entry></History></Entry></Group>
          <Group><Name>Recycle Bin</Name><Entry><String><Key>Title</Key><Value>Supprimé</Value></String></Entry></Group>
          </Group></Root></KeePassFile>"#;
        let (items, _) = parse(x).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Forum");
        assert_eq!(items[0].password, "a&b");
        assert_eq!(items[0].folder, "Web");
    }

    #[test]
    fn other_managers() {
        let lp = "url,username,password,totp,extra,name,grouping,fav\nhttps://a.com,u,p,,note,A,Perso,1\n";
        let (i, f) = parse(lp).unwrap();
        assert_eq!((f.as_str(), i[0].folder.as_str(), i[0].notes.as_str(), i[0].favorite), ("LastPass (CSV)", "Perso", "note", true));
        let rf = "Name,Url,MatchUrl,Login,Pwd,Note,Folder,RfFieldsV2\nB,https://b.com,,bob,secret,,/Travail,\n";
        let (i, f) = parse(rf).unwrap();
        assert_eq!((f.as_str(), i[0].username.as_str(), i[0].password.as_str(), i[0].folder.as_str()), ("RoboForm (CSV)", "bob", "secret", "Travail"));
        let op = "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\nC,c.com,cc,pw,,false,false,x,\n";
        assert_eq!(parse(op).unwrap().1, "1Password (CSV)");
        let dl = "username,username2,username3,title,password,note,url,category,otpSecret\nd,,,D,pw,,d.com,Jeux,\n";
        let (i, f) = parse(dl).unwrap();
        assert_eq!((f.as_str(), i[0].folder.as_str()), ("Dashlane (CSV)", "Jeux"));
        let pp = "type,name,url,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,E,e.com,mail@e.com,eu,pw,,,1,2,Perso\n";
        let (i, f) = parse(pp).unwrap();
        assert_eq!((f.as_str(), i[0].username.as_str()), ("Proton Pass (CSV)", "eu"));
    }

    #[test]
    fn import_dedup_and_export() {
        let mut v = VaultData::default();
        let csv = "name,url,username,password\nA,a.com,u,p\n";
        assert_eq!(import_into(&mut v, csv).unwrap().imported, 1);
        assert_eq!(import_into(&mut v, csv).unwrap().skipped, 1);
        let out = export_csv(&v).unwrap();
        let (back, _) = parse(&out).unwrap();
        assert_eq!(back[0].title, "A");
    }
}
