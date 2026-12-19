//! TOTP (RFC 6238) : codes 2FA des comptes et 2FA de déverrouillage.

use crate::error::{Error, Result};
use hmac::{Hmac, Mac};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotpConfig {
    pub secret: Vec<u8>,
    pub digits: u32,
    pub period: u64,
    pub algorithm: Algo,
    /// Codes Steam Guard (5 caractères alphanumériques).
    pub steam: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo {
    Sha1,
    Sha256,
    Sha512,
}

#[derive(Debug, Clone, Serialize)]
pub struct TotpCode {
    pub code: String,
    /// Secondes restantes avant le prochain code.
    pub remaining: u64,
    pub period: u64,
}

fn decode_b32(s: &str) -> Result<Vec<u8>> {
    let cleaned: String = s.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase();
    let cleaned = cleaned.trim_end_matches('=');
    data_encoding::BASE32_NOPAD
        .decode(cleaned.as_bytes())
        .map_err(|_| Error::Invalid("secret TOTP invalide (base32 attendu)".into()))
}

/// Accepte un secret base32 brut ou une URI otpauth://totp/...
pub fn parse(input: &str) -> Result<TotpConfig> {
    let input = input.trim();
    if let Some(rest) = input.strip_prefix("steam://") {
        return Ok(TotpConfig { secret: decode_b32(rest)?, digits: 5, period: 30, algorithm: Algo::Sha1, steam: true });
    }
    if input.starts_with("otpauth://") {
        let u = url::Url::parse(input).map_err(|_| Error::Invalid("URI otpauth invalide".into()))?;
        let mut cfg = TotpConfig { secret: vec![], digits: 6, period: 30, algorithm: Algo::Sha1, steam: false };
        for (k, v) in u.query_pairs() {
            match k.to_lowercase().as_str() {
                "secret" => cfg.secret = decode_b32(&v)?,
                "digits" => cfg.digits = v.parse().unwrap_or(6),
                "encoder" if v.eq_ignore_ascii_case("steam") => cfg.steam = true,
                "issuer" if v.eq_ignore_ascii_case("steam") => cfg.steam = true,
                "period" => cfg.period = v.parse().unwrap_or(30),
                "algorithm" => {
                    cfg.algorithm = match v.to_uppercase().as_str() {
                        "SHA256" => Algo::Sha256,
                        "SHA512" => Algo::Sha512,
                        _ => Algo::Sha1,
                    }
                }
                _ => {}
            }
        }
        if cfg.secret.is_empty() {
            return Err(Error::Invalid("URI otpauth sans secret".into()));
        }
        if cfg.steam {
            cfg.digits = 5;
        }
        if cfg.period == 0 || (!cfg.steam && !(6..=8).contains(&cfg.digits)) {
            return Err(Error::Invalid("paramètres TOTP invalides".into()));
        }
        Ok(cfg)
    } else {
        Ok(TotpConfig { secret: decode_b32(input)?, digits: 6, period: 30, algorithm: Algo::Sha1, steam: false })
    }
}

fn hotp(cfg: &TotpConfig, counter: u64) -> String {
    let msg = counter.to_be_bytes();
    let digest: Vec<u8> = match cfg.algorithm {
        Algo::Sha1 => {
            let mut m = Hmac::<sha1::Sha1>::new_from_slice(&cfg.secret).unwrap();
            m.update(&msg);
            m.finalize().into_bytes().to_vec()
        }
        Algo::Sha256 => {
            let mut m = Hmac::<sha2::Sha256>::new_from_slice(&cfg.secret).unwrap();
            m.update(&msg);
            m.finalize().into_bytes().to_vec()
        }
        Algo::Sha512 => {
            let mut m = Hmac::<sha2::Sha512>::new_from_slice(&cfg.secret).unwrap();
            m.update(&msg);
            m.finalize().into_bytes().to_vec()
        }
    };
    let off = (digest[digest.len() - 1] & 0x0f) as usize;
    let bin = ((digest[off] as u32 & 0x7f) << 24)
        | ((digest[off + 1] as u32) << 16)
        | ((digest[off + 2] as u32) << 8)
        | digest[off + 3] as u32;
    if cfg.steam {
        const ALPHABET: &[u8] = b"23456789BCDFGHJKMNPQRTVWXY";
        let mut b = bin;
        return (0..5)
            .map(|_| {
                let c = ALPHABET[(b % 26) as usize] as char;
                b /= 26;
                c
            })
            .collect();
    }
    let code = bin % 10u32.pow(cfg.digits);
    format!("{:0width$}", code, width = cfg.digits as usize)
}

pub fn code_at(input: &str, unix_secs: i64) -> Result<TotpCode> {
    let cfg = parse(input)?;
    let t = unix_secs.max(0) as u64;
    Ok(TotpCode { code: hotp(&cfg, t / cfg.period), remaining: cfg.period - (t % cfg.period), period: cfg.period })
}

/// Vérifie un code en tolérant une période de décalage d'horloge.
pub fn verify(input: &str, code: &str, unix_secs: i64) -> Result<bool> {
    let cfg = parse(input)?;
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
    let step = (unix_secs.max(0) as u64) / cfg.period;
    let mut ok = false;
    for s in [step.saturating_sub(1), step, step + 1] {
        // comparaison sans court-circuit
        ok |= constant_eq(hotp(&cfg, s).as_bytes(), code.as_bytes());
    }
    Ok(ok)
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Nouveau secret base32 aléatoire (160 bits) pour activer la 2FA.
pub fn new_secret() -> String {
    data_encoding::BASE32_NOPAD.encode(&crate::crypto::random_bytes::<20>())
}

pub fn provisioning_uri(secret: &str, account: &str) -> String {
    let label = url::form_urlencoded::byte_serialize(format!("Coffre-fort:{account}").as_bytes()).collect::<String>();
    format!("otpauth://totp/{label}?secret={secret}&issuer=Coffre-fort&algorithm=SHA1&digits=6&period=30")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vecteurs de la RFC 6238 (secret ASCII "12345678901234567890", 8 chiffres).
    #[test]
    fn rfc6238_sha1() {
        let secret = data_encoding::BASE32_NOPAD.encode(b"12345678901234567890");
        let uri = format!("otpauth://totp/x?secret={secret}&digits=8");
        assert_eq!(code_at(&uri, 59).unwrap().code, "94287082");
        assert_eq!(code_at(&uri, 1111111109).unwrap().code, "07081804");
        assert_eq!(code_at(&uri, 20000000000).unwrap().code, "65353130");
    }

    #[test]
    fn steam() {
        let s = format!("steam://{}", new_secret());
        let c = code_at(&s, 1_000_000).unwrap().code;
        assert_eq!(c.len(), 5);
        assert!(c.chars().all(|x| "23456789BCDFGHJKMNPQRTVWXY".contains(x)));
        assert!(verify(&s, &c.to_lowercase(), 1_000_000).unwrap());
        let uri = format!("otpauth://totp/Steam:moi?secret={}&issuer=Steam", &s[8..]);
        assert_eq!(code_at(&uri, 1_000_000).unwrap().code, c);
    }

    #[test]
    fn verify_window() {
        let s = new_secret();
        let c = code_at(&s, 1_000_000).unwrap().code;
        assert!(verify(&s, &c, 1_000_000 + 30).unwrap());
        assert!(!verify(&s, &c, 1_000_000 + 120).unwrap());
        assert!(provisioning_uri(&s, "moi").starts_with("otpauth://totp/Coffre-fort%3Amoi?"));
    }
}
