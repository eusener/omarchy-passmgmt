//! Convites de cadastro: de uso único, com validade, gerados pelo administrador.
//! O banco guarda só o SHA-256 do código.

use deadpool_postgres::GenericClient;

use crate::auth::{random, sha256};
use crate::error::{ApiError, ApiResult};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Normaliza um código digitado: maiúsculas, sem espaços nem hífens.
pub fn normalize(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
}

/// Gera um convite válido por `ttl_secs` e devolve o código (`OPI-XXXXX-…`).
pub async fn create(client: &impl GenericClient, ttl_secs: u64, note: &str) -> ApiResult<String> {
    let bytes = random::<15>()?;
    let mut body = String::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            body.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    let code = format!("OPI{body}");
    client
        .execute(
            "INSERT INTO invites (code_hash, expires_at, note) VALUES ($1, now() + make_interval(secs => $2), $3)",
            &[&sha256(code.as_bytes()), &(ttl_secs as f64), &note],
        )
        .await?;
    let groups: Vec<String> = body
        .as_bytes()
        .chunks(6)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect();
    Ok(format!("OPI-{}", groups.join("-")))
}

/// Consome um convite na transação do cadastro. Falha se ele não existir,
/// tiver expirado, já tiver sido usado ou revogado.
pub async fn consume(client: &impl GenericClient, code: &str, account_id: &str) -> ApiResult<()> {
    let n = client
        .execute(
            "UPDATE invites SET used_at = now(), used_by = $2
             WHERE code_hash = $1 AND used_at IS NULL AND revoked_at IS NULL AND expires_at > now()",
            &[&sha256(normalize(code).as_bytes()), &account_id],
        )
        .await?;
    if n == 1 {
        Ok(())
    } else {
        Err(ApiError::InvalidInvite)
    }
}

/// Revoga um convite ainda não usado.
pub async fn revoke(client: &impl GenericClient, code: &str) -> ApiResult<bool> {
    let n = client
        .execute(
            "UPDATE invites SET revoked_at = now() WHERE code_hash = $1 AND used_at IS NULL AND revoked_at IS NULL",
            &[&sha256(normalize(code).as_bytes())],
        )
        .await?;
    Ok(n == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_ignores_dashes_and_case() {
        assert_eq!(normalize("opi-abcde-12345"), "OPIABCDE12345");
    }
}
