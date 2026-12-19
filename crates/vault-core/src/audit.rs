//! Audit de sécurité : mots de passe faibles, réutilisés, anciens, 2FA absente.

use crate::model::{EntryKind, VaultData};
use serde::Serialize;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Strength {
    VeryWeak,
    Weak,
    Fair,
    Strong,
    VeryStrong,
}

#[derive(Debug, Clone, Serialize)]
pub struct StrengthReport {
    pub strength: Strength,
    pub bits: f64,
    pub score: u8,
}

const COMMON: &[&str] = &[
    "password", "motdepasse", "azerty", "qwerty", "123456", "1234567", "12345678", "123456789", "soleil",
    "bonjour", "doudou", "loulou", "chouchou", "marseille", "football", "iloveyou", "admin", "welcome",
    "dragon", "monkey", "princesse", "jetaime", "nicolas", "julien", "camille", "000000", "111111", "abc123",
];

/// Estimation d'entropie avec pénalités pour motifs courants.
pub fn strength(pw: &str) -> StrengthReport {
    let len = pw.chars().count();
    if len == 0 {
        return StrengthReport { strength: Strength::VeryWeak, bits: 0.0, score: 0 };
    }
    let mut pool = 0u32;
    if pw.chars().any(|c| c.is_ascii_lowercase()) { pool += 26; }
    if pw.chars().any(|c| c.is_ascii_uppercase()) { pool += 26; }
    if pw.chars().any(|c| c.is_ascii_digit()) { pool += 10; }
    if pw.chars().any(|c| c.is_ascii_punctuation() || c == ' ') { pool += 33; }
    if pw.chars().any(|c| !c.is_ascii()) { pool += 60; }
    let unique = pw.chars().collect::<std::collections::HashSet<_>>().len();
    // Les répétitions réduisent la longueur effective.
    let eff_len = (len as f64).min(unique as f64 * 2.0);
    let mut bits = eff_len * (pool.max(1) as f64).log2();
    let lower = pw.to_lowercase();
    if COMMON.iter().any(|c| lower.contains(c)) {
        bits *= 0.4;
    }
    if is_sequence(&lower) {
        bits *= 0.5;
    }
    let strength = match bits as u32 {
        0..=27 => Strength::VeryWeak,
        28..=44 => Strength::Weak,
        45..=59 => Strength::Fair,
        60..=89 => Strength::Strong,
        _ => Strength::VeryStrong,
    };
    StrengthReport { strength, bits: (bits * 10.0).round() / 10.0, score: strength as u8 }
}

fn is_sequence(s: &str) -> bool {
    let b: Vec<u8> = s.bytes().collect();
    if b.len() < 4 {
        return false;
    }
    let asc = b.windows(2).filter(|w| w[1] as i16 - w[0] as i16 == 1).count();
    let same = b.windows(2).filter(|w| w[0] == w[1]).count();
    (asc + same) * 10 >= (b.len() - 1) * 7
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditIssue {
    pub id: Uuid,
    pub title: String,
    pub kinds: Vec<String>,
    pub strength: Strength,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditReport {
    pub total: usize,
    pub weak: usize,
    pub reused: usize,
    pub old: usize,
    pub no_2fa: usize,
    pub score: u8,
    pub issues: Vec<AuditIssue>,
    pub duplicates: Vec<Vec<DuplicateItem>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateItem {
    pub id: Uuid,
    pub title: String,
    pub username: String,
    pub modified: i64,
}

const YEAR_MS: i64 = 365 * 24 * 3600 * 1000;

pub fn audit(v: &VaultData, now_ms: i64) -> AuditReport {
    let logins: Vec<_> = v.active().filter(|e| e.kind == EntryKind::Login && !e.password.is_empty()).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for e in &logins {
        *counts.entry(e.password.as_str()).or_default() += 1;
    }
    let (mut weak, mut reused, mut old, mut no_2fa) = (0, 0, 0, 0);
    let mut issues = Vec::new();
    for e in &logins {
        let s = strength(&e.password);
        let mut kinds = Vec::new();
        if s.strength <= Strength::Weak {
            weak += 1;
            kinds.push("faible".to_string());
        }
        if counts[e.password.as_str()] > 1 {
            reused += 1;
            kinds.push("réutilisé".to_string());
        }
        let changed = if e.password_changed > 0 { e.password_changed } else { e.modified };
        let limit = if e.expires_days > 0 { e.expires_days as i64 * 24 * 3600 * 1000 } else { YEAR_MS };
        if now_ms - changed > limit {
            old += 1;
            kinds.push(if e.expires_days > 0 { "expiré".to_string() } else { "ancien".to_string() });
        }
        if e.totp.is_none() {
            no_2fa += 1;
        }
        if !kinds.is_empty() {
            issues.push(AuditIssue { id: e.id, title: e.title.clone(), kinds, strength: s.strength });
        }
    }
    issues.sort_by_key(|i| (std::cmp::Reverse(i.kinds.len()), i.strength));
    let total = logins.len();
    let score = if total == 0 {
        100
    } else {
        let bad = (weak * 2 + reused * 2 + old) as f64 / (total as f64 * 5.0);
        (100.0 * (1.0 - bad.min(1.0))).round() as u8
    };
    let duplicates = v
        .duplicates()
        .into_iter()
        .map(|g| {
            g.into_iter()
                .filter_map(|id| v.get(id))
                .map(|e| DuplicateItem { id: e.id, title: e.title.clone(), username: e.username.clone(), modified: e.modified })
                .collect()
        })
        .collect();
    AuditReport { total, weak, reused, old, no_2fa, score, issues, duplicates }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EntryInput;

    #[test]
    fn strengths() {
        assert_eq!(strength("azerty").strength, Strength::VeryWeak);
        assert_eq!(strength("aaaaaaaaaaaa").strength, Strength::VeryWeak);
        assert!(strength("Xk9#mP2$vL7!qR4&").strength >= Strength::Strong);
    }

    #[test]
    fn audit_finds_reuse() {
        let mut v = VaultData::default();
        for t in ["a", "b"] {
            v.add(EntryInput { title: t.into(), password: "azerty123".into(), ..Default::default() });
        }
        v.add(EntryInput { title: "c".into(), password: "Xk9#mP2$vL7!qR4&zz".into(), ..Default::default() });
        let r = audit(&v, crate::now_ms());
        assert_eq!(r.total, 3);
        assert_eq!(r.reused, 2);
        assert_eq!(r.weak, 2);
        assert_eq!(r.issues.len(), 2);
    }
}
