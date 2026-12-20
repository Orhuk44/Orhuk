//! Modèle de données du coffre (déchiffré).

use crate::now_ms;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroize;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    #[default]
    Login,
    Note,
    Card,
    Identity,
    Bookmark,
    Ssh,
    /// Réseau Wi-Fi : SSID dans `username`, mot de passe dans `password`.
    Wifi,
    /// Licence logicielle : titulaire dans `username`, clé dans `password`.
    License,
    /// Pièce d'identité : numéro dans `username`, détails en champs.
    Document,
}

/// Identité utilisée pour remplir les formulaires (inscription, livraison…).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Identity {
    pub civility: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub address1: String,
    pub address2: String,
    pub postal_code: String,
    pub city: String,
    pub region: String,
    pub country: String,
    pub birth_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PasswordHistoryItem {
    pub password: String,
    pub changed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomField {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub id: Uuid,
    #[serde(default)]
    pub kind: EntryKind,
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Dossier, chemin séparé par des « / » (ex. « Travail/Banque »).
    #[serde(default)]
    pub folder: String,
    /// Secret TOTP (base32) ou URI otpauth://
    #[serde(default)]
    pub totp: Option<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub fields: Vec<CustomField>,
    #[serde(default)]
    pub identity: Option<Identity>,
    /// Clé SSH : clé publique (la clé privée est dans `password`, la phrase de passe dans un champ).
    #[serde(default)]
    pub ssh_public_key: String,
    /// Date de mise à la corbeille (None = entrée active).
    #[serde(default)]
    pub trashed: Option<i64>,
    /// Pièces jointes chiffrées avec le coffre.
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    /// Anciennes versions de l'entrée (10 au plus).
    #[serde(default)]
    pub versions: Vec<EntryVersion>,
    /// Rappel de changement du mot de passe, en jours (0 = aucun).
    #[serde(default)]
    pub expires_days: u32,
    #[serde(default)]
    pub history: Vec<PasswordHistoryItem>,
    pub created: i64,
    pub modified: i64,
    /// Date du dernier changement de mot de passe (pour l'audit).
    #[serde(default)]
    pub password_changed: i64,
    /// Clés d'accès (passkeys WebAuthn) de ce compte.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passkeys: Vec<crate::passkey::Passkey>,
    /// Archivée : gardée mais cachée de la recherche et du remplissage.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.password.zeroize();
        self.notes.zeroize();
        if let Some(t) = self.totp.as_mut() {
            t.zeroize();
        }
        for h in self.history.iter_mut() {
            h.password.zeroize();
        }
        for p in self.passkeys.iter_mut() {
            p.private_key.zeroize();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub id: Uuid,
    pub name: String,
    pub mime: String,
    pub size: usize,
    /// Contenu en base64.
    pub data: String,
    pub added: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntryVersion {
    pub saved: i64,
    pub data: EntryInput,
}

pub const MAX_ATTACHMENT: usize = 5 * 1024 * 1024;

/// Données saisies dans l'interface pour créer/modifier une entrée.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntryInput {
    #[serde(default)]
    pub kind: EntryKind,
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub totp: Option<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub fields: Vec<CustomField>,
    #[serde(default)]
    pub identity: Option<Identity>,
    #[serde(default)]
    pub ssh_public_key: String,
    #[serde(default)]
    pub expires_days: u32,
}

fn clean_folder(f: &str) -> String {
    f.split(['/', '\\']).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/")
}

fn clean_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    out.sort_by_key(|t| t.to_lowercase());
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

impl Entry {
    pub fn new(input: EntryInput) -> Self {
        let now = now_ms();
        Entry {
            id: Uuid::new_v4(),
            kind: input.kind,
            title: input.title.trim().to_string(),
            username: input.username,
            password: input.password,
            urls: input.urls.into_iter().filter(|u| !u.trim().is_empty()).collect(),
            notes: input.notes,
            tags: clean_tags(input.tags),
            folder: clean_folder(&input.folder),
            totp: input.totp.filter(|t| !t.trim().is_empty()),
            favorite: input.favorite,
            fields: input.fields,
            identity: input.identity,
            ssh_public_key: input.ssh_public_key.trim().to_string(),
            expires_days: input.expires_days,
            trashed: None,
            attachments: Vec::new(),
            versions: Vec::new(),
            history: Vec::new(),
            created: now,
            modified: now,
            password_changed: now,
            passkeys: Vec::new(),
            archived: false,
        }
    }

    /// Contenu modifiable de l'entrée, sous forme de saisie.
    pub fn to_input(&self) -> EntryInput {
        EntryInput {
            kind: self.kind.clone(),
            title: self.title.clone(),
            username: self.username.clone(),
            password: self.password.clone(),
            urls: self.urls.clone(),
            notes: self.notes.clone(),
            tags: self.tags.clone(),
            folder: self.folder.clone(),
            totp: self.totp.clone(),
            favorite: self.favorite,
            fields: self.fields.clone(),
            identity: self.identity.clone(),
            ssh_public_key: self.ssh_public_key.clone(),
            expires_days: self.expires_days,
        }
    }

    pub fn apply(&mut self, input: EntryInput) {
        let now = now_ms();
        let before = self.to_input();
        if before != input {
            self.versions.insert(0, EntryVersion { saved: self.modified, data: before });
            self.versions.truncate(10);
        }
        if input.password != self.password {
            if !self.password.is_empty() {
                self.history.insert(
                    0,
                    PasswordHistoryItem { password: std::mem::take(&mut self.password), changed: now },
                );
                self.history.truncate(10);
            }
            self.password_changed = now;
        }
        self.kind = input.kind;
        self.title = input.title.trim().to_string();
        self.username = input.username;
        self.password = input.password;
        self.urls = input.urls.into_iter().filter(|u| !u.trim().is_empty()).collect();
        self.notes = input.notes;
        self.tags = clean_tags(input.tags);
        self.folder = clean_folder(&input.folder);
        self.identity = input.identity;
        self.ssh_public_key = input.ssh_public_key.trim().to_string();
        self.expires_days = input.expires_days;
        self.totp = input.totp.filter(|t| !t.trim().is_empty());
        self.favorite = input.favorite;
        self.fields = input.fields;
        self.modified = now;
    }

    /// Recherche plein texte (titre, identifiant, URL, tags, notes).
    pub fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.title.to_lowercase().contains(&q)
            || self.username.to_lowercase().contains(&q)
            || self.urls.iter().any(|u| u.to_lowercase().contains(&q))
            || self.tags.iter().any(|t| t.to_lowercase().contains(&q))
            || self.notes.to_lowercase().contains(&q)
            || self.folder.to_lowercase().contains(&q)
            || self.identity.as_ref().is_some_and(|i| {
                [&i.first_name, &i.last_name, &i.email, &i.city, &i.company].iter().any(|f| f.to_lowercase().contains(&q))
            })
    }

    /// Domaine principal des URL, pour le remplissage dans le navigateur.
    pub fn domains(&self) -> Vec<String> {
        self.urls.iter().filter_map(|u| host_of(u)).collect()
    }
}

/// Domaine enregistrable (eTLD+1) : `mail.google.co.uk` → `google.co.uk`.
/// `None` pour une adresse IP, un nom local ou un suffixe public seul (`github.io`).
/// Domaine en Unicode (`xn--pypal-4ve.com` → `pаypal.com`).
fn unicode_host(host: &str) -> String {
    let (u, r) = idna::domain_to_unicode(host);
    if r.is_ok() { u } else { host.to_string() }
}

/// Forme « squelette » d'un nom : caractères qui se ressemblent ramenés à un seul.
fn skeleton(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let m = match c {
            'а' => 'a', 'е' | 'ё' => 'e', 'о' | 'ο' | '0' => 'o', 'р' | 'ρ' => 'p', 'с' | 'ϲ' => 'c', 'у' => 'y', 'х' => 'x',
            'і' | 'ı' | '1' | 'l' | '|' | 'ӏ' => 'l', 'ј' => 'j', 'ѕ' => 's', 'ԁ' => 'd', 'ɡ' => 'g', 'һ' => 'h', 'к' => 'k',
            'м' => 'm', 'т' => 't', 'в' => 'b', 'н' => 'h', '5' => 's', '3' => 'e', '-' | '_' => continue,
            c => c,
        };
        out.push(m);
    }
    out.replace("rn", "m").replace("vv", "w").replace("cl", "d")
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + usize::from(ca != *cb)).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

