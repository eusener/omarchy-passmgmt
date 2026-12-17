//! Erros da API, com corpo JSON estável e sem dados sensíveis.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use omapasswd_proto::api::ErrorBody;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("não autenticado")]
    Unauthorized,
    #[error("sem permissão")]
    Forbidden,
    /// Também usado para recursos de outra conta: o servidor responde como se
    /// eles não existissem.
    #[error("não encontrado")]
    NotFound,
    #[error("conflito: {0}")]
    Conflict(String),
    #[error("requisição inválida: {0}")]
    BadRequest(String),
    #[error("limite de tentativas excedido")]
    TooManyRequests { retry_after_secs: u64 },
    #[error("conteúdo grande demais")]
    PayloadTooLarge,
    #[error("convite inválido, expirado ou já usado")]
    InvalidInvite,
    /// Sem certificado atestado ainda (subida, ou proxy inacessível).
    #[error("o servidor ainda está preparando a atestação do certificado")]
    AttestationPending,
    /// O proxy apresenta um certificado que não vale para o domínio configurado.
    #[error("o certificado do proxy não vale para o domínio configurado no servidor")]
    AttestationNameMismatch,
    /// A cabeça do log mudou: devolve a atual para o cliente refazer.
    #[error("a cabeça do log mudou")]
    HeadConflict(Option<omapasswd_proto::api::LogHead>),
    /// A entrada usa uma época encerrada: devolve a vigente.
    #[error("a época {0} já foi encerrada")]
    EpochConflict(u32),
    /// A conta exige a chave de segurança: devolve o desafio.
    #[error("a conta exige a chave de segurança")]
    SecondFactorRequired(omapasswd_proto::api::SecondFactorChallenge),
    #[error("erro interno")]
    Internal(String),
}

impl ApiError {
    fn parts(&self) -> (StatusCode, &'static str) {
        match self {
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            ApiError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            ApiError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            ApiError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            ApiError::TooManyRequests { .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            ApiError::PayloadTooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large"),
            ApiError::InvalidInvite => (StatusCode::FORBIDDEN, "invalid_invite"),
            ApiError::AttestationPending => {
                (StatusCode::SERVICE_UNAVAILABLE, omapasswd_proto::api::ERROR_ATTESTATION_PENDING)
            }
            ApiError::AttestationNameMismatch => {
                (StatusCode::SERVICE_UNAVAILABLE, omapasswd_proto::api::ERROR_ATTESTATION_NAME_MISMATCH)
            }
            ApiError::HeadConflict(_) => (StatusCode::CONFLICT, "head_conflict"),
            ApiError::EpochConflict(_) => (StatusCode::CONFLICT, "epoch_conflict"),
            ApiError::SecondFactorRequired(_) => (StatusCode::UNAUTHORIZED, "second_factor_required"),
            ApiError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.parts();
        if let ApiError::HeadConflict(head) = self {
            let body = omapasswd_proto::api::HeadConflict { error: code.to_owned(), head };
            return (status, Json(body)).into_response();
        }
        if let ApiError::EpochConflict(epoch) = self {
            let body = omapasswd_proto::api::EpochConflict { error: code.to_owned(), epoch };
            return (status, Json(body)).into_response();
        }
        if let ApiError::SecondFactorRequired(c) = self {
            let body = omapasswd_proto::api::SecondFactorRequired {
                error: code.to_owned(),
                challenge_id: c.challenge_id,
                options: c.options,
            };
            return (status, Json(body)).into_response();
        }
        if let ApiError::Internal(detail) = &self {
            // O detalhe vai para o log do servidor, nunca para o cliente.
            tracing::error!(%detail, "erro interno");
        }
        let message = match &self {
            ApiError::Internal(_) => "erro interno".to_owned(),
            other => other.to_string(),
        };
        let mut response = (status, Json(ErrorBody { error: code.to_owned(), message })).into_response();
        if let ApiError::TooManyRequests { retry_after_secs } = self
            && let Ok(v) = retry_after_secs.to_string().parse()
        {
            response.headers_mut().insert("retry-after", v);
        }
        response
    }
}

impl From<tokio_postgres::Error> for ApiError {
    fn from(e: tokio_postgres::Error) -> Self {
        ApiError::Internal(chain(&e))
    }
}

impl From<deadpool_postgres::PoolError> for ApiError {
    fn from(e: deadpool_postgres::PoolError) -> Self {
        ApiError::Internal(chain(&e))
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// O erro com todas as causas, separadas por `: `. O `Display` do
/// `tokio-postgres` mostra só o tipo ("error connecting to server", "db
/// error") e esconde a causa (o host que não resolveu, a conexão recusada, a
/// mensagem do PostgreSQL). Causas que o texto já contém não se repetem.
pub fn chain(e: &(dyn std::error::Error + 'static)) -> String {
    let mut out = e.to_string();
    let mut source = e.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !out.contains(&text) {
            out.push_str(": ");
            out.push_str(&text);
        }
        source = cause.source();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::chain;

    #[derive(Debug, thiserror::Error)]
    #[error("pool: {0}")]
    struct Outer(#[source] Middle);

    #[derive(Debug, thiserror::Error)]
    #[error("error connecting to server")]
    struct Middle(#[source] std::io::Error);

    #[test]
    fn chain_shows_hidden_causes_once() {
        let io = std::io::Error::other("failed to lookup address information");
        let e = Outer(Middle(io));
        assert_eq!(chain(&e), "pool: error connecting to server: failed to lookup address information");
    }
}
