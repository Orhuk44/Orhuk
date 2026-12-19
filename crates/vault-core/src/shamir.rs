//! Partage de secret de Shamir (dans GF(256)) pour l'accès d'urgence.
//!
//! Un secret est découpé en `n` parts ; n'importe quelles `k` d'entre elles le
//! reconstituent, et `k - 1` parts ne révèlent rien. Chaque part est un texte
//! `CF-k-x-XXXX-XXXX-…` avec une somme de contrôle pour repérer les fautes de frappe.

use crate::{Error, Result};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

// Tables de GF(256), polynôme x^8 + x^4 + x^3 + x + 1 (0x11b), générateur 3.
struct Tables {
    exp: [u8; 512],
    log: [u8; 256],
}

fn tables() -> &'static Tables {
    static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut exp = [0u8; 512];
        let mut log = [0u8; 256];
        let mut x: u16 = 1;
        for i in 0..255 {
            exp[i] = x as u8;
            log[x as usize] = i as u8;
            // x *= 3
            let mut y = x << 1;
            if y & 0x100 != 0 {
                y ^= 0x11b;
            }
            x = y ^ x;
        }
        for i in 255..512 {
            exp[i] = exp[i - 255];
        }
        Tables { exp, log }
    })
}

fn mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    let t = tables();
    t.exp[t.log[a as usize] as usize + t.log[b as usize] as usize]
}

fn div(a: u8, b: u8) -> u8 {
    assert!(b != 0);
    if a == 0 {
        return 0;
    }
    let t = tables();
    t.exp[t.log[a as usize] as usize + 255 - t.log[b as usize] as usize]
}

/// Découpe `secret` en `n` parts, dont `k` suffisent (2 ≤ k ≤ n ≤ 20).
pub fn split(secret: &[u8], k: u8, n: u8) -> Result<Vec<(u8, Vec<u8>)>> {
    if k < 2 || n < k || n > 20 {
        return Err(Error::Invalid("il faut entre 2 et 20 parts, et au moins 2 pour reconstituer".into()));
    }
    let mut shares: Vec<(u8, Vec<u8>)> = (1..=n).map(|x| (x, Vec::with_capacity(secret.len()))).collect();
    let mut coeffs = vec![0u8; k as usize];
    for &byte in secret {
        coeffs[0] = byte;
        getrandom::getrandom(&mut coeffs[1..]).map_err(|e| Error::Invalid(e.to_string()))?;
        for (x, out) in shares.iter_mut() {
            // Horner : a0 + x(a1 + x(a2 + …))
            let mut y = 0u8;
            for &c in coeffs.iter().rev() {
                y = mul(y, *x) ^ c;
            }
            out.push(y);
        }
    }
    coeffs.zeroize();
    Ok(shares)
}

/// Reconstitue le secret à partir d'au moins `k` parts (interpolation de Lagrange en 0).
pub fn combine(shares: &[(u8, Vec<u8>)]) -> Result<Vec<u8>> {
    if shares.len() < 2 {
        return Err(Error::Invalid("il faut au moins 2 parts".into()));
    }
    let len = shares[0].1.len();
    let mut xs: Vec<u8> = shares.iter().map(|s| s.0).collect();
    xs.sort_unstable();
    xs.dedup();
    if xs.len() != shares.len() || xs.contains(&0) || shares.iter().any(|s| s.1.len() != len) {
        return Err(Error::Invalid("parts incompatibles ou en double".into()));
    }
    let mut out = vec![0u8; len];
    for (i, (xi, yi)) in shares.iter().enumerate() {
        // Coefficient de Lagrange en 0 : prod(xj / (xj - xi)), soustraction = XOR.
        let mut li = 1u8;
        for (j, (xj, _)) in shares.iter().enumerate() {
            if i != j {
                li = mul(li, div(*xj, xj ^ xi));
            }
        }
        for (o, y) in out.iter_mut().zip(yi) {
            *o ^= mul(li, *y);
        }
    }
    Ok(out)
}

fn checksum(k: u8, x: u8, data: &[u8]) -> [u8; 2] {
    let mut h = Sha256::new();
    h.update(b"coffre-fort/part");
    h.update([k, x]);
    h.update(data);
    let d = h.finalize();
    [d[0], d[1]]
}