pub fn registrable(host: &str) -> Option<String> {
    if host.parse::<std::net::IpAddr>().is_ok() || !host.contains('.') {
        return None;
    }
    psl::domain_str(host).map(|d| d.to_string())
}

/// Domaine exact, ou sous-domaine d'une entrée qui n'est pas un suffixe public
/// (une entrée `github.io` ne doit pas servir pour `pirate.github.io`).
fn strict_match(host: &str, d: &str) -> bool {
    if host == d {
        return true;
    }
    if !host.ends_with(&format!(".{d}")) {
        return false;
    }
    registrable(d).is_some()
}

pub fn host_of(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let with_scheme = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}") };
    url::Url::parse(&with_scheme)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_lowercase()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tombstone {
    pub id: Uuid,
    pub deleted: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    /// Verrouillage automatique après N secondes d'inactivité (0 = jamais).
    pub auto_lock_secs: u32,
    /// Effacement du presse-papier après N secondes.
    pub clipboard_clear_secs: u32,
    /// Secret TOTP (base32) exigé au déverrouillage, si la 2FA est active.
    #[serde(default)]
    pub unlock_totp_secret: Option<String>,
    #[serde(default)]
    pub sync: Option<SyncSettings>,
    /// Clé API Have I Been Pwned (facultative) pour surveiller les adresses e-mail.
    #[serde(default)]
    pub hibp_api_key: Option<String>,
    /// Accès d'urgence par des proches (parts du secret distribuées).
    #[serde(default)]
    pub emergency: Option<EmergencyInfo>,
    /// Service d'alias e-mail (SimpleLogin ou addy.io) et sa clé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<AliasSettings>,
    /// Identité personnelle (clés X25519 + ML-KEM) pour les coffres partagés
    /// et l'accès d'urgence avec délai.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<crate::pki::Identity>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AliasSettings {
    /// « simplelogin » ou « addy ».
    pub provider: String,
    pub api_key: String,
    /// Domaine des alias (addy.io), facultatif.
    #[serde(default)]
    pub domain: String,
}

