//! Limite de tentativas por IP real e atraso progressivo por conta.
//!
//! O IP vem do par TCP. `X-Forwarded-For` só é lido quando o par é um proxy
//! confiável (`TRUSTED_PROXIES`, por exemplo a rede do Caddy no compose); caso
//! contrário qualquer um forjaria o cabeçalho para fugir do limite. Atrás do
//! proxy, cada cliente é limitado pelo próprio IP, e não todos juntos pelo IP
//! do proxy.
//!
//! Por conta não há bloqueio, só atraso: quem sabe o e-mail do dono não
//! consegue impedir o dono de entrar. O `auth_secret` tem 256 bits, então o
//! ataque online à conta já é inviável; o limite por IP protege o servidor.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;

use crate::AppState;
use crate::error::ApiError;

/// Uma rede em notação CIDR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr {
    addr: IpAddr,
    prefix: u8,
}

impl Cidr {
    pub fn parse(s: &str) -> Option<Self> {
        let (a, p) = s.split_once('/').unwrap_or((s, ""));
        let addr: IpAddr = a.trim().parse().ok()?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = if p.is_empty() {
            max
        } else {
            p.trim().parse().ok()?
        };
        (prefix <= max).then_some(Self { addr, prefix })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip) {
            (IpAddr::V4(n), IpAddr::V4(i)) => {
                let mask = if self.prefix == 0 {
                    0
                } else {
                    u32::MAX << (32 - self.prefix)
                };
                u32::from(n) & mask == u32::from(i) & mask
            }
            (IpAddr::V6(n), IpAddr::V6(i)) => {
                let mask = if self.prefix == 0 {
                    0
                } else {
                    u128::MAX << (128 - self.prefix)
                };
                u128::from(n) & mask == u128::from(i) & mask
            }
            _ => false,
        }
    }
}

/// Lê `TRUSTED_PROXIES` ("172.16.0.0/12, 127.0.0.1").
pub fn parse_trusted(list: &str) -> Vec<Cidr> {
    list.split(',')
        .filter(|s| !s.trim().is_empty())
        .filter_map(Cidr::parse)
        .collect()
}

/// O IP do cliente: o par TCP, ou, se o par for um proxy confiável, o
/// endereço mais à direita do `X-Forwarded-For` que não seja de proxy.
pub fn client_ip(peer: IpAddr, forwarded_for: Option<&str>, trusted: &[Cidr]) -> IpAddr {
    let is_trusted = |ip: IpAddr| trusted.iter().any(|c| c.contains(ip));
    if !is_trusted(peer) {
        return peer;
    }
    forwarded_for
        .into_iter()
        .flat_map(|h| h.rsplit(','))
        .filter_map(|s| s.trim().parse::<IpAddr>().ok())
        .find(|ip| !is_trusted(*ip))
        .unwrap_or(peer)
}

/// IP real do cliente, como extrator do axum.
#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip())
            .ok_or_else(|| ApiError::Internal("sem endereço do par".into()))?;
        let xff = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok());
        Ok(ClientIp(client_ip(peer, xff, &state.trusted_proxies)))
    }
}

/// Configuração de um tipo de limite.
#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub max: u32,
    pub window: Duration,
    /// Bloqueio após estourar; dobra a cada novo estouro, até `max_block`.
    pub block: Duration,
    pub max_block: Duration,
}

/// 20 falhas de login em 5 minutos por IP.
pub const LOGIN_FAILURES: Limit = Limit {
    max: 20,
    window: Duration::from_secs(300),
    block: Duration::from_secs(60),
    max_block: Duration::from_secs(3600),
};
/// Cadastro, convite e pré-login: 30 requisições em 5 minutos por IP.
pub const ANONYMOUS: Limit = Limit {
    max: 30,
    window: Duration::from_secs(300),
    block: Duration::from_secs(60),
    max_block: Duration::from_secs(3600),
};

/// Consultas repetidas (pareamento): 120 em 5 minutos por IP.
pub const POLLING: Limit = Limit {
    max: 120,
    window: Duration::from_secs(300),
    block: Duration::from_secs(60),
    max_block: Duration::from_secs(3600),
};

struct Bucket {
    window_start: Instant,
    hits: u32,
    blocked_until: Option<Instant>,
    strikes: u32,
}