/// Texte d'une part : `CF-k-x-` puis les données et la somme de contrôle en base32.
pub fn encode_share(k: u8, x: u8, data: &[u8]) -> String {
    let mut raw = data.to_vec();
    raw.extend(checksum(k, x, data));
    let b32 = data_encoding::BASE32_NOPAD.encode(&raw);
    let groups: Vec<&str> = b32.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap()).collect();
    format!("CF-{k}-{x}-{}", groups.join("-"))
}

/// Lit une part ; renvoie (k, x, données).
pub fn decode_share(text: &str) -> Result<(u8, u8, Vec<u8>)> {
    let bad = || Error::Invalid(format!("part illisible : « {} »", text.trim()));
    let t: String = text.trim().to_uppercase().chars().filter(|c| !c.is_whitespace()).collect();
    let mut it = t.splitn(4, '-');
    if it.next() != Some("CF") {
        return Err(bad());
    }
    let k: u8 = it.next().and_then(|v| v.parse().ok()).ok_or_else(bad)?;
    let x: u8 = it.next().and_then(|v| v.parse().ok()).ok_or_else(bad)?;
    let body: String = it.next().ok_or_else(bad)?.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let raw = data_encoding::BASE32_NOPAD.decode(body.as_bytes()).map_err(|_| bad())?;
    if raw.len() < 3 {
        return Err(bad());
    }
    let (data, sum) = raw.split_at(raw.len() - 2);
    if checksum(k, x, data) != sum {
        return Err(Error::Invalid(format!("part n° {x} mal recopiée (vérifie chaque caractère)")));
    }
    Ok((k, x, data.to_vec()))
}

/// Reconstitue un secret à partir de parts sous forme de texte.
pub fn combine_text(texts: &[String]) -> Result<Vec<u8>> {
    let parsed: Vec<(u8, u8, Vec<u8>)> = texts.iter().filter(|t| !t.trim().is_empty()).map(|t| decode_share(t)).collect::<Result<_>>()?;
    let Some(k) = parsed.first().map(|p| p.0) else {
        return Err(Error::Invalid("aucune part saisie".into()));
    };
    if parsed.iter().any(|p| p.0 != k) {
        return Err(Error::Invalid("ces parts ne viennent pas du même partage".into()));
    }
    if parsed.len() < k as usize {
        return Err(Error::Invalid(format!("il faut {k} parts, {} saisie(s)", parsed.len())));
    }
    let shares: Vec<(u8, Vec<u8>)> = parsed.into_iter().map(|p| (p.1, p.2)).collect();
    combine(&shares)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_combine_any_subset() {
        let secret = b"vingt octets secrets".to_vec();
        let shares = split(&secret, 3, 5).unwrap();
        assert_eq!(shares.len(), 5);
        for a in 0..5 {
            for b in a + 1..5 {
                for c in b + 1..5 {
                    let sub = vec![shares[a].clone(), shares[b].clone(), shares[c].clone()];
                    assert_eq!(combine(&sub).unwrap(), secret);
                }
                // Deux parts seulement : résultat faux (sans rien révéler).
                let two = vec![shares[a].clone(), shares[b].clone()];
                assert_ne!(combine(&two).unwrap(), secret);
            }
        }
        assert_eq!(combine(&shares).unwrap(), secret);
        assert!(split(&secret, 1, 3).is_err());
        assert!(split(&secret, 4, 3).is_err());
    }

    #[test]
    fn text_shares() {
        let secret = [7u8; 20];
        let texts: Vec<String> = split(&secret, 2, 3).unwrap().iter().map(|(x, d)| encode_share(2, *x, d)).collect();
        assert!(texts[0].starts_with("CF-2-1-"));
        let picked = vec![texts[2].to_lowercase(), format!("  {}  ", texts[0])];
        assert_eq!(combine_text(&picked).unwrap(), secret);
        assert!(combine_text(&texts[..1]).is_err());
        // Une faute de frappe est détectée.
        let mut typo = texts[1].clone();
        let last = typo.pop().unwrap();
        typo.push(if last == 'A' { 'B' } else { 'A' });
        assert!(combine_text(&[texts[0].clone(), typo]).is_err());
    }
}
