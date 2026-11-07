//! Verificador do `auth_secret`, tokens de sessão e o extrator de autenticação.

use argon2::{Algorithm, Argon2, Params, Version};
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use hmac::{Hmac, KeyInit, Mac};
use omapasswd_proto::b64;
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::error::{ApiError, ApiResult};

/// Validade de uma sessão.
pub const SESSION_TTL_SECS: u64 = 30 * 24 * 60 * 60;

// O auth_secret tem 256 bits de entropia (vem da Secret Key), então o
// Argon2id aqui é defesa em profundidade, não a barreira principal.
const VERIFIER_M: u32 = 19 * 1024;
const VERIFIER_T: u32 = 2;
const VERIFIER_P: u32 = 1;

fn argon(m: u32, t: u32, p: u32) -> Argon2<'static> {
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(m, t, p, Some(32)).expect("parâmetros fixos válidos"),
    )
}

/// Gera o verificador `argon2id$m,t,p$salt$hash` (base64url) de um auth_secret.
pub fn make_verifier(auth_secret: &[u8]) -> ApiResult<String> {
    let salt = random::<16>()?;
    let mut hash = [0u8; 32];
    argon(VERIFIER_M, VERIFIER_T, VERIFIER_P)
        .hash_password_into(auth_secret, &salt, &mut hash)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(format!(
        "argon2id${VERIFIER_M},{VERIFIER_T},{VERIFIER_P}${}${}",
        b64::encode(&salt),
        b64::encode(&hash)
    ))
}

/// Confere um auth_secret contra o verificador, em tempo constante na comparação.
pub fn check_verifier(verifier: &str, auth_secret: &[u8]) -> bool {
    let parts: Vec<&str> = verifier.split('$').collect();
    let [alg, params, salt, hash] = parts.as_slice() else {
        return false;
    };
    if *alg != "argon2id" {
        return false;
    }
    let nums: Vec<u32> = params.split(',').filter_map(|n| n.parse().ok()).collect();
    let [m, t, p] = nums.as_slice() else {
        return false;
    };
    let (Ok(salt), Ok(expected)) = (b64::decode(salt), b64::decode(hash)) else {
        return false;
    };
    let mut out = [0u8; 32];
    if argon(*m, *t, *p)
        .hash_password_into(auth_secret, &salt, &mut out)
        .is_err()
    {
        return false;
    }
    constant_time_eq(&out, &expected)
}

/// Gasta o mesmo tempo de uma verificação, para que um e-mail inexistente
/// não responda mais rápido que um existente.
pub fn burn_verification_time(auth_secret: &[u8]) {
    let mut out = [0u8; 32];
    let _ = argon(VERIFIER_M, VERIFIER_T, VERIFIER_P).hash_password_into(
        auth_secret,
        &[0u8; 16],
        &mut out,
    );
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn random<const N: usize>() -> ApiResult<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(b)
}

/// Um id aleatório de 128 bits em hexadecimal.
pub fn new_id() -> ApiResult<String> {
    Ok(hex::encode(random::<16>()?))
}

/// SHA-256, usado para guardar tokens e códigos de convite sem o valor original.
pub fn sha256(data: &[u8]) -> Vec<u8> {
    Sha256::digest(data).to_vec()
}

pub fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC aceita qualquer chave");
    for p in parts {
        mac.update(&(p.len() as u32).to_be_bytes());
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

/// Cria uma sessão para o dispositivo e devolve o token (só o hash fica no banco).
pub async fn create_session(
    client: &impl deadpool_postgres::GenericClient,
    account_id: &str,
    device_id: &str,
) -> ApiResult<String> {
    let token = b64::encode(&random::<32>()?);
    client
        .execute(
            "INSERT INTO sessions (token_hash, device_id, account_id, expires_at)
             VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
            &[
                &sha256(token.as_bytes()),
                &device_id,
                &account_id,
                &(SESSION_TTL_SECS as f64),
            ],
        )
        .await?;
    Ok(token)
}

/// Conta e dispositivo autenticados pela sessão.
#[derive(Debug, Clone)]
pub struct Auth {
    pub account_id: String,
    pub device_id: String,
    pub token_hash: Vec<u8>,
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .ok_or(ApiError::Unauthorized)?;
        let token = header
            .strip_prefix("Bearer ")
            .ok_or(ApiError::Unauthorized)?;
        let token_hash = sha256(token.as_bytes());
        let client = state.pool.get().await?;
        let row = client
            .query_opt(
                "SELECT s.account_id, s.device_id FROM sessions s
                 JOIN devices d ON d.device_id = s.device_id
                 JOIN accounts a ON a.account_id = s.account_id
                 WHERE s.token_hash = $1 AND s.expires_at > now()
                   AND d.revoked_at IS NULL AND a.disabled_at IS NULL",
                &[&token_hash],
            )
            .await?
            .ok_or(ApiError::Unauthorized)?;
        let auth = Auth {
            account_id: row.get(0),
            device_id: row.get(1),
            token_hash,
        };
        client
            .execute(
                "UPDATE devices SET last_seen_at = now() WHERE device_id = $1",
                &[&auth.device_id],
            )
            .await?;
        Ok(auth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifier_accepts_only_the_right_secret() {
        let v = make_verifier(b"segredo-de-32-bytes-.............").unwrap();
        assert!(check_verifier(&v, b"segredo-de-32-bytes-............."));
        assert!(!check_verifier(&v, b"segredo-de-32-bytes-............x"));
        assert!(!check_verifier("lixo", b"x"));
        // O verificador não contém o segredo.
        assert!(!v.contains(&b64::encode(b"segredo-de-32-bytes-.............")));
        // Salts aleatórios: dois verificadores do mesmo segredo diferem.
        assert_ne!(
            v,
            make_verifier(b"segredo-de-32-bytes-.............").unwrap()
        );
    }
}
