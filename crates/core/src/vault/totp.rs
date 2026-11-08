//! Códigos 2FA baseados em tempo (TOTP, RFC 6238).
//!
//! Aceita uma URI `otpauth://totp/Emissor:conta?secret=…&issuer=…&algorithm=…&digits=…&period=…`
//! ou só o segredo em Base32 (com os padrões SHA-1, 6 dígitos, 30 s).

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Sha256, Sha512};
use zeroize::Zeroizing;

/// Algoritmo do HMAC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

/// Parâmetros de um TOTP.
#[derive(Clone, PartialEq, Eq)]
pub struct Totp {
    pub secret: Zeroizing<Vec<u8>>,
    pub algorithm: Algorithm,
    pub digits: u32,
    pub period: u64,
    pub issuer: Option<String>,
    pub account: Option<String>,
}

impl std::fmt::Debug for Totp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Totp")
            .field("algorithm", &self.algorithm)
            .field("digits", &self.digits)
            .field("issuer", &self.issuer)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TotpError {
    #[error("segredo 2FA inválido (Base32)")]
    Secret,
    #[error("URI otpauth inválida: {0}")]
    Uri(&'static str),
}

/// Decodifica Base32 (RFC 4648), ignorando espaços, hífens, caixa e `=`.
pub fn base32_decode(text: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = Vec::new();
    let mut acc: u64 = 0;
    let mut bits = 0;
    for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '=') {
        let v = ALPHABET.iter().position(|&a| a == c.to_ascii_uppercase() as u8)? as u64;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Totp {
    /// Lê uma URI `otpauth://totp/…` ou um segredo Base32.
    pub fn parse(text: &str) -> Result<Self, TotpError> {
        let text = text.trim();
        let Some(rest) = text.strip_prefix("otpauth://") else {
            let secret = base32_decode(text).ok_or(TotpError::Secret)?;
            return Ok(Self {
                secret: Zeroizing::new(secret),
                algorithm: Algorithm::Sha1,
                digits: 6,
                period: 30,
                issuer: None,
                account: None,
            });
        };
        let rest = rest.strip_prefix("totp/").ok_or(TotpError::Uri("só TOTP é suportado"))?;
        let (label, query) = rest.split_once('?').ok_or(TotpError::Uri("sem parâmetros"))?;
        let label = percent_decode(label);
        let (mut issuer, account) = match label.split_once(':') {
            Some((i, a)) => (Some(i.trim().to_owned()), Some(a.trim().to_owned())),
            None => (None, (!label.is_empty()).then(|| label.clone())),
        };
        let mut secret = None;
        let mut algorithm = Algorithm::Sha1;
        let mut digits = 6;
        let mut period = 30;
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = percent_decode(v);
            match k.to_ascii_lowercase().as_str() {
                "secret" => secret = Some(base32_decode(&v).ok_or(TotpError::Secret)?),
                "issuer" => issuer = Some(v),
                "algorithm" => {
                    algorithm = match v.to_ascii_uppercase().as_str() {
                        "SHA1" => Algorithm::Sha1,
                        "SHA256" => Algorithm::Sha256,
                        "SHA512" => Algorithm::Sha512,
                        _ => return Err(TotpError::Uri("algoritmo desconhecido")),
                    }
                }
                "digits" => digits = v.parse().map_err(|_| TotpError::Uri("dígitos"))?,
                "period" => period = v.parse().map_err(|_| TotpError::Uri("período"))?,
                _ => {}
            }
        }
        if !(6..=8).contains(&digits) || period == 0 {
            return Err(TotpError::Uri("dígitos devem ficar entre 6 e 8 e o período ser positivo"));
        }
        Ok(Self {
            secret: Zeroizing::new(secret.ok_or(TotpError::Uri("sem segredo"))?),
            algorithm,
            digits,
            period,
            issuer,
            account,
        })
    }

    /// Código para o instante `unix_secs`.
    pub fn code_at(&self, unix_secs: u64) -> String {
        let counter = (unix_secs / self.period).to_be_bytes();
        let digest: Vec<u8> = match self.algorithm {
            Algorithm::Sha1 => hmac_sha1(&self.secret, &counter),
            Algorithm::Sha256 => hmac_sha256(&self.secret, &counter),
            Algorithm::Sha512 => hmac_sha512(&self.secret, &counter),
        };
        let offset = (digest[digest.len() - 1] & 0x0f) as usize;
        let bin =
            u32::from_be_bytes([digest[offset] & 0x7f, digest[offset + 1], digest[offset + 2], digest[offset + 3]]);
        let code = bin % 10u32.pow(self.digits);
        format!("{code:0width$}", width = self.digits as usize)
    }

    /// Segundos até o código atual expirar.
    pub fn remaining(&self, unix_secs: u64) -> u64 {
        self.period - unix_secs % self.period
    }
}

/// Desvio a partir do qual os códigos 2FA podem ser recusados pelos sites.
pub const MAX_CLOCK_SKEW_SECS: i64 = 30;

/// Desvio do relógio local em relação ao cabeçalho `Date` de uma resposta do
/// servidor, em segundos: positivo quando o relógio local está adiantado.
/// O `Date` tem resolução de um segundo, o que basta para o limite de 30 s.
pub fn clock_skew(server_date: &str, local_now_ms: i64) -> Option<i64> {
    let server = httpdate::parse_http_date(server_date.trim()).ok()?;
    let server = server.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(local_now_ms.div_euclid(1000) - server)
}

/// O desvio passa do limite e merece aviso.
pub fn skew_matters(skew_secs: i64) -> bool {
    skew_secs.abs() > MAX_CLOCK_SKEW_SECS
}

macro_rules! hmac_with {
    ($name:ident, $digest:ty) => {
        fn $name(key: &[u8], msg: &[u8]) -> Vec<u8> {
            let mut mac = <Hmac<$digest> as KeyInit>::new_from_slice(key).expect("HMAC aceita qualquer chave");
            mac.update(msg);
            mac.finalize().into_bytes().to_vec()
        }
    };
}

hmac_with!(hmac_sha1, sha1::Sha1);
hmac_with!(hmac_sha256, Sha256);
hmac_with!(hmac_sha512, Sha512);

#[cfg(test)]
mod tests {
    use super::*;

    /// Vetores do apêndice B da RFC 6238 (8 dígitos).
    #[test]
    fn rfc_6238_test_vectors() {
        let sha1 = Totp {
            secret: Zeroizing::new(b"12345678901234567890".to_vec()),
            algorithm: Algorithm::Sha1,
            digits: 8,
            period: 30,
            issuer: None,
            account: None,
        };
        let sha256 = Totp {
            secret: Zeroizing::new(b"12345678901234567890123456789012".to_vec()),
            algorithm: Algorithm::Sha256,
            ..sha1.clone()
        };
        let sha512 = Totp {
            secret: Zeroizing::new(b"1234567890123456789012345678901234567890123456789012345678901234".to_vec()),
            algorithm: Algorithm::Sha512,
            ..sha1.clone()
        };
        let cases: [(u64, &str, &str, &str); 6] = [
            (59, "94287082", "46119246", "90693936"),
            (1111111109, "07081804", "68084774", "25091201"),
            (1111111111, "14050471", "67062674", "99943326"),
            (1234567890, "89005924", "91819424", "93441116"),
            (2000000000, "69279037", "90698825", "38618901"),
            (20000000000, "65353130", "77737706", "47863826"),
        ];
        for (t, a, b, c) in cases {
            assert_eq!(sha1.code_at(t), a, "SHA-1 t={t}");
            assert_eq!(sha256.code_at(t), b, "SHA-256 t={t}");
            assert_eq!(sha512.code_at(t), c, "SHA-512 t={t}");
        }
    }

    #[test]
    fn parses_otpauth_uris_and_bare_secrets() {
        let t = Totp::parse("otpauth://totp/GitHub:eu%40exemplo.com?secret=JBSWY3DPEHPK3PXP&issuer=GitHub&digits=6")
            .unwrap();
        assert_eq!(t.issuer.as_deref(), Some("GitHub"));
        assert_eq!(t.account.as_deref(), Some("eu@exemplo.com"));
        assert_eq!(t.secret.as_slice(), b"Hello!\xde\xad\xbe\xef");
        assert_eq!(t.code_at(0).len(), 6);
        let bare = Totp::parse("jbsw y3dp ehpk 3pxp").unwrap();
        assert_eq!(bare.code_at(1_700_000_000), t.code_at(1_700_000_000));
        assert_eq!(bare.remaining(1_700_000_000), 10);
        assert!(Totp::parse("otpauth://hotp/x?secret=JBSW").is_err());
        assert!(Totp::parse("não é base32!").is_err());
        assert!(Totp::parse("otpauth://totp/x?secret=JBSWY3DP&digits=9").is_err());
    }

    #[test]
    fn clock_skew_from_the_server_date_header() {
        // 2026-11-07 12:00:00 UTC.
        let date = "Sat, 07 Nov 2026 12:00:00 GMT";
        let server_ms = 1_794_052_800_000_i64;
        assert_eq!(clock_skew(date, server_ms), Some(0));
        // Relógio local 2 minutos adiantado: avisa.
        let ahead = clock_skew(date, server_ms + 120_000).unwrap();
        assert_eq!(ahead, 120);
        assert!(skew_matters(ahead));
        // Atrasado 31 s também; 30 s ainda não.
        assert!(skew_matters(clock_skew(date, server_ms - 31_000).unwrap()));
        assert!(!skew_matters(clock_skew(date, server_ms + 30_999).unwrap()));
        assert_eq!(clock_skew("ontem", server_ms), None);
    }
}