/// Description du partage d'accès d'urgence (le secret lui-même n'est pas gardé).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmergencyInfo {
    /// Nombre de parts nécessaires.
    pub threshold: u8,
    /// Nom des proches (une part chacun).
    pub holders: Vec<String>,
    pub created: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { auto_lock_secs: 300, clipboard_clear_secs: 20, unlock_totp_secret: None, sync: None, hibp_api_key: None, emergency: None, alias: None, identity: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncSettings {
    /// Dépôt GitHub privé, au format « propriétaire/nom ».
    pub repo: String,
    /// Chemin du fichier chiffré dans le dépôt.
    pub path: String,
    /// Jeton GitHub (fine-grained, accès « Contents » en lecture/écriture à ce seul dépôt).
    pub token: String,
    #[serde(default)]
    pub last_sync: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct VaultData {
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub tombstones: Vec<Tombstone>,
    #[serde(default)]
    pub settings: Settings,
    /// Dernière modification des réglages (pour la fusion).
    #[serde(default)]
    pub settings_modified: i64,
    /// Mots de passe générés récemment (30 jours), pour ne jamais en perdre un.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generated: Vec<GeneratedPassword>,
}

/// Mot de passe sorti du générateur, gardé 30 jours.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GeneratedPassword {
    pub password: String,
    pub at: i64,
    /// Site où il a été généré (extension), si connu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub site: String,
}

impl Drop for GeneratedPassword {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}

pub const GENERATED_KEEP_MS: i64 = 30 * 24 * 3600 * 1000;

impl VaultData {
    pub fn add(&mut self, input: EntryInput) -> &Entry {
        self.entries.push(Entry::new(input));
        self.entries.last().unwrap()
    }

    pub fn get(&self, id: Uuid) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn update(&mut self, id: Uuid, input: EntryInput) -> crate::Result<&Entry> {
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        e.apply(input);
        Ok(e)
    }

    /// Met l'entrée à la corbeille (restaurable).
    pub fn trash(&mut self, id: Uuid) -> crate::Result<()> {
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        let now = now_ms();
        e.trashed = Some(now);
        e.modified = now;
        Ok(())
    }

    pub fn restore(&mut self, id: Uuid) -> crate::Result<()> {
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        e.trashed = None;
        e.modified = now_ms();
        Ok(())
    }

    /// Suppression définitive (laisse une trace pour la synchro).
    pub fn delete(&mut self, id: Uuid) -> crate::Result<()> {
        let pos = self.entries.iter().position(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        self.entries.remove(pos);
        self.tombstones.push(Tombstone { id, deleted: now_ms() });
        Ok(())
    }

    /// Vide la corbeille des entrées plus vieilles que `max_age_ms` (0 = tout).
    pub fn purge_trash(&mut self, max_age_ms: i64) -> usize {
        let now = now_ms();
        let ids: Vec<Uuid> = self
            .entries
            .iter()
            .filter(|e| e.trashed.is_some_and(|t| now - t >= max_age_ms))
            .map(|e| e.id)
            .collect();
        for id in &ids {
            let _ = self.delete(*id);
        }
        ids.len()
    }

    /// Entrées actives (hors corbeille).
    pub fn active(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.trashed.is_none())
    }

    /// Site du coffre dont `host` est une imitation probable (hameçonnage) :
    /// `paypa1.com`, `rnicrosoft.com`, lettres cyrilliques… `None` si le site
    /// est connu du coffre ou ne ressemble à rien.
    pub fn lookalike(&self, host: &str) -> Option<String> {
        let host = host.trim_start_matches("www.").to_lowercase();
        let page = registrable(&host).unwrap_or_else(|| host.clone());
        let mut known: Vec<String> = self.fillable().filter(|e| e.kind == EntryKind::Login).flat_map(|e| e.domains()).filter_map(|d| registrable(&d).or(Some(d))).collect();
        known.sort();
        known.dedup();
        if known.contains(&page) {
            return None;
        }
        let label = |d: &str| d.split('.').next().unwrap_or("").to_string();
        let page_label = label(&unicode_host(&page));
        let page_sk = skeleton(&page_label);
        known.into_iter().find(|k| {
            let kl = label(k);
            // Même nom sous une autre extension (amazon.fr / amazon.com) : pas une imitation.
            kl != page_label && kl.chars().count() >= 4 && (skeleton(&kl) == page_sk || (page_label.chars().count() >= 5 && levenshtein(&kl, &page_label) == 1))
        })
    }

    /// Entrées proposées au remplissage (ni à la corbeille, ni archivées).
    pub fn fillable(&self) -> impl Iterator<Item = &Entry> {
        self.active().filter(|e| !e.archived)
    }

    /// Archive ou désarchive une entrée.
    pub fn set_archived(&mut self, id: Uuid, archived: bool) -> crate::Result<()> {
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        if e.archived != archived {
            e.archived = archived;
            e.modified = now_ms();
        }
        Ok(())
    }

    /// Retient un mot de passe généré et oublie ceux de plus de 30 jours.
    pub fn remember_generated(&mut self, password: &str, site: &str) {
        let now = now_ms();
        self.generated.retain(|g| now - g.at < GENERATED_KEEP_MS);
        self.generated.insert(0, GeneratedPassword { password: password.into(), at: now, site: site.into() });
        self.generated.truncate(200);
    }

    /// Mots de passe générés des 30 derniers jours, du plus récent au plus ancien.
    pub fn recent_generated(&self) -> Vec<&GeneratedPassword> {
        let now = now_ms();
        self.generated.iter().filter(|g| now - g.at < GENERATED_KEEP_MS).collect()
    }

    /// Tous les dossiers, y compris les dossiers parents implicites.
    pub fn all_folders(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in self.active() {
            let parts: Vec<&str> = e.folder.split('/').filter(|p| !p.is_empty()).collect();
            for i in 1..=parts.len() {
                out.push(parts[..i].join("/"));
            }
        }
        out.sort_by_key(|f| f.to_lowercase());
        out.dedup();
        out
    }

    /// Correspondance stricte, pour le remplissage automatique : la page doit être
    /// le domaine de l'entrée ou l'un de ses sous-domaines (jamais un parent).
    pub fn for_domain_strict(&self, host: &str) -> Vec<&Entry> {
        let host = host.trim_start_matches("www.").to_lowercase();
        if host.is_empty() {
            return Vec::new();
        }
        self.fillable().filter(|e| e.domains().iter().any(|d| strict_match(&host, d))).collect()
    }

    pub fn add_attachment(&mut self, id: Uuid, name: &str, mime: &str, data_b64: String) -> crate::Result<Uuid> {
        let size = data_b64.len() / 4 * 3;
        if size > MAX_ATTACHMENT {
            return Err(crate::Error::Invalid("pièce jointe trop grosse (5 Mo maximum)".into()));
        }
        let total: usize = self.entries.iter().flat_map(|e| e.attachments.iter()).map(|a| a.size).sum();
        if total + size > 4 * MAX_ATTACHMENT {
            return Err(crate::Error::Invalid("pièces jointes limitées à 20 Mo pour tout le coffre".into()));
        }
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        let att = Attachment {
            id: Uuid::new_v4(),
            name: name.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).collect(),
            mime: mime.into(),
            size,
            data: data_b64,
            added: now_ms(),
        };
        let aid = att.id;
        e.attachments.push(att);
        e.modified = now_ms();
        Ok(aid)
    }

    pub fn remove_attachment(&mut self, id: Uuid, att: Uuid) -> crate::Result<()> {
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        e.attachments.retain(|a| a.id != att);
        e.modified = now_ms();
        Ok(())
    }

    /// Restaure une ancienne version (la version actuelle passe dans l'historique).
    pub fn restore_version(&mut self, id: Uuid, index: usize) -> crate::Result<()> {
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or(crate::Error::NotFound)?;
        let v = e.versions.get(index).cloned().ok_or(crate::Error::NotFound)?;
        e.apply(v.data);
        Ok(())
    }

    /// Groupes de connexions en double (même site et même identifiant).
    pub fn duplicates(&self) -> Vec<Vec<Uuid>> {
        let mut groups: std::collections::BTreeMap<(String, String), Vec<Uuid>> = Default::default();
        for e in self.active().filter(|e| e.kind == EntryKind::Login) {
            let host = e.domains().into_iter().next().unwrap_or_else(|| e.title.to_lowercase());
            groups.entry((host, e.username.to_lowercase())).or_default().push(e.id);
        }
        groups.into_values().filter(|g| g.len() > 1).collect()
    }

    /// Fusionne des doublons : garde le plus récent, y ajoute les adresses,
    /// tags et notes des autres, puis met les autres à la corbeille.
    pub fn merge_duplicates(&mut self, ids: &[Uuid]) -> crate::Result<Uuid> {
        let mut list: Vec<Entry> = ids.iter().filter_map(|id| self.get(*id).cloned()).collect();
        if list.len() < 2 {
            return Err(crate::Error::Invalid("il faut au moins deux entrées".into()));
        }
        list.sort_by_key(|e| std::cmp::Reverse(e.modified));
        let keep = list[0].id;
        let mut input = list[0].to_input();
        for other in &list[1..] {
            for u in &other.urls {
                if !input.urls.contains(u) {
                    input.urls.push(u.clone());
                }
            }
            input.tags.extend(other.tags.iter().cloned());
            if !other.notes.is_empty() && !input.notes.contains(&other.notes) {
                input.notes = format!("{}\n{}", input.notes, other.notes).trim().to_string();
            }
            if input.totp.is_none() {
                input.totp = other.totp.clone();
            }
        }
        self.update(keep, input)?;
        for other in &list[1..] {
            self.trash(other.id)?;
        }
        Ok(keep)
    }

    pub fn all_tags(&self) -> Vec<String> {
        clean_tags(self.active().flat_map(|e| e.tags.clone()).collect())
    }

    /// Entrées dont une URL correspond au domaine donné (ou à un parent).
    /// Correspondance large (choix manuel dans l'extension) : même domaine enregistrable
    /// (ex. `accounts.google.com` et `mail.google.com`), d'après la liste publique des suffixes.
    /// Entrées pour une application Android : d'abord celles liées à l'app
    /// (`androidapp://paquet`, format Bitwarden), puis celles dont le site
    /// ressemble au nom du paquet (`com.instagram.android` → instagram.com).
    pub fn for_android_app(&self, package: &str) -> Vec<&Entry> {
        let package = package.trim().to_lowercase();
        if package.is_empty() {
            return Vec::new();
        }
        let link = format!("androidapp://{package}");
        let mut exact: Vec<&Entry> = self
            .active()
            .filter(|e| e.urls.iter().any(|u| u.trim().to_lowercase() == link))
            .collect();
        if !exact.is_empty() {
            return exact;
        }
        const GENERIC: &[&str] = &[
            "com", "org", "net", "fr", "io", "app", "android", "mobile", "client", "apps", "www", "google", "mobileapp",
        ];
        let parts: Vec<&str> = package.split('.').collect();
        // Domaine inversé : com.exemple.app → exemple.com
        let reversed = if parts.len() >= 2 { Some(format!("{}.{}", parts[1], parts[0])) } else { None };
        let labels: Vec<&str> = parts.iter().copied().filter(|p| p.len() >= 4 && !GENERIC.contains(p)).collect();
        exact.extend(self.active().filter(|e| {
            e.kind == EntryKind::Login
                && e.domains().iter().any(|d| {
                    if d.starts_with(&package) {
                        return false;
                    }
                    let Some(site) = registrable(d) else { return false };
                    if reversed.as_deref() == Some(site.as_str()) {
                        return true;
                    }
                    let label = site.split('.').next().unwrap_or("").replace('-', "");
                    labels.iter().any(|l| *l == label)
                })
        }));
        exact
    }

    /// Range une nouvelle clé d'accès : sur l'identifiant existant du même compte
    /// pour ce site, sinon dans une nouvelle entrée. Renvoie l'entrée choisie.
    pub fn attach_passkey(&mut self, pk: crate::passkey::Passkey) -> Uuid {
        let user = pk.user_name.clone();
        let target = self
            .for_domain(&pk.rp_id)
            .into_iter()
            .find(|e| e.kind == EntryKind::Login && !user.is_empty() && e.username.eq_ignore_ascii_case(&user))
            .map(|e| e.id);
        let id = match target {
            Some(id) => id,
            None => {
                self.add(EntryInput {
                    title: if pk.rp_name.is_empty() { pk.rp_id.clone() } else { pk.rp_name.clone() },
                    username: user,
                    urls: vec![format!("https://{}", pk.rp_id)],
                    ..Default::default()
                })
                .id
            }
        };
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.passkeys.push(pk);
            e.modified = crate::now_ms();
        }
        id
    }

    pub fn for_domain(&self, host: &str) -> Vec<&Entry> {
        let host = host.trim_start_matches("www.").to_lowercase();
        if host.is_empty() {
            return Vec::new();
        }
        let site = registrable(&host);
        self.fillable()
            .filter(|e| {
                e.domains()
                    .iter()
                    .any(|d| strict_match(&host, d) || (site.is_some() && registrable(d) == site))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(title: &str, pw: &str, url: &str) -> EntryInput {
        EntryInput {
            title: title.into(),
            username: "moi".into(),
            password: pw.into(),
            urls: vec![url.into()],
            tags: vec!["Perso".into(), " perso ".into(), "web".into()],
            ..Default::default()
        }
    }

    #[test]
    fn domain_matching() {
        let mut v = VaultData::default();
        v.add(login("G", "a", "https://accounts.google.com/login"));
        v.add(login("B", "b", "https://www.banque.fr"));
        let t = v.add(login("T", "c", "https://trash.fr")).id;
        v.trash(t).unwrap();
        assert_eq!(v.for_domain_strict("banque.fr").len(), 1);
        assert_eq!(v.for_domain_strict("mail.banque.fr").len(), 1);
        assert_eq!(v.for_domain_strict("banque.fr.evil.com").len(), 0);
        assert_eq!(v.for_domain_strict("evilbanque.fr").len(), 0);
        assert_eq!(v.for_domain_strict("google.com").len(), 0);
        assert_eq!(v.for_domain("google.com").len(), 1);
        assert_eq!(v.for_domain("com").len(), 0);
        assert_eq!(v.for_domain("").len(), 0);
        assert_eq!(v.for_domain("trash.fr").len(), 0);
        v.add(login("P", "d", "https://github.io"));
        v.add(login("U", "e", "https://shop.example.co.uk"));
        assert_eq!(v.for_domain_strict("pirate.github.io").len(), 0);
        assert_eq!(v.for_domain("pirate.github.io").len(), 0);
        assert_eq!(v.for_domain("www.example.co.uk").len(), 1);
        assert_eq!(v.for_domain("other.co.uk").len(), 0);
        assert_eq!(registrable("mail.google.co.uk").as_deref(), Some("google.co.uk"));
    }

    #[test]
    fn android_app_matching() {
        let mut v = VaultData::default();
        v.add(login("Insta", "a", "https://www.instagram.com"));
        v.add(login("FB", "b", "https://m.facebook.com"));
        v.add(login("Banque", "c", "https://credit-agricole.fr"));
        assert_eq!(v.for_android_app("com.instagram.android").len(), 1);
        assert_eq!(v.for_android_app("com.facebook.katana")[0].title, "FB");
        assert_eq!(v.for_android_app("fr.creditagricole.banxs").len(), 1);
        assert_eq!(v.for_android_app("com.android.chrome").len(), 0);
        assert_eq!(v.for_android_app("").len(), 0);
        // Un lien explicite l'emporte sur les ressemblances.
        v.add(login("Insta pro", "d", "androidapp://com.instagram.android"));
        let m = v.for_android_app("com.instagram.android");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].title, "Insta pro");
    }

    #[test]
    fn add_update_history_delete() {
        let mut v = VaultData::default();
        let id = v.add(login("Mail", "a", "https://mail.example.com")).id;
        assert_eq!(v.get(id).unwrap().tags, vec!["Perso", "web"]);
        v.add(EntryInput { title: "x".into(), folder: " Travail / Banque/".into(), ..Default::default() });
        assert_eq!(v.all_folders(), vec!["Travail", "Travail/Banque"]);
        v.update(id, login("Mail", "b", "mail.example.com")).unwrap();
        let e = v.get(id).unwrap();
        assert_eq!(e.history.len(), 1);
        assert_eq!(e.history[0].password, "a");
        assert_eq!(v.for_domain("www.mail.example.com").len(), 1);
        assert_eq!(v.for_domain("example.com").len(), 1);
        assert_eq!(v.for_domain("autre.com").len(), 0);
        assert_eq!(v.for_domain_strict("mail.example.com").len(), 1);
        assert_eq!(v.for_domain_strict("login.mail.example.com").len(), 1);
        assert_eq!(v.for_domain_strict("example.com").len(), 0);
        assert_eq!(v.for_domain_strict("mail.example.com.evil.net").len(), 0);
        assert_eq!(v.get(id).unwrap().versions.len(), 1);
        v.restore_version(id, 0).unwrap();
        assert_eq!(v.get(id).unwrap().password, "a");
        std::thread::sleep(std::time::Duration::from_millis(3));
        let dup = v.add(login("Mail 2", "z", "mail.example.com")).id;
        assert_eq!(v.duplicates().len(), 1);
        let kept = v.merge_duplicates(&[id, dup]).unwrap();
        assert_eq!(kept, dup);
        assert!(v.get(id).unwrap().trashed.is_some());
        v.restore(id).unwrap();
        v.delete(dup).unwrap();
        let aid = v.add_attachment(id, "scan/../x.pdf", "application/pdf", "AAAA".into()).unwrap();
        assert_eq!(v.get(id).unwrap().attachments[0].name, "scan..x.pdf");
        v.remove_attachment(id, aid).unwrap();
        v.trash(id).unwrap();
        assert_eq!(v.for_domain("mail.example.com").len(), 0);
        v.restore(id).unwrap();
        assert_eq!(v.for_domain("mail.example.com").len(), 1);
        v.trash(id).unwrap();
        assert_eq!(v.purge_trash(0), 1);
        assert_eq!(v.entries.len(), 1);
        assert_eq!(v.tombstones.len(), 2);
    }
}

