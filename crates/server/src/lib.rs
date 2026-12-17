//! Servidor de sincronização auto-hospedado do omapasswd.
//!
//! O servidor guarda e ordena dados cifrados e assinados pelos clientes.
//! Nenhuma decisão de segurança depende dele ser honesto, exceto
//! disponibilidade (ver `docs/threat-model.md`).

pub mod accounts;
pub mod admin;
pub mod auth;
pub mod db;
pub mod error;
pub mod events;
pub mod identity;
pub mod invites;
pub mod pairing;
pub mod ratelimit;
pub mod second_factor;
pub mod vaults;

use std::sync::Arc;
use std::time::Instant;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use deadpool_postgres::Pool;
use omapasswd_proto::api::{InfoResponse, PROTOCOL_VERSION};

/// Versão mínima de cliente aceita para sincronizar.
pub const MIN_CLIENT_VERSION: &str = "0.1.0";

/// Estado compartilhado pelas rotas.
#[derive(Clone)]
pub struct AppState {
    pub pool: Pool,
    pub min_client_version: String,
    /// Proxies cujo `X-Forwarded-For` é confiável (`TRUSTED_PROXIES`).
    pub trusted_proxies: Vec<ratelimit::Cidr>,
    pub limiter: Arc<ratelimit::RateLimiter>,
    pub identity: identity::Identity,
    /// Notificações de cofre alterado (SSE). `None` desliga o endpoint.
    pub events: Option<tokio::sync::broadcast::Sender<events::VaultEvent>>,
    /// Host público (`PUBLIC_HOST`), RP ID do segundo fator. Sem ele, vale o
    /// cabeçalho `Host` da requisição.
    pub public_host: Option<String>,
}

impl AppState {
    pub fn new(pool: Pool) -> Self {
        Self {
            pool,
            min_client_version: MIN_CLIENT_VERSION.to_owned(),
            trusted_proxies: Vec::new(),
            limiter: Arc::new(ratelimit::RateLimiter::default()),
            identity: identity::Identity::ephemeral(),
            events: Some(tokio::sync::broadcast::channel(1024).0),
            public_host: None,
        }
    }
}

/// Todas as rotas do servidor.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/info", get(info))
        .route("/v1/identity", get(identity_document))
        .route("/v1/accounts", post(accounts::register))
        .route("/v1/accounts/lookup", post(accounts::lookup))
        .route("/v1/prelogin", post(accounts::prelogin))
        .route("/v1/login", post(accounts::login))
        .route("/v1/session/refresh", post(accounts::refresh))
        .route("/v1/session/logout", post(accounts::logout))
        .route("/v1/account", get(accounts::me))
        .route("/v1/account/key-change", post(accounts::change_keys))
        .route("/v1/account/key-record", post(accounts::update_key_record))
        .route("/v1/account/second-factor/register", post(second_factor::register_start))
        .route("/v1/account/second-factor/register/finish", post(second_factor::register_finish))
        .route("/v1/account/second-factor/require", post(second_factor::require))
        .route("/v1/account/second-factor/{id}", axum::routing::delete(second_factor::remove))
        .route("/v1/devices", get(accounts::devices))
        .route("/v1/devices/revocations", get(accounts::revocations))
        .route("/v1/devices/{id}/revoke", post(accounts::revoke_device))
        .route("/v1/devices/{id}/certificate", axum::routing::put(accounts::put_certificate))
        .route("/v1/events", get(events::stream))
        .route("/v1/vaults", get(vaults::list).post(vaults::create))
        .route("/v1/vaults/{vault}", axum::routing::delete(vaults::delete))
        .route("/v1/vaults/{vault}/members", get(vaults::member_entries).post(vaults::append_member))
        .route("/v1/vaults/{vault}/changes", post(vaults::apply_changes))
        .route("/v1/vaults/{vault}/grants", get(vaults::grants).put(vaults::put_grant))
        .route("/v1/vaults/{vault}/items", get(vaults::item_records).post(vaults::append_item))
        .route("/v1/vaults/{vault}/checkpoints", post(vaults::put_checkpoint))
        .route("/v1/vaults/{vault}/checkpoint", get(vaults::latest_checkpoint))
        .route("/v1/pairings", post(pairing::create))
        .route("/v1/pairings/{id}", get(pairing::status))
        .route("/v1/pairings/{id}/offer", get(pairing::offer))
        .route("/v1/pairings/{id}/request", post(pairing::request))
        .route("/v1/pairings/{id}/response", post(pairing::respond))
        .route("/v1/pairings/{id}/fetch", post(pairing::fetch))
        .route(
            "/v1/vaults/{vault}/attachments/{attachment}",
            get(vaults::get_attachment)
                .put(vaults::put_attachment)
                .delete(vaults::delete_attachment)
                // Só esta rota aceita corpos grandes; as demais ficam no padrão de 2 MB.
                .layer(DefaultBodyLimit::max(vaults::MAX_ATTACHMENT_BODY)),
        )
        .layer(middleware::from_fn(log_request))
        .with_state(state)
}

/// Responde 200 só se o banco responde.
async fn healthz(State(state): State<AppState>) -> Result<&'static str, error::ApiError> {
    let client = state.pool.get().await?;
    client.query_one("SELECT 1", &[]).await?;
    Ok("ok")
}

async fn info(State(state): State<AppState>) -> Json<InfoResponse> {
    Json(InfoResponse {
        server_version: env!("CARGO_PKG_VERSION").to_owned(),
        protocols: vec![PROTOCOL_VERSION],
        min_client_version: state.min_client_version.clone(),
    })
}

/// `GET /v1/identity`: chave pública, rotações e atestação dos certificados TLS.
/// Sem atestação publicada, 503 com o motivo (pendente ou nome divergente).
async fn identity_document(
    State(state): State<AppState>,
) -> Result<Json<omapasswd_core::crypto::server_identity::IdentityDocument>, error::ApiError> {
    if let Some(doc) = state.identity.document() {
        return Ok(Json(doc));
    }
    Err(match state.identity.problem() {
        Some(identity::AttestProblem::NameMismatch { .. }) => error::ApiError::AttestationNameMismatch,
        _ => error::ApiError::AttestationPending,
    })
}

/// Registra método, caminho (sem query string), status e duração. Nunca
/// registra corpos, cabeçalhos nem tokens.
async fn log_request(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let start = Instant::now();
    let response = next.run(req).await;
    tracing::info!(%method, %path, status = response.status().as_u16(), ms = start.elapsed().as_millis() as u64, "requisição");
    response
}