/// Contadores em memória (o servidor é uma instância só).
#[derive(Default)]
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl RateLimiter {
    /// Recusa se o balde estiver bloqueado.
    pub fn check(&self, key: &str) -> Result<(), ApiError> {
        let now = Instant::now();
        let buckets = self.buckets.lock().expect("mutex");
        if let Some(until) = buckets.get(key).and_then(|b| b.blocked_until)
            && until > now
        {
            return Err(ApiError::TooManyRequests {
                retry_after_secs: (until - now).as_secs().max(1),
            });
        }
        Ok(())
    }

    /// Conta um evento e bloqueia o balde se passar do limite.
    pub fn hit(&self, key: &str, limit: Limit) -> Result<(), ApiError> {
        self.check(key)?;
        let now = Instant::now();
        let mut buckets = self.buckets.lock().expect("mutex");
        let b = buckets.entry(key.to_owned()).or_insert(Bucket {
            window_start: now,
            hits: 0,
            blocked_until: None,
            strikes: 0,
        });
        if now.duration_since(b.window_start) > limit.window {
            b.window_start = now;
            b.hits = 0;
        }
        b.hits += 1;
        if b.hits > limit.max {
            let factor = 2u32.saturating_pow(b.strikes);
            let block = limit.block.saturating_mul(factor).min(limit.max_block);
            b.blocked_until = Some(now + block);
            b.strikes += 1;
            b.hits = 0;
            b.window_start = now;
            return Err(ApiError::TooManyRequests {
                retry_after_secs: block.as_secs(),
            });
        }
        Ok(())
    }

    /// Esquece buckets velhos, para a memória não crescer.
    pub fn sweep(&self, older_than: Duration) {
        let now = Instant::now();
        self.buckets.lock().expect("mutex").retain(|_, b| {
            b.blocked_until.is_some_and(|u| u > now)
                || now.duration_since(b.window_start) < older_than
        });
    }
}

/// Atraso por conta depois de falhas seguidas: nenhum até 3 falhas, depois
/// 250 ms dobrando até 5 s. Volta a zero no primeiro login certo.
pub fn account_delay(failures: i32) -> Duration {
    if failures < 3 {
        return Duration::ZERO;
    }
    let ms = 250u64.saturating_mul(1u64 << (failures - 3).min(10));
    Duration::from_millis(ms.min(5000))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn forwarded_for_is_used_only_behind_a_trusted_proxy() {
        let trusted = parse_trusted("172.16.0.0/12, ::1");
        // Par desconfiado: o cabeçalho é ignorado (não dá para forjar).
        assert_eq!(
            client_ip(ip("203.0.113.9"), Some("1.2.3.4"), &trusted),
            ip("203.0.113.9")
        );
        // Par confiável: o endereço mais à direita que não é proxy.
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some("1.2.3.4, 198.51.100.7"), &trusted),
            ip("198.51.100.7")
        );
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some("1.2.3.4, 172.18.0.5"), &trusted),
            ip("1.2.3.4")
        );
        assert_eq!(
            client_ip(ip("172.18.0.2"), None, &trusted),
            ip("172.18.0.2")
        );
        assert_eq!(
            client_ip(ip("::1"), Some("2001:db8::1"), &trusted),
            ip("2001:db8::1")
        );
        assert!(Cidr::parse("10.0.0.0/33").is_none());
    }

    #[test]
    fn blocks_after_the_limit_with_growing_backoff() {
        let rl = RateLimiter::default();
        let limit = Limit {
            max: 3,
            window: Duration::from_secs(60),
            block: Duration::from_secs(10),
            max_block: Duration::from_secs(25),
        };
        for _ in 0..3 {
            rl.hit("k", limit).unwrap();
        }
        let first = rl.hit("k", limit).unwrap_err();
        assert!(matches!(
            first,
            ApiError::TooManyRequests {
                retry_after_secs: 10
            }
        ));
        assert!(rl.check("k").is_err());
        assert!(rl.check("outro").is_ok());
    }

    #[test]
    fn account_delay_grows_and_caps() {
        assert_eq!(account_delay(0), Duration::ZERO);
        assert_eq!(account_delay(2), Duration::ZERO);
        assert_eq!(account_delay(3), Duration::from_millis(250));
        assert_eq!(account_delay(4), Duration::from_millis(500));
        assert_eq!(account_delay(50), Duration::from_secs(5));
    }
}
