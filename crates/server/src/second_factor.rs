//! Segundo fator opcional: uma chave de segurança FIDO2 exigida para
//! registrar dispositivos novos (login com senha e Secret Key).
//!
//! O cliente nativo monta o `clientDataJSON` com a origem sintética
//! `https://<host>`; aqui o `webauthn-rs` usa o mesmo host como RP ID. O host
//! vem de `PUBLIC_HOST`, ou do cabeçalho `Host` da requisição.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use omapasswd_proto::api::{SecondFactorAnswer, SecondFactorChallenge, SecondFactorRequire, SecondFactorStart};
use webauthn_rs::prelude::{
    Passkey, PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential, Url, Uuid,
    Webauthn, WebauthnBuilder,
};

use crate::AppState;
use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};

/// Validade de um desafio.
const CHALLENGE_TTL_SECS: i64 = 300;

fn host(state: &AppState, headers: &HeaderMap) -> ApiResult<String> {
    if let Some(h) = &state.public_host {
        return Ok(h.clone());
    }
    let raw = headers
        .get(axum::http::header::HOST)
        .and_then(|h| h.to_str().ok())
        .ok_or_else(|| ApiError::BadRequest("sem cabeçalho Host".into()))?;
    // Sem a porta: a origem sintética do cliente é https://<host>.
    let host = if let Some(rest) = raw.strip_prefix('[') {
        rest.split(']').next().unwrap_or(rest)
    } else {
        match raw.rsplit_once(':') {
            Some((h, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => h,
            _ => raw,
        }
    };
    Ok(host.to_owned())
}

fn webauthn(host: &str) -> ApiResult<Webauthn> {
    let origin = Url::parse(&format!("https://{host}")).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    WebauthnBuilder::new(host, &origin)
        .and_then(|b| b.rp_name("omapasswd").build())
        .map_err(|e| ApiError::Internal(format!("webauthn: {e}")))
}

/// UUID do usuário WebAuthn: os 128 bits do id da conta.
fn user_uuid(account_id: &str) -> Uuid {
    let bytes = hex::decode(account_id).unwrap_or_default();
    match Uuid::from_slice(bytes.get(..16).unwrap_or_default()) {
        Ok(u) => u,
        Err(_) => {
            let d = crate::auth::sha256(account_id.as_bytes());
            Uuid::from_slice(&d[..16]).expect("16 bytes")
        }
    }
}

async fn passkeys(client: &deadpool_postgres::Client, account_id: &str) -> ApiResult<Vec<Passkey>> {
    let rows = client.query("SELECT passkey FROM webauthn_credentials WHERE account_id = $1", &[&account_id]).await?;
    rows.iter()
        .map(|r| {
            serde_json::from_value(r.get::<_, serde_json::Value>(0)).map_err(|e| ApiError::Internal(e.to_string()))
        })
        .collect()
}

async fn store_challenge(
    client: &deadpool_postgres::Client,
    account_id: &str,
    kind: &str,
    state: serde_json::Value,
    name: &str,
) -> ApiResult<String> {
    let id = omapasswd_core::crypto::account::new_id().map_err(|e| ApiError::Internal(e.to_string()))?;
    client
        .execute(
            "INSERT INTO webauthn_challenges (challenge_id, account_id, kind, state, name, expires_at)
             VALUES ($1, $2, $3, $4, $5, now() + make_interval(secs => $6))",
            &[&id, &account_id, &kind, &state, &name, &(CHALLENGE_TTL_SECS as f64)],
        )
        .await?;
    Ok(id)
}

/// Consome o desafio: cada um vale uma vez só.
async fn take_challenge(
    client: &deadpool_postgres::Client,
    challenge_id: &str,
    account_id: &str,
    kind: &str,
) -> ApiResult<(serde_json::Value, String)> {
    let row = client
        .query_opt(
            "DELETE FROM webauthn_challenges WHERE challenge_id = $1 AND account_id = $2 AND kind = $3
             RETURNING state, name, expires_at > now()",
            &[&challenge_id, &account_id, &kind],
        )
        .await?
        .ok_or(ApiError::Unauthorized)?;
    if !row.get::<_, bool>(2) {
        return Err(ApiError::Unauthorized);
    }
    Ok((row.get(0), row.get(1)))
}

/// `POST /v1/account/second-factor/register`: começa o cadastro de uma chave.
pub async fn register_start(
    State(state): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
    Json(req): Json<SecondFactorStart>,
) -> ApiResult<Json<SecondFactorChallenge>> {
    let wa = webauthn(&host(&state, &headers)?)?;
    let client = state.pool.get().await?;
    let email: String =
        client.query_one("SELECT email FROM accounts WHERE account_id = $1", &[&auth.account_id]).await?.get(0);
    let exclude: Vec<_> = passkeys(&client, &auth.account_id).await?.iter().map(|p| p.cred_id().clone()).collect();
    let (options, reg) = wa
        .start_passkey_registration(user_uuid(&auth.account_id), &email, &email, Some(exclude))
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let reg = serde_json::to_value(&reg).map_err(|e| ApiError::Internal(e.to_string()))?;
    let name = req.name.trim().chars().take(64).collect::<String>();
    let challenge_id = store_challenge(&client, &auth.account_id, "register", reg, &name).await?;
    let options = serde_json::to_value(&options).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Json(SecondFactorChallenge { challenge_id, options }))
}

/// `POST /v1/account/second-factor/register/finish`
pub async fn register_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    auth: Auth,
    Json(req): Json<SecondFactorAnswer>,
) -> ApiResult<()> {
    let wa = webauthn(&host(&state, &headers)?)?;
    let client = state.pool.get().await?;
    let (reg, name) = take_challenge(&client, &req.challenge_id, &auth.account_id, "register").await?;
    let reg: PasskeyRegistration = serde_json::from_value(reg).map_err(|e| ApiError::Internal(e.to_string()))?;
    let cred: RegisterPublicKeyCredential =
        serde_json::from_value(req.credential).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let passkey = wa.finish_passkey_registration(&cred, &reg).map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let id: &[u8] = passkey.cred_id().as_ref();
    let value = serde_json::to_value(&passkey).map_err(|e| ApiError::Internal(e.to_string()))?;
    client
        .execute(
            "INSERT INTO webauthn_credentials (credential_id, account_id, passkey, name) VALUES ($1, $2, $3, $4)",
            &[&id, &auth.account_id, &value, &name],
        )
        .await?;
    Ok(())
}