#[cfg(test)]
mod tests_v23 {
    use super::*;

    #[test]
    fn archived_entries_are_not_filled() {
        let mut v = VaultData::default();
        let id = v
            .add(EntryInput { title: "Banque".into(), urls: vec!["https://banque.fr".into()], ..Default::default() })
            .id;
        assert_eq!(v.for_domain("banque.fr").len(), 1);
        v.set_archived(id, true).unwrap();
        assert!(v.for_domain("banque.fr").is_empty());
        assert!(v.for_domain_strict("banque.fr").is_empty());
        assert_eq!(v.active().count(), 1, "toujours dans le coffre");
        v.set_archived(id, false).unwrap();
        assert_eq!(v.for_domain_strict("banque.fr").len(), 1);
    }

    #[test]
    fn generated_history_keeps_30_days() {
        let mut v = VaultData::default();
        v.generated.push(GeneratedPassword { password: "vieux".into(), at: now_ms() - GENERATED_KEEP_MS - 1, site: String::new() });
        v.remember_generated("neuf", "exemple.fr");
        let r = v.recent_generated();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].password, "neuf");
        assert_eq!(r[0].site, "exemple.fr");
    }

    #[test]
    fn new_kinds_roundtrip() {
        for k in ["wifi", "license", "document"] {
            let kind: EntryKind = serde_json::from_str(&format!("\"{k}\"")).unwrap();
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!("\"{k}\""));
        }
    }
}

