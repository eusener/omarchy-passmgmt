//! Relé do pareamento por QR. O servidor só guarda e repassa mensagens
//! cifradas; ver `omapasswd_core::crypto::pairing` para o protocolo.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use omapasswd_proto::api::{
    PairingCreateRequest, PairingCreateResponse, PairingFetchRequest, PairingFetchResponse,
    PairingOfferResponse, PairingRequestBody, PairingResponseBody, PairingStatus,
};

use crate::AppState;
use crate::auth::{self, Auth, sha256};
use crate::error::{ApiError, ApiResult};
use crate::ratelimit::{self, ClientIp};

/// Validade de um pareamento.
pub const PAIRING_TTL_SECS: u64 = 300;

/// `POST /v1/pairings`
pub async fn create(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<PairingCreateRequest>,
) -> ApiResult<Json<PairingCreateResponse>> {
    if req.offer.len() != omapasswd_core::crypto::kem::PUBLIC_KEY_SIZE {
        return Err(ApiError::BadRequest(
            "chave efêmera com tamanho errado".into(),
        ));
    }
    let pairing_id = auth::new_id()?;
    let client = state.pool.get().await?;
    client
        .execute(
            "INSERT INTO pairings (pairing_id, account_id, offer, expires_at) VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
            &[&pairing_id, &auth.account_id, &req.offer, &(PAIRING_TTL_SECS as f64)],
        )
        .await?;
    Ok(Json(PairingCreateResponse {
        pairing_id,
        expires_in: PAIRING_TTL_SECS,
    }))
}

/// `GET /v1/pairings/{id}/offer` (sem autenticação: o dispositivo novo ainda não tem sessão).
pub async fn offer(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Path(id): Path<String>,
) -> ApiResult<Json<PairingOfferResponse>> {
    state
        .limiter
        .hit(&format!("anon:{ip}"), ratelimit::ANONYMOUS)?;
    let client = state.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT offer FROM pairings WHERE pairing_id = $1 AND expires_at > now() AND request IS NULL AND consumed_at IS NULL",
            &[&id],
        )
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(PairingOfferResponse { offer: row.get(0) }))
}

/// `POST /v1/pairings/{id}/request`: aceita um único pedido, dentro da validade.
pub async fn request(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Path(id): Path<String>,
    Json(body): Json<PairingRequestBody>,
) -> ApiResult<StatusCode> {
    state
        .limiter
        .hit(&format!("anon:{ip}"), ratelimit::ANONYMOUS)?;
    if body.request.len() > 2048 || body.fetch_token.len() < 32 {
        return Err(ApiError::BadRequest("pedido inválido".into()));
    }
    let client = state.pool.get().await?;
    let n = client
        .execute(
            "UPDATE pairings SET request = $2, fetch_token_hash = $3
             WHERE pairing_id = $1 AND expires_at > now() AND request IS NULL AND consumed_at IS NULL",
            &[&id, &body.request, &sha256(body.fetch_token.as_bytes())],
        )
        .await?;
    if n == 1 {
        return Ok(StatusCode::NO_CONTENT);
    }
    // Distingue "já usado" de "não existe/expirou" só para quem já sabe o id.
    let used = client
        .query_opt(
            "SELECT 1 FROM pairings WHERE pairing_id = $1 AND request IS NOT NULL",
            &[&id],
        )
        .await?
        .is_some();
    Err(if used {
        ApiError::Conflict("pareamento já usado".into())
    } else {
        ApiError::NotFound
    })
}

/// `GET /v1/pairings/{id}`: o dispositivo logado espera o pedido.
pub async fn status(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
) -> ApiResult<Json<PairingStatus>> {
    let client = state.pool.get().await?;
    let row = client
        .query_opt("SELECT request FROM pairings WHERE pairing_id = $1 AND account_id = $2 AND expires_at > now()", &[&id, &auth.account_id])
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(PairingStatus {
        request: row.get(0),
    }))
}

/// `POST /v1/pairings/{id}/response`: a carga cifrada para o dispositivo novo.
pub async fn respond(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    Json(body): Json<PairingResponseBody>,
) -> ApiResult<StatusCode> {
    let client = state.pool.get().await?;
    let n = client
        .execute(
            "UPDATE pairings SET response = $3
             WHERE pairing_id = $1 AND account_id = $2 AND expires_at > now() AND request IS NOT NULL AND response IS NULL",
            &[&id, &auth.account_id, &body.response],
        )
        .await?;
    if n == 1 {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::NotFound)
    }
}

/// `POST /v1/pairings/{id}/fetch`: entrega a resposta uma vez só e apaga o pareamento.
pub async fn fetch(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Path(id): Path<String>,
    Json(body): Json<PairingFetchRequest>,
) -> ApiResult<Json<PairingFetchResponse>> {
    state
        .limiter
        .hit(&format!("pairing-fetch:{ip}"), ratelimit::POLLING)?;
    let client = state.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT response, fetch_token_hash FROM pairings WHERE pairing_id = $1 AND expires_at > now() AND consumed_at IS NULL",
            &[&id],
        )
        .await?
        .ok_or(ApiError::NotFound)?;
    let stored: Option<Vec<u8>> = row.get(1);
    if !stored.is_some_and(|h| auth::constant_time_eq(&h, &sha256(body.fetch_token.as_bytes()))) {
        return Err(ApiError::NotFound);
    }
    let response: Option<Vec<u8>> = row.get(0);
    if response.is_some() {
        client
            .execute("UPDATE pairings SET consumed_at = now(), offer = '', request = NULL, response = NULL WHERE pairing_id = $1", &[&id])
            .await?;
    }
    Ok(Json(PairingFetchResponse { response }))
}