/// `DELETE /v1/account/second-factor/{credential_id}` (base64url). Sem chaves,
/// a exigência do segundo fator é desligada, para a conta não ficar presa.
pub async fn remove(State(state): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<()> {
    let id = omapasswd_proto::b64::decode(&id).map_err(|_| ApiError::BadRequest("id inválido".into()))?;
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    let n = tx
        .execute(
            "DELETE FROM webauthn_credentials WHERE credential_id = $1 AND account_id = $2",
            &[&id, &auth.account_id],
        )
        .await?;
    if n == 0 {
        return Err(ApiError::NotFound);
    }
    tx.execute(
        "UPDATE accounts SET require_webauthn = false WHERE account_id = $1
         AND NOT EXISTS (SELECT 1 FROM webauthn_credentials WHERE account_id = $1)",
        &[&auth.account_id],
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// `POST /v1/account/second-factor/require`
pub async fn require(State(state): State<AppState>, auth: Auth, Json(req): Json<SecondFactorRequire>) -> ApiResult<()> {
    let client = state.pool.get().await?;
    let n = client
        .execute(
            "UPDATE accounts SET require_webauthn = $2 WHERE account_id = $1
             AND ($2 = false OR EXISTS (SELECT 1 FROM webauthn_credentials WHERE account_id = $1))",
            &[&auth.account_id, &req.required],
        )
        .await?;
    if n == 0 {
        return Err(ApiError::Conflict("cadastre uma chave de segurança antes de exigi-la".into()));
    }
    Ok(())
}

/// No login de uma conta que exige o segundo fator: sem resposta, devolve
/// um desafio (401 com o desafio); com resposta, confere a asserção.
pub async fn check_login(
    state: &AppState,
    headers: &HeaderMap,
    client: &deadpool_postgres::Client,
    account_id: &str,
    answer: Option<SecondFactorAnswer>,
) -> ApiResult<()> {
    let wa = webauthn(&host(state, headers)?)?;
    let mut keys = passkeys(client, account_id).await?;
    let Some(answer) = answer else {
        let (options, auth) =
            wa.start_passkey_authentication(&keys).map_err(|e| ApiError::Internal(format!("webauthn: {e}")))?;
        let auth = serde_json::to_value(&auth).map_err(|e| ApiError::Internal(e.to_string()))?;
        let challenge_id = store_challenge(client, account_id, "login", auth, "").await?;
        let options = serde_json::to_value(&options).map_err(|e| ApiError::Internal(e.to_string()))?;
        return Err(ApiError::SecondFactorRequired(SecondFactorChallenge { challenge_id, options }));
    };
    let (auth, _) = take_challenge(client, &answer.challenge_id, account_id, "login").await?;
    let auth: PasskeyAuthentication = serde_json::from_value(auth).map_err(|e| ApiError::Internal(e.to_string()))?;
    let cred: PublicKeyCredential = serde_json::from_value(answer.credential).map_err(|_| ApiError::Unauthorized)?;
    let result = wa.finish_passkey_authentication(&cred, &auth).map_err(|_| ApiError::Unauthorized)?;
    // Contador de assinaturas atualizado: uma chave clonada aparece como regressão.
    for key in keys.iter_mut() {
        if key.update_credential(&result) == Some(true) {
            let id: &[u8] = key.cred_id().as_ref();
            let value = serde_json::to_value(&*key).map_err(|e| ApiError::Internal(e.to_string()))?;
            client
                .execute("UPDATE webauthn_credentials SET passkey = $2 WHERE credential_id = $1", &[&id, &value])
                .await?;
        }
    }
    Ok(())
}
