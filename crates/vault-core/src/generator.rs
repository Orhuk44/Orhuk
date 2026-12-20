//! Générateur de mots de passe et de phrases de passe.

use crate::crypto::random_below;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratorOptions {
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Exclut les caractères ambigus (0 O o 1 l I |).
    pub avoid_ambiguous: bool,
}

impl Default for GeneratorOptions {
    fn default() -> Self {
        GeneratorOptions { length: 20, lowercase: true, uppercase: true, digits: true, symbols: true, avoid_ambiguous: true }
    }
}

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?/~";
const AMBIGUOUS: &str = "0Oo1lI|";

pub fn generate(opts: &GeneratorOptions) -> Result<String> {
    if !(4..=256).contains(&opts.length) {
        return Err(Error::Invalid("longueur entre 4 et 256".into()));
    }
    let filter = |s: &str| -> Vec<char> {
        s.chars().filter(|c| !(opts.avoid_ambiguous && AMBIGUOUS.contains(*c))).collect()
    };
    let mut sets: Vec<Vec<char>> = Vec::new();
    if opts.lowercase { sets.push(filter(LOWER)); }
    if opts.uppercase { sets.push(filter(UPPER)); }
    if opts.digits { sets.push(filter(DIGITS)); }
    if opts.symbols { sets.push(filter(SYMBOLS)); }
    if sets.is_empty() {
        return Err(Error::Invalid("choisis au moins un type de caractères".into()));
    }
    let all: Vec<char> = sets.iter().flatten().copied().collect();
    // Un caractère garanti de chaque famille, le reste au hasard, puis mélange.
    let mut out: Vec<char> = sets.iter().map(|s| s[random_below(s.len() as u32) as usize]).collect();
    while out.len() < opts.length {
        out.push(all[random_below(all.len() as u32) as usize]);
    }
    for i in (1..out.len()).rev() {
        let j = random_below((i + 1) as u32) as usize;
        out.swap(i, j);
    }
    Ok(out.into_iter().collect())
}

const WORDS: &str = include_str!("wordlist_fr.txt");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassphraseOptions {
    pub words: usize,
    pub separator: String,
    pub capitalize: bool,
    pub add_number: bool,
}

impl Default for PassphraseOptions {
    fn default() -> Self {
        PassphraseOptions { words: 5, separator: "-".into(), capitalize: true, add_number: true }
    }
}

pub fn passphrase(opts: &PassphraseOptions) -> Result<String> {
    if !(3..=20).contains(&opts.words) {
        return Err(Error::Invalid("entre 3 et 20 mots".into()));
    }
    let list: Vec<&str> = WORDS.lines().map(str::trim).filter(|w| !w.is_empty()).collect();
    let mut words: Vec<String> = (0..opts.words)
        .map(|_| {
            let w = list[random_below(list.len() as u32) as usize];
            if opts.capitalize {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            } else {
                w.to_string()
            }
        })
        .collect();
    if opts.add_number {
        let i = random_below(words.len() as u32) as usize;
        words[i].push_str(&random_below(100).to_string());
    }
    Ok(words.join(&opts.separator))
}

