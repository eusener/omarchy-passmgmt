//! Checagem de senhas vazadas na base Pwned Passwords, por k-anonimato.
//!
//! Só os 5 primeiros caracteres hexadecimais do SHA-1 da senha saem da
//! máquina (`GET /range/{prefixo}`). A resposta traz todos os sufixos com o
//! mesmo prefixo, e a comparação com o resto do hash acontece aqui. Com
//! `Add-Padding: true`, o servidor completa a lista com sufixos falsos de
//! contagem zero, para que o tamanho da resposta não revele o prefixo.
//!
//! As respostas ficam num cache local cifrado por 7 dias. A linha do cache é
//! identificada por um HMAC do prefixo, e não pelo prefixo, para que o
//! arquivo não revele quais prefixos o cofre tem.

use std::collections::HashMap;
use std::sync::Arc;

use hmac::{Hmac, KeyInit, Mac};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::crypto::envelope::{Envelope, Padding};
use crate::crypto::key::SymmetricKey;
use crate::crypto::purpose::Purpose;
use crate::vault::cache::Cache;

/// Endereço da API pública.
pub const DEFAULT_BASE: &str = "https://api.pwnedpasswords.com";

/// Validade de uma resposta no cache.
pub const CACHE_TTL_MS: i64 = 7 * 24 * 3600 * 1000;

/// Uma faixa: sufixo de 35 caracteres → ocorrências (sem o preenchimento).
pub type Range = HashMap<String, u64>;

/// Erros da consulta.
#[derive(Debug, thiserror::Error)]
pub enum BreachError {
    #[error("serviço de senhas vazadas inacessível: {0}")]
    Http(#[from] reqwest::Error),
    #[error("resposta inválida do serviço de senhas vazadas")]
    Format,
    #[error("cache: {0}")]
    Cache(#[from] crate::vault::cache::CacheError),
}

/// O SHA-1 da senha, em hexadecimal maiúsculo, dividido em prefixo (5) e
/// sufixo (35). Só o prefixo é enviado.
pub fn hash_parts(password: &str) -> (String, Zeroizing<String>) {
    let digest = Sha1::digest(password.as_bytes());
    let hex: Zeroizing<String> = Zeroizing::new(digest.iter().map(|b| format!("{b:02X}")).collect());
    (hex[..5].to_owned(), Zeroizing::new(hex[5..].to_owned()))
}

/// Lê a resposta `SUFIXO:contagem` por linha, sem as linhas de
/// preenchimento (contagem zero).
pub fn parse_range(body: &str) -> Result<HashMap<String, u64>, BreachError> {
    let mut out = HashMap::new();
    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (suffix, count) = line.split_once(':').ok_or(BreachError::Format)?;
        if suffix.len() != 35 || !suffix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(BreachError::Format);
        }
        let count: u64 = count.trim().parse().map_err(|_| BreachError::Format)?;
        if count > 0 {
            out.insert(suffix.to_ascii_uppercase(), count);
        }
    }
    Ok(out)
}

/// Cliente da API de faixas.
#[derive(Clone)]
pub struct RangeClient {
    http: reqwest::Client,
    base: Arc<str>,
}

impl RangeClient {
    /// Cliente HTTPS com as raízes do webpki. `base` aceita `http://` só para
    /// os testes, com um servidor falso local.
    pub fn new(base: &str) -> Result<Self, BreachError> {
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|_| BreachError::Format)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let http = reqwest::Client::builder()
            .tls_backend_preconfigured(config)
            .https_only(base.starts_with("https://"))
            .timeout(std::time::Duration::from_secs(30))
            // Nenhum cookie, credencial nem identificador do cofre ou da conta.
            .user_agent(concat!("omapasswd/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { http, base: base.trim_end_matches('/').into() })
    }

    /// Baixa a faixa de um prefixo de 5 caracteres hexadecimais.
    pub async fn range(&self, prefix: &str) -> Result<HashMap<String, u64>, BreachError> {
        if prefix.len() != 5 || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(BreachError::Format);
        }
        let body = self
            .http
            .get(format!("{}/range/{}", self.base, prefix.to_ascii_uppercase()))
            .header("Add-Padding", "true")
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        parse_range(&body)
    }
}

/// Cache cifrado das faixas de uma conta, sobre o cache local.
pub struct RangeCache<'a> {
    cache: &'a Cache,
    seal: SymmetricKey,
    tag: SymmetricKey,
    account_id: &'a str,
}

impl<'a> RangeCache<'a> {
    /// `seal` e `tag` são chaves locais distintas da conta.
    pub fn new(cache: &'a Cache, account_id: &'a str, seal: SymmetricKey, tag: SymmetricKey) -> Self {
        Self { cache, seal, tag, account_id }
    }

