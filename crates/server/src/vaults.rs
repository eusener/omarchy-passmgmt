//! Acesso a cofres: checagem de filiação e anexos.
//!
//! Um recurso de cofre de que a conta não é membro responde 404, como se não
//! existisse: o servidor não confirma nem a existência de cofres alheios.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use deadpool_postgres::GenericClient;

use crate::AppState;
use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};

/// Tamanho máximo de um anexo cifrado: 50 MiB de conteúdo mais o envelope e o
/// preenchimento até 256 bytes.
pub const MAX_ATTACHMENT_BODY: usize = 50 * 1024 * 1024 + 4096;

/// Permissão de um membro, do ponto de vista do servidor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    Read,
    Write,
    Manage,
}

impl Permission {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "read" => Some(Permission::Read),
            "write" => Some(Permission::Write),
            "manage" => Some(Permission::Manage),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Permission::Read => "read",
            Permission::Write => "write",
            Permission::Manage => "manage",
        }
    }
}

/// Exige que a conta seja membro do cofre com pelo menos `need`. Quem não é
/// membro recebe 404; quem é membro sem a permissão recebe 403.
pub async fn require(
    client: &impl GenericClient,
    vault_id: &str,
    account_id: &str,
    need: Permission,
) -> ApiResult<Permission> {
    let row = client
        .query_opt(
            "SELECT permission FROM vault_members WHERE vault_id = $1 AND account_id = $2",
            &[&vault_id, &account_id],
        )
        .await?
        .ok_or(ApiError::NotFound)?;
    let have = Permission::parse(row.get(0))
        .ok_or_else(|| ApiError::Internal("permissão desconhecida".into()))?;
    if have < need {
        return Err(ApiError::Forbidden);
    }
    Ok(have)
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `PUT /v1/vaults/{vault}/attachments/{attachment}`: corpo binário cifrado.
pub async fn put_attachment(
    State(state): State<AppState>,
    auth: Auth,
    Path((vault_id, attachment_id)): Path<(String, String)>,
    body: Bytes,
) -> ApiResult<StatusCode> {
    if !valid_id(&attachment_id) {
        return Err(ApiError::BadRequest("id de anexo inválido".into()));
    }
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Write).await?;
    let n = client
        .execute(
            "INSERT INTO attachments (attachment_id, vault_id, uploaded_by, data, size) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (attachment_id) DO NOTHING",
            &[&attachment_id, &vault_id, &auth.account_id, &body.as_ref(), &(body.len() as i64)],
        )
        .await?;
    if n == 0 {
        return Err(ApiError::Conflict("anexo já existe".into()));
    }
    Ok(StatusCode::CREATED)
}

/// `GET /v1/vaults/{vault}/attachments/{attachment}`
pub async fn get_attachment(
    State(state): State<AppState>,
    auth: Auth,
    Path((vault_id, attachment_id)): Path<(String, String)>,
) -> ApiResult<Vec<u8>> {
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Read).await?;
    let row = client
        .query_opt(
            "SELECT data FROM attachments WHERE attachment_id = $1 AND vault_id = $2",
            &[&attachment_id, &vault_id],
        )
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(row.get(0))
}

/// `DELETE /v1/vaults/{vault}/attachments/{attachment}`
pub async fn delete_attachment(
    State(state): State<AppState>,
    auth: Auth,
    Path((vault_id, attachment_id)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Write).await?;
    let n = client
        .execute(
            "DELETE FROM attachments WHERE attachment_id = $1 AND vault_id = $2",
            &[&attachment_id, &vault_id],
        )
        .await?;
    if n == 0 {
        Err(ApiError::NotFound)
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}
