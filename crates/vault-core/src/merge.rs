//! Fusion de deux copies du coffre (synchronisation sans conflit bloquant).
//!
//! Règle : pour chaque entrée, la version la plus récemment modifiée gagne ;
//! une suppression gagne si elle est postérieure à la dernière modification.

use crate::model::{Entry, Tombstone, VaultData};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct MergeStats {
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
}

pub fn merge(local: &mut VaultData, remote: &VaultData) -> MergeStats {
    let mut stats = MergeStats::default();

    let mut tombs: HashMap<Uuid, i64> = HashMap::new();
    for t in local.tombstones.iter().chain(remote.tombstones.iter()) {
        let d = tombs.entry(t.id).or_insert(t.deleted);
        *d = (*d).max(t.deleted);
    }

    let mut by_id: HashMap<Uuid, Entry> = local.entries.drain(..).map(|e| (e.id, e)).collect();
    for r in &remote.entries {
        match by_id.get_mut(&r.id) {
            Some(l) if r.modified > l.modified => {
                *l = r.clone();
                stats.updated += 1;
            }
            Some(_) => {}
            None if tombs.get(&r.id).is_some_and(|&d| d >= r.modified) => {}
            None => {
                by_id.insert(r.id, r.clone());
                stats.added += 1;
            }
        }
    }
    by_id.retain(|id, e| match tombs.get(id) {
        Some(&d) if d >= e.modified => {
            stats.deleted += 1;
            false
        }
        _ => true,
    });

    let mut entries: Vec<Entry> = by_id.into_values().collect();
    entries.sort_by_key(|e| e.created);
    local.entries = entries;
    let mut tombstones: Vec<Tombstone> = tombs.into_iter().map(|(id, deleted)| Tombstone { id, deleted }).collect();
    tombstones.sort_by_key(|t| t.deleted);
    local.tombstones = tombstones;

    // Mots de passe générés : union des deux appareils, sans doublon.
    for g in &remote.generated {
        if !local.generated.iter().any(|l| l.at == g.at && l.password == g.password) {
            local.generated.push(g.clone());
        }
    }
    local.generated.sort_by(|a, b| b.at.cmp(&a.at));
    let now = crate::now_ms();
    local.generated.retain(|g| now - g.at < crate::model::GENERATED_KEEP_MS);

    if remote.settings_modified > local.settings_modified {
        // La configuration de synchro reste celle de l'appareil local.
        let sync = local.settings.sync.take();
        local.settings = remote.settings.clone();
        local.settings.sync = sync;
        local.settings_modified = remote.settings_modified;
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EntryInput;

    fn input(t: &str) -> EntryInput {
        EntryInput { title: t.into(), ..Default::default() }
    }

    #[test]
    fn merge_rules() {
        let mut a = VaultData::default();
        let id1 = a.add(input("un")).id;
        let id2 = a.add(input("deux")).id;
        let mut b = a.clone();

        // b modifie "un" plus tard, a supprime "deux", b ajoute "trois".
        std::thread::sleep(std::time::Duration::from_millis(3));
        b.update(id1, input("un modifié")).unwrap();
        a.delete(id2).unwrap();
        b.add(input("trois"));

        let s = merge(&mut a, &b);
        assert_eq!(a.get(id1).unwrap().title, "un modifié");
        assert!(a.get(id2).is_none());
        assert_eq!(a.entries.len(), 2);
        assert_eq!((s.added, s.updated), (1, 1));

        // Fusion idempotente et symétrique.
        merge(&mut b, &a);
        let mut ta: Vec<_> = a.entries.iter().map(|e| e.title.clone()).collect();
        let mut tb: Vec<_> = b.entries.iter().map(|e| e.title.clone()).collect();
        ta.sort();
        tb.sort();
        assert_eq!(ta, tb);
    }
}