#[cfg(test)]
mod tests_lookalike {
    use super::*;

    fn vault() -> VaultData {
        let mut v = VaultData::default();
        for u in ["https://www.paypal.com", "https://login.microsoftonline.com", "https://github.com"] {
            v.add(EntryInput { title: u.into(), urls: vec![u.into()], ..Default::default() });
        }
        v
    }

    #[test]
    fn detects_imitations() {
        let v = vault();
        assert_eq!(v.lookalike("paypa1.com").as_deref(), Some("paypal.com"));
        assert_eq!(v.lookalike("www.paypall.com").as_deref(), Some("paypal.com"));
        assert_eq!(v.lookalike("xn--pypal-4ve.com").as_deref(), Some("paypal.com"), "a cyrillique");
        assert_eq!(v.lookalike("githuh.com").as_deref(), Some("github.com"));
    }

    #[test]
    fn ignores_known_and_unrelated() {
        let v = vault();
        assert_eq!(v.lookalike("www.paypal.com"), None);
        assert_eq!(v.lookalike("api.github.com"), None);
        assert_eq!(v.lookalike("leboncoin.fr"), None);
        assert_eq!(v.lookalike("gitlab.com"), None);
        assert_eq!(v.lookalike("paypal.fr"), None, "même nom, autre extension");
    }
}
