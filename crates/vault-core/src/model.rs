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
    #[serde(default)]
    pub history: Vec<PasswordHistoryItem>,
    pub created: i64,
    pub modified: i64,
    /// Date du dernier changement de mot de passe (pour l'audit).
    #[serde(default)]
    pub password_changed: i64,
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
    }
}

/// Données saisies dans l'interface pour créer/modifier une entrée.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
            trashed: None,
            history: Vec::new(),
            created: now,
            modified: now,
            password_changed: now,
        }
    }

    pub fn apply(&mut self, input: EntryInput) {
        let now = now_ms();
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
}

impl Default for Settings {
    fn default() -> Self {
        Settings { auto_lock_secs: 300, clipboard_clear_secs: 20, unlock_totp_secret: None, sync: None }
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
}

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
        self.active()
            .filter(|e| e.domains().iter().any(|d| host == *d || host.ends_with(&format!(".{d}"))))
            .collect()
    }

    pub fn all_tags(&self) -> Vec<String> {
        clean_tags(self.active().flat_map(|e| e.tags.clone()).collect())
    }

    /// Entrées dont une URL correspond au domaine donné (ou à un parent).
    pub fn for_domain(&self, host: &str) -> Vec<&Entry> {
        let host = host.trim_start_matches("www.").to_lowercase();
        self.active()
            .filter(|e| {
                e.domains()
                    .iter()
                    .any(|d| host == *d || host.ends_with(&format!(".{d}")) || d.ends_with(&format!(".{host}")))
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
        v.trash(id).unwrap();
        assert_eq!(v.for_domain("mail.example.com").len(), 0);
        v.restore(id).unwrap();
        assert_eq!(v.for_domain("mail.example.com").len(), 1);
        v.trash(id).unwrap();
        assert_eq!(v.purge_trash(0), 1);
        assert_eq!(v.entries.len(), 1);
        assert_eq!(v.tombstones.len(), 1);
    }
}