pub fn wordlist_len() -> usize {
    WORDS.lines().filter(|w| !w.trim().is_empty()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_each_family() {
        for _ in 0..50 {
            let p = generate(&GeneratorOptions::default()).unwrap();
            assert_eq!(p.chars().count(), 20);
            assert!(p.chars().any(|c| c.is_ascii_lowercase()));
            assert!(p.chars().any(|c| c.is_ascii_uppercase()));
            assert!(p.chars().any(|c| c.is_ascii_digit()));
            assert!(p.chars().any(|c| SYMBOLS.contains(c)));
            assert!(!p.chars().any(|c| AMBIGUOUS.contains(c)));
        }
    }

    #[test]
    fn digits_only() {
        let o = GeneratorOptions { length: 6, lowercase: false, uppercase: false, symbols: false, ..Default::default() };
        assert!(generate(&o).unwrap().chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn phrase() {
        let p = passphrase(&PassphraseOptions::default()).unwrap();
        assert_eq!(p.split('-').count(), 5);
        assert!(wordlist_len() >= 1000, "liste de mots trop courte: {}", wordlist_len());
    }
}

/// Règles de mot de passe d'un site, au format `passwordrules` d'Apple
/// (attribut HTML ou liste publique « password-manager-resources ») :
/// `minlength: 8; maxlength: 16; required: lower; required: upper, digit; allowed: [-_]; max-consecutive: 2`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteRules {
    pub min: Option<usize>,
    pub max: Option<usize>,
    /// Chaque groupe doit apparaître au moins une fois.
    pub required: Vec<Vec<char>>,
    /// Caractères autorisés en plus des requis.
    pub allowed: Vec<char>,
    pub max_consecutive: Option<usize>,
}

fn class_chars(token: &str) -> Vec<char> {
    let t = token.trim();
    if let Some(inner) = t.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        return inner.chars().filter(|c| c.is_ascii_graphic()).collect();
    }
    match t.to_ascii_lowercase().as_str() {
        "lower" => LOWER.chars().collect(),
        "upper" => UPPER.chars().collect(),
        "digit" => DIGITS.chars().collect(),
        "special" => "-~!@#$%^&*_+=`|(){}[:;\"'<>,.?] ".chars().filter(|c| *c != ' ').collect(),
        "ascii-printable" | "unicode" => (33u8..127).map(char::from).collect(),
        _ => Vec::new(),
    }
}

/// Découpe les classes d'une ligne en gardant ensemble les `[...]` (qui peuvent contenir des virgules).
fn split_classes(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_br = false;
    for c in v.chars() {
        match c {
            '[' if !in_br => { in_br = true; cur.push(c); }
            ']' if in_br => { in_br = false; cur.push(c); }
            ',' if !in_br => { out.push(std::mem::take(&mut cur)); }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

impl SiteRules {
    pub fn parse(text: &str) -> SiteRules {
        let mut r = SiteRules::default();
        // Les `;` dans un `[...]` ne séparent pas les propriétés.
        let mut props = Vec::new();
        let mut cur = String::new();
        let mut in_br = false;
        for c in text.chars() {
            match c {
                '[' => { in_br = true; cur.push(c); }
                ']' => { in_br = false; cur.push(c); }
                ';' if !in_br => props.push(std::mem::take(&mut cur)),
                _ => cur.push(c),
            }
        }
        props.push(cur);
        for p in props {
            let Some((k, v)) = p.split_once(':') else { continue };
            let k = k.trim().to_ascii_lowercase();
            let num = v.trim().parse::<usize>().ok();
            match k.as_str() {
                "minlength" => r.min = num.map(|n| n.max(r.min.unwrap_or(0))),
                "maxlength" => r.max = num.map(|n| n.min(r.max.unwrap_or(usize::MAX))),
                "max-consecutive" => r.max_consecutive = num,
                "required" => {
                    let set: Vec<char> = split_classes(v).iter().flat_map(|t| class_chars(t)).collect();
                    if !set.is_empty() {
                        r.required.push(set);
                    }
                }
                "allowed" => r.allowed.extend(split_classes(v).iter().flat_map(|t| class_chars(t))),
                _ => {}
            }
        }
        r
    }

    /// Ajoute les contraintes `minlength` / `maxlength` du champ HTML.
    pub fn with_field_limits(mut self, minlength: Option<usize>, maxlength: Option<usize>) -> Self {
        if let Some(m) = minlength.filter(|m| *m > 0) {
            self.min = Some(self.min.unwrap_or(0).max(m));
        }
        if let Some(m) = maxlength.filter(|m| *m > 0) {
            self.max = Some(self.max.unwrap_or(usize::MAX).min(m));
        }
        self
    }

    /// Génère un mot de passe qui respecte les règles (20 caractères si possible).
    pub fn generate(&self, preferred: usize) -> Result<String> {
        let (required, mut pool): (Vec<Vec<char>>, Vec<char>) = if self.required.is_empty() && self.allowed.is_empty() {
            let d = GeneratorOptions::default();
            let f = |s: &str| s.chars().filter(|c| !(d.avoid_ambiguous && AMBIGUOUS.contains(*c))).collect::<Vec<_>>();
            (vec![f(LOWER), f(UPPER), f(DIGITS), f(SYMBOLS)], Vec::new())
        } else {
            (self.required.clone(), self.allowed.clone())
        };
        for set in &required {
            pool.extend(set);
        }
        pool.sort_unstable();
        pool.dedup();
        if pool.is_empty() {
            return Err(Error::Invalid("règles du site sans caractère autorisé".into()));
        }
        let min = self.min.unwrap_or(4).max(required.len()).max(4);
        let max = self.max.unwrap_or(256).min(256);
        if min > max {
            return Err(Error::Invalid("règles du site contradictoires".into()));
        }
        let len = preferred.clamp(min, max);
        for _ in 0..100 {
            let mut out: Vec<char> = required.iter().map(|s| s[random_below(s.len() as u32) as usize]).collect();
            while out.len() < len {
                out.push(pool[random_below(pool.len() as u32) as usize]);
            }
            for i in (1..out.len()).rev() {
                let j = random_below((i + 1) as u32) as usize;
                out.swap(i, j);
            }
            if let Some(mc) = self.max_consecutive.filter(|m| *m > 0) {
                let mut run = 1;
                let bad = out.windows(2).any(|w| {
                    run = if w[0] == w[1] { run + 1 } else { 1 };
                    run > mc
                });
                if bad {
                    continue;
                }
            }
            return Ok(out.into_iter().collect());
        }
        Err(Error::Invalid("impossible de respecter les règles du site".into()))
    }
}

#[cfg(test)]
mod rules_tests {
    use super::*;

    #[test]
    fn parses_apple_format() {
        let r = SiteRules::parse("minlength: 8; maxlength: 12; required: lower; required: upper; required: digit; allowed: [-_.]; max-consecutive: 2");
        assert_eq!((r.min, r.max, r.max_consecutive), (Some(8), Some(12), Some(2)));
        assert_eq!(r.required.len(), 3);
        assert_eq!(r.allowed, vec!['-', '_', '.']);
        for _ in 0..50 {
            let p = r.generate(20).unwrap();
            assert_eq!(p.chars().count(), 12);
            assert!(p.chars().any(|c| c.is_ascii_lowercase()));
            assert!(p.chars().any(|c| c.is_ascii_uppercase()));
            assert!(p.chars().any(|c| c.is_ascii_digit()));
            assert!(p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)), "{p}");
        }
    }

    #[test]
    fn digits_only_and_field_limits() {
        let r = SiteRules::parse("required: digit;").with_field_limits(None, Some(6));
        let p = r.generate(20).unwrap();
        assert_eq!(p.len(), 6);
        assert!(p.chars().all(|c| c.is_ascii_digit()));
        // Sans règle : mot de passe par défaut, borné par le champ.
        let p = SiteRules::default().with_field_limits(Some(10), Some(16)).generate(20).unwrap();
        assert_eq!(p.chars().count(), 16);
        assert!(SiteRules::parse("minlength: 30; maxlength: 10").generate(20).is_err());
    }

    #[test]
    fn brackets_with_separators() {
        let r = SiteRules::parse("required: [;,]; allowed: lower");
        assert_eq!(r.required[0], vec![';', ',']);
    }
}