    fn tag_of(&self, prefix: &str) -> Vec<u8> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(self.tag.expose()).expect("HMAC aceita qualquer chave");
        mac.update(prefix.as_bytes());
        mac.finalize().into_bytes().to_vec()
    }

    /// A faixa guardada e quando foi baixada, se houver.
    pub fn get(&self, prefix: &str) -> Result<Option<(i64, Range)>, BreachError> {
        let tag = self.tag_of(prefix);
        let Some((fetched_at, envelope)) = self.cache.breach_range(&tag)? else { return Ok(None) };
        let plain = Envelope::from_bytes(envelope)
            .open(&self.seal, Purpose::LocalCache, &[self.account_id.as_bytes(), b"breach", prefix.as_bytes()])
            .map_err(|_| BreachError::Format)?;
        let map = serde_json::from_slice(&plain).map_err(|_| BreachError::Format)?;
        Ok(Some((fetched_at, map)))
    }

    /// A faixa ainda vale (baixada há menos de 7 dias)?
    pub fn fresh(&self, prefix: &str, now: i64) -> bool {
        matches!(self.get(prefix), Ok(Some((at, _))) if now - at < CACHE_TTL_MS && at <= now)
    }

    pub fn put(&self, prefix: &str, range: &HashMap<String, u64>, now: i64) -> Result<(), BreachError> {
        let plain = serde_json::to_vec(range).expect("serializa");
        let envelope = Envelope::seal(
            &self.seal,
            Purpose::LocalCache,
            &[self.account_id.as_bytes(), b"breach", prefix.as_bytes()],
            &plain,
            Padding::Bucket256,
        )
        .map_err(|_| BreachError::Format)?;
        self.cache.put_breach_range(&self.tag_of(prefix), now, envelope.as_bytes())?;
        Ok(())
    }

    /// Ocorrências da senha segundo o cache (`None` se a faixa não foi baixada).
    pub fn count(&self, password: &str) -> Option<u64> {
        let (prefix, suffix) = hash_parts(password);
        let (_, range) = self.get(&prefix).ok()??;
        Some(range.get(suffix.as_str()).copied().unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_sha1() {
        // SHA-1("password") = 5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8
        let (prefix, suffix) = hash_parts("password");
        assert_eq!(prefix, "5BAA6");
        assert_eq!(suffix.as_str(), "1E4C9B93F3F0682250B6CF8331B7EE68FD8");
    }

    #[test]
    fn parses_ranges_and_drops_padding() {
        let body = "1E4C9B93F3F0682250B6CF8331B7EE68FD8:9545824\r\n\
                    0018A45C4D1DEF81644B54AB7F969B88D65:0\r\n\
                    00D4F6E8FA6EECAD2A3AA415EEC418D38EC:2\r\n";
        let map = parse_range(body).unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map["1E4C9B93F3F0682250B6CF8331B7EE68FD8"], 9545824);
        assert!(parse_range("nada").is_err());
        assert!(parse_range("ABC:1").is_err());
    }

    /// A API pública de verdade, com o prefixo de "password" (fora do
    /// `just check`): `cargo test -p omapasswd-core real_api -- --ignored`.
    #[tokio::test]
    #[ignore = "consulta api.pwnedpasswords.com"]
    async fn real_api() {
        let range = RangeClient::new(DEFAULT_BASE).unwrap().range("5BAA6").await.unwrap();
        assert!(range["1E4C9B93F3F0682250B6CF8331B7EE68FD8"] > 1_000_000);
    }

    #[test]
    fn cache_is_sealed_and_keyed_by_hmac() {
        let cache = Cache::in_memory().unwrap();
        let rc = RangeCache::new(&cache, "conta", SymmetricKey::from_bytes([1; 32]), SymmetricKey::from_bytes([2; 32]));
        let range = HashMap::from([("1E4C9B93F3F0682250B6CF8331B7EE68FD8".to_owned(), 3u64)]);
        rc.put("5BAA6", &range, 1_000).unwrap();
        assert_eq!(rc.count("password"), Some(3));
        assert_eq!(rc.count("outra-coisa-qualquer"), None);
        assert!(rc.fresh("5BAA6", 1_000 + CACHE_TTL_MS - 1));
        assert!(!rc.fresh("5BAA6", 1_000 + CACHE_TTL_MS));
        // Nada do prefixo nem dos sufixos fica legível no banco.
        let rows = cache.dump_breach_rows().unwrap();
        assert_eq!(rows.len(), 1);
        for (tag, env) in rows {
            assert_ne!(tag, b"5BAA6");
            assert!(!env.windows(5).any(|w| w == b"5BAA6" || w == b"1E4C9"));
        }
        // Outra chave não abre.
        let other =
            RangeCache::new(&cache, "conta", SymmetricKey::from_bytes([9; 32]), SymmetricKey::from_bytes([2; 32]));
        assert!(other.get("5BAA6").is_err());
    }
}
