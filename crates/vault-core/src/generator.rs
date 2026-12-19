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
