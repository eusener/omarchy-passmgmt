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
    let have = Permission::parse(row.get(0)).ok_or_else(|| ApiError::Internal("permissão desconhecida".into()))?;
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
        .execute("DELETE FROM attachments WHERE attachment_id = $1 AND vault_id = $2", &[&attachment_id, &vault_id])
        .await?;
    if n == 0 { Err(ApiError::NotFound) } else { Ok(StatusCode::NO_CONTENT) }
}

// ---------------------------------------------------------------------------
// Cofres e logs
// ---------------------------------------------------------------------------

use axum::Json;
use axum::extract::Query;
use omapasswd_core::crypto::account::{AccountKeyRecord, AccountPublicKeys};
use omapasswd_core::vault::grants::VaultGrant;
use omapasswd_core::vault::itemlog::{ItemEntry, envelope_hash};
use omapasswd_core::vault::members::{MemberEntry, MemberOp};
use omapasswd_proto::api::{
    AppendMemberEntry, CreateVaultRequest, EncodedBytes, GrantList, ItemRecord, ItemRecords, LogHead, MemberChanges,
    MemberEntries, NewVault, PutGrant, VaultSummary,
};
use serde::Deserialize;

/// Cria um cofre a partir da entrada de criação e da entrega da época 0,
/// ambas assinadas pela conta. O servidor confere a assinatura contra a chave
/// pública da conta, para recusar lixo cedo; os clientes conferem de novo.
pub async fn create_vault(
    client: &impl GenericClient,
    account_id: &str,
    record: &AccountKeyRecord,
    vault: &NewVault,
) -> ApiResult<()> {
    if !valid_id(&vault.vault_id) {
        return Err(ApiError::BadRequest("id de cofre inválido".into()));
    }
    let genesis: MemberEntry =
        serde_json::from_slice(&vault.genesis).map_err(|_| ApiError::BadRequest("criação inválida".into()))?;
    let grant: VaultGrant =
        serde_json::from_slice(&vault.grant).map_err(|_| ApiError::BadRequest("entrega inválida".into()))?;
    let public = AccountPublicKeys::from_bytes(&record.public_keys)
        .map_err(|_| ApiError::BadRequest("chaves da conta".into()))?;
    let ok_genesis = genesis.vault_id == vault.vault_id
        && genesis.seq == 0
        && genesis.author == account_id
        && matches!(genesis.op, MemberOp::Create { .. })
        && omapasswd_core::vault::members::MemberLog::verify(std::slice::from_ref(&genesis), |id| {
            (id == account_id).then(|| public.sign.clone())
        })
        .is_ok();
    let ok_grant = grant.vault_id == vault.vault_id
        && grant.epoch == 0
        && grant.recipient == account_id
        && grant.granter == account_id;
    if !ok_genesis || !ok_grant {
        return Err(ApiError::BadRequest("criação ou entrega não conferem".into()));
    }
    let n = client
        .execute(
            "INSERT INTO vaults (vault_id, created_by) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            &[&vault.vault_id, &account_id],
        )
        .await?;
    if n != 1 {
        return Err(ApiError::Conflict("cofre já existe".into()));
    }
    client
        .execute(
            "INSERT INTO vault_members (vault_id, account_id, permission) VALUES ($1, $2, 'manage')",
            &[&vault.vault_id, &account_id],
        )
        .await?;
    client
        .execute(
            "INSERT INTO member_log (vault_id, seq, entry, hash) VALUES ($1, 0, $2, $3)",
            &[&vault.vault_id, &vault.genesis, &genesis.hash().to_vec()],
        )
        .await?;
    client
        .execute(
            "INSERT INTO vault_grants (vault_id, epoch, recipient, grant_data) VALUES ($1, 0, $2, $3)",
            &[&vault.vault_id, &account_id, &vault.grant],
        )
        .await?;
    Ok(())
}

async fn account_record(client: &impl GenericClient, account_id: &str) -> ApiResult<AccountKeyRecord> {
    let row = client.query_one("SELECT key_record FROM accounts WHERE account_id = $1", &[&account_id]).await?;
    serde_json::from_slice(&row.get::<_, Vec<u8>>(0)).map_err(|e| ApiError::Internal(e.to_string()))
}

/// `POST /v1/vaults`
pub async fn create(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<CreateVaultRequest>,
) -> ApiResult<StatusCode> {
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    let record = account_record(&tx, &auth.account_id).await?;
    create_vault(&tx, &auth.account_id, &record, &req.vault).await?;
    tx.commit().await?;
    Ok(StatusCode::CREATED)
}

async fn head(client: &impl GenericClient, table: &str, vault_id: &str) -> ApiResult<Option<LogHead>> {
    let sql = format!("SELECT seq, hash FROM {table} WHERE vault_id = $1 ORDER BY seq DESC LIMIT 1");
    Ok(client.query_opt(&sql, &[&vault_id]).await?.map(|r| LogHead { seq: r.get::<_, i64>(0) as u64, hash: r.get(1) }))
}

/// `GET /v1/vaults`
pub async fn list(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vec<VaultSummary>>> {
    let client = state.pool.get().await?;
    let rows = client
        .query(
            "SELECT vault_id, permission FROM vault_members WHERE account_id = $1 ORDER BY added_at",
            &[&auth.account_id],
        )
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let vault_id: String = r.get(0);
        let members =
            head(&client, "member_log", &vault_id).await?.ok_or_else(|| ApiError::Internal("cofre sem log".into()))?;
        let items = head(&client, "item_log", &vault_id).await?;
        out.push(VaultSummary { vault_id, permission: r.get(1), members, items });
    }
    Ok(Json(out))
}

/// `DELETE /v1/vaults/{vault}`
pub async fn delete(State(state): State<AppState>, auth: Auth, Path(vault_id): Path<String>) -> ApiResult<StatusCode> {
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Manage).await?;
    client.execute("DELETE FROM vaults WHERE vault_id = $1", &[&vault_id]).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Since {
    #[serde(default)]
    pub since: Option<u64>,
}

/// `GET /v1/vaults/{vault}/members?since=N`: entradas com sequência maior que N.
pub async fn member_entries(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
    Query(q): Query<Since>,
) -> ApiResult<Json<MemberEntries>> {
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Read).await?;
    let since = q.since.map(|s| s as i64).unwrap_or(-1);
    let rows = client
        .query("SELECT entry FROM member_log WHERE vault_id = $1 AND seq > $2 ORDER BY seq", &[&vault_id, &since])
        .await?;
    let h = head(&client, "member_log", &vault_id).await?;
    let server_head = signed_head(&state, &vault_id, "members", h);
    Ok(Json(MemberEntries { entries: rows.iter().map(|r| EncodedBytes(r.get(0))).collect(), server_head }))
}

/// `POST /v1/vaults/{vault}/members`: acrescenta uma entrada assinada.
/// O servidor aplica a permissão pela própria visão (para recusar escritas
/// indevidas cedo) e serializa pela cabeça; os clientes verificam tudo de novo.
pub async fn append_member(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
    Json(body): Json<AppendMemberEntry>,
) -> ApiResult<StatusCode> {
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    lock_vault(&tx, &vault_id).await?;
    let seq = apply_member_entry(&tx, &vault_id, &auth.account_id, &body.entry).await?;
    tx.commit().await?;
    crate::events::notify(&state, &vault_id, "members", seq);
    Ok(StatusCode::CREATED)
}

/// `POST /v1/vaults/{vault}/changes`: várias entradas do log de membros e as
/// entregas que dependem delas, numa transação só. Remover um membro e
/// rotacionar a época, por exemplo, entram juntos ou não entram.
pub async fn apply_changes(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
    Json(body): Json<MemberChanges>,
) -> ApiResult<StatusCode> {
    if body.entries.len() > 64 || body.grants.len() > 256 {
        return Err(ApiError::BadRequest("mudanças demais de uma vez".into()));
    }
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    lock_vault(&tx, &vault_id).await?;
    let mut last = None;
    for e in &body.entries {
        last = Some(apply_member_entry(&tx, &vault_id, &auth.account_id, &e.0).await?);
    }
    for g in &body.grants {
        insert_grant(&tx, &vault_id, &auth.account_id, &g.0).await?;
    }
    tx.commit().await?;
    if let Some(seq) = last {
        crate::events::notify(&state, &vault_id, "members", seq);
    }
    Ok(StatusCode::CREATED)
}

/// Trava o cofre para serializar escritas concorrentes nos logs.
async fn lock_vault(client: &impl GenericClient, vault_id: &str) -> ApiResult<()> {
    client.query_opt("SELECT 1 FROM vaults WHERE vault_id = $1 FOR UPDATE", &[&vault_id]).await?;
    Ok(())
}

/// Confere e grava uma entrada do log de membros; devolve a sequência dela.
async fn apply_member_entry(tx: &impl GenericClient, vault_id: &str, account_id: &str, bytes: &[u8]) -> ApiResult<u64> {
    let entry: MemberEntry =
        serde_json::from_slice(bytes).map_err(|_| ApiError::BadRequest("entrada inválida".into()))?;
    if entry.vault_id != vault_id || entry.author != account_id {
        return Err(ApiError::BadRequest("entrada de outro cofre ou autor".into()));
    }
    let need = match entry.op {
        MemberOp::PromoteOnOrphan { .. } => Permission::Write,
        // Qualquer membro troca as próprias chaves.
        MemberOp::ChangeKeys { .. } => Permission::Read,
        _ => Permission::Manage,
    };
    require(tx, vault_id, account_id, need).await?;
    let current = head(tx, "member_log", vault_id).await?;
    let expected_seq = current.as_ref().map(|h| h.seq + 1).unwrap_or(0);
    let expected_prev = current.as_ref().map(|h| h.hash.clone()).unwrap_or_else(|| vec![0; 32]);
    if entry.seq != expected_seq || entry.prev_hash.as_slice() != expected_prev.as_slice() {
        return Err(ApiError::HeadConflict(current));
    }
    // A mudança vale a partir da cabeça do log de itens que o autor declarou.
    // Se outra escrita de item entrou nesse meio tempo, ela ficaria do lado
    // errado da mudança (um ex-membro escrevendo depois da remoção, ou um item
    // na época antiga depois da rotação) e os clientes a rejeitariam.
    let items_head = head(tx, "item_log", vault_id).await?.map(|h| h.seq).unwrap_or(0);
    if entry.item_head_seq != items_head {
        return Err(ApiError::Conflict("o log de itens mudou; sincronize e tente de novo".into()));
    }
    tx.execute(
        "INSERT INTO member_log (vault_id, seq, entry, hash) VALUES ($1, $2, $3, $4)",
        &[&vault_id, &(entry.seq as i64), &bytes, &entry.hash().to_vec()],
    )
    .await?;
    match &entry.op {
        MemberOp::AddMember { account_id, permission, .. } => {
            let exists = tx.query_opt("SELECT 1 FROM accounts WHERE account_id = $1", &[account_id]).await?.is_some();
            if !exists {
                return Err(ApiError::BadRequest("a conta não existe".into()));
            }
            tx.execute(
                "INSERT INTO vault_members (vault_id, account_id, permission) VALUES ($1, $2, $3)",
                &[&vault_id, account_id, &permission_str(*permission)],
            )
            .await?;
        }
        MemberOp::RemoveMember { account_id } => {
            tx.execute("DELETE FROM vault_members WHERE vault_id = $1 AND account_id = $2", &[&vault_id, account_id])
                .await?;
            // As entregas antigas não servem mais a ele; a época nova não terá entrega.
            tx.execute("DELETE FROM vault_grants WHERE vault_id = $1 AND recipient = $2", &[&vault_id, account_id])
                .await?;
        }
        MemberOp::SetPermission { account_id, permission } => {
            tx.execute(
                "UPDATE vault_members SET permission = $3 WHERE vault_id = $1 AND account_id = $2",
                &[&vault_id, account_id, &permission_str(*permission)],
            )
            .await?;
        }
        MemberOp::PromoteOnOrphan { .. } => {
            let managers = tx
                .query_one(
                    "SELECT count(*) FROM vault_members WHERE vault_id = $1 AND permission = 'manage'",
                    &[&vault_id],
                )
                .await?
                .get::<_, i64>(0);
            if managers > 0 {
                return Err(ApiError::Forbidden);
            }
            tx.execute(
                "UPDATE vault_members SET permission = 'manage' WHERE vault_id = $1 AND account_id = $2",
                &[&vault_id, &account_id],
            )
            .await?;
        }
        MemberOp::RotateEpoch { epoch, .. } => {
            let n = tx
                .execute(
                    "UPDATE vaults SET epoch = $2 WHERE vault_id = $1 AND epoch = $2 - 1",
                    &[&vault_id, &(*epoch as i32)],
                )
                .await?;
            if n != 1 {
                return Err(ApiError::BadRequest("época fora de ordem".into()));
            }
        }
        MemberOp::Rename { .. } | MemberOp::ChangeKeys { .. } => {}
        MemberOp::Create { .. } => return Err(ApiError::BadRequest("criação repetida".into())),
    }
    Ok(entry.seq)
}

/// Cabeça atual assinada com a chave de identidade (cofre sem itens: seq 0, hash zero).
fn signed_head(state: &AppState, vault_id: &str, log: &str, h: Option<LogHead>) -> Option<EncodedBytes> {
    let (seq, hash) = h.map(|h| (h.seq, h.hash)).unwrap_or((0, vec![0; 32]));
    state
        .identity
        .sign_head(vault_id, log, seq, &hash)
        .map(|sh| EncodedBytes(serde_json::to_vec(&sh).expect("serializa")))
}

fn permission_str(p: omapasswd_core::vault::members::Permission) -> &'static str {
    use omapasswd_core::vault::members::Permission as P;
    match p {
        P::Read => "read",
        P::Write => "write",
        P::Manage => "manage",
    }
}

/// `GET /v1/vaults/{vault}/grants`: entregas destinadas à conta autenticada.
pub async fn grants(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
) -> ApiResult<Json<GrantList>> {
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Read).await?;
    let rows = client
        .query(
            "SELECT grant_data FROM vault_grants WHERE vault_id = $1 AND recipient = $2 ORDER BY epoch",
            &[&vault_id, &auth.account_id],
        )
        .await?;
    Ok(Json(GrantList { grants: rows.iter().map(|r| EncodedBytes(r.get(0))).collect() }))
}

/// `PUT /v1/vaults/{vault}/grants`
pub async fn put_grant(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
    Json(body): Json<PutGrant>,
) -> ApiResult<StatusCode> {
    let client = state.pool.get().await?;
    insert_grant(&client, &vault_id, &auth.account_id, &body.grant).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Grava uma entrega, só de um gerente, para um membro atual e na época
/// vigente: entregar a época antiga a um ex-membro, ou a quem não está no log,
/// não tem uso legítimo.
async fn insert_grant(client: &impl GenericClient, vault_id: &str, account_id: &str, bytes: &[u8]) -> ApiResult<()> {
    let grant: VaultGrant =
        serde_json::from_slice(bytes).map_err(|_| ApiError::BadRequest("entrega inválida".into()))?;
    if grant.vault_id != vault_id || grant.granter != account_id {
        return Err(ApiError::BadRequest("entrega de outro cofre ou concedente".into()));
    }
    require(client, vault_id, account_id, Permission::Manage).await?;
    let ok = client
        .query_opt(
            "SELECT 1 FROM vaults v JOIN vault_members m ON m.vault_id = v.vault_id
             WHERE v.vault_id = $1 AND m.account_id = $2 AND v.epoch = $3",
            &[&vault_id, &grant.recipient, &(grant.epoch as i32)],
        )
        .await?
        .is_some();
    if !ok {
        return Err(ApiError::BadRequest("entrega para quem não é membro ou para época encerrada".into()));
    }
    client
        .execute(
            "INSERT INTO vault_grants (vault_id, epoch, recipient, grant_data) VALUES ($1, $2, $3, $4)
             ON CONFLICT (vault_id, epoch, recipient) DO UPDATE SET grant_data = excluded.grant_data",
            &[&vault_id, &(grant.epoch as i32), &grant.recipient, &bytes],
        )
        .await?;
    Ok(())
}

/// `GET /v1/vaults/{vault}/items?since=N`
pub async fn item_records(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
    Query(q): Query<Since>,
) -> ApiResult<Json<ItemRecords>> {
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Read).await?;
    let since = q.since.map(|s| s as i64).unwrap_or(-1);
    let rows = client
        .query(
            "SELECT entry, envelope FROM item_log WHERE vault_id = $1 AND seq > $2 ORDER BY seq",
            &[&vault_id, &since],
        )
        .await?;
    let h = head(&client, "item_log", &vault_id).await?;
    let server_head = signed_head(&state, &vault_id, "items", h);
    Ok(Json(ItemRecords {
        records: rows.iter().map(|r| ItemRecord { entry: r.get(0), envelope: r.get(1) }).collect(),
        server_head,
    }))
}

/// `POST /v1/vaults/{vault}/items`: aceita só `seq = cabeça + 1` com o
/// `prev_hash` da cabeça; senão responde 409 com a cabeça atual.
pub async fn append_item(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
    Json(body): Json<ItemRecord>,
) -> ApiResult<(StatusCode, Json<omapasswd_proto::api::AppendResponse>)> {
    let entry: ItemEntry =
        serde_json::from_slice(&body.entry).map_err(|_| ApiError::BadRequest("entrada inválida".into()))?;
    if entry.vault_id != vault_id || entry.author != auth.account_id {
        return Err(ApiError::BadRequest("entrada de outro cofre ou autor".into()));
    }
    if entry.envelope_hash != envelope_hash(&body.envelope) {
        return Err(ApiError::BadRequest("o envelope não corresponde à entrada".into()));
    }
    if body.envelope.len() > 1024 * 1024 {
        return Err(ApiError::PayloadTooLarge);
    }
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    let epoch = tx.query_opt("SELECT epoch FROM vaults WHERE vault_id = $1 FOR UPDATE", &[&vault_id]).await?;
    require(&tx, &vault_id, &auth.account_id, Permission::Write).await?;
    let epoch = epoch.ok_or(ApiError::NotFound)?.get::<_, i32>(0) as u32;
    if entry.epoch != epoch {
        return Err(ApiError::EpochConflict(epoch));
    }
    let current = head(&tx, "item_log", &vault_id).await?;
    let expected_seq = current.as_ref().map(|h| h.seq + 1).unwrap_or(1);
    let expected_prev = current.as_ref().map(|h| h.hash.clone()).unwrap_or_else(|| vec![0; 32]);
    if entry.seq != expected_seq || entry.prev_hash.as_slice() != expected_prev.as_slice() {
        return Err(ApiError::HeadConflict(current));
    }
    tx.execute(
        "INSERT INTO item_log (vault_id, seq, item_id, rev, epoch, author, entry, envelope, deleted, conflict, hash)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        &[
            &vault_id,
            &(entry.seq as i64),
            &entry.item_id,
            &(entry.rev as i64),
            &(entry.epoch as i32),
            &entry.author,
            &body.entry,
            &body.envelope,
            &entry.deleted,
            &entry.conflict,
            &entry.hash().to_vec(),
        ],
    )
    .await?;
    tx.commit().await?;
    crate::events::notify(&state, &vault_id, "items", entry.seq);
    let server_head =
        signed_head(&state, &vault_id, "items", Some(LogHead { seq: entry.seq, hash: entry.hash().to_vec() }));
    Ok((StatusCode::CREATED, Json(omapasswd_proto::api::AppendResponse { server_head })))
}

// ---------------------------------------------------------------------------
// Checkpoints e limpeza
// ---------------------------------------------------------------------------

use omapasswd_core::vault::checkpoint::Checkpoint;
use omapasswd_proto::api::CheckpointBody;

/// `POST /v1/vaults/{vault}/checkpoints`
pub async fn put_checkpoint(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
    Json(body): Json<CheckpointBody>,
) -> ApiResult<StatusCode> {
    let cp: Checkpoint =
        serde_json::from_slice(&body.checkpoint).map_err(|_| ApiError::BadRequest("checkpoint inválido".into()))?;
    if cp.vault_id != vault_id || cp.author != auth.account_id {
        return Err(ApiError::BadRequest("checkpoint de outro cofre ou autor".into()));
    }
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Write).await?;
    let at = client
        .query_opt("SELECT hash FROM item_log WHERE vault_id = $1 AND seq = $2", &[&vault_id, &(cp.seq as i64)])
        .await?
        .ok_or_else(|| ApiError::BadRequest("checkpoint aponta para uma entrada inexistente".into()))?;
    if at.get::<_, Vec<u8>>(0) != cp.head_hash.to_vec() {
        return Err(ApiError::BadRequest("a cabeça do checkpoint não confere com o log".into()));
    }
    client
        .execute(
            "INSERT INTO checkpoints (vault_id, seq, checkpoint) VALUES ($1, $2, $3) ON CONFLICT (vault_id, seq) DO NOTHING",
            &[&vault_id, &(cp.seq as i64), &body.checkpoint],
        )
        .await?;
    Ok(StatusCode::CREATED)
}

/// `GET /v1/vaults/{vault}/checkpoint`: o mais recente.
pub async fn latest_checkpoint(
    State(state): State<AppState>,
    auth: Auth,
    Path(vault_id): Path<String>,
) -> ApiResult<Json<CheckpointBody>> {
    let client = state.pool.get().await?;
    require(&client, &vault_id, &auth.account_id, Permission::Read).await?;
    let row = client
        .query_opt("SELECT checkpoint FROM checkpoints WHERE vault_id = $1 ORDER BY seq DESC LIMIT 1", &[&vault_id])
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(CheckpointBody { checkpoint: row.get(0) }))
}

/// Política de limpeza do log de itens.
#[derive(Debug, Clone, Copy)]
pub struct PrunePolicy {
    /// Revisões mantidas por item.
    pub keep_revisions: i64,
    /// Revisões perdedoras de conflito ficam pelo menos isto (ms).
    pub keep_conflicts_ms: i64,
    /// Itens apagados somem depois disto (ms).
    pub trash_ms: i64,
}

impl Default for PrunePolicy {
    fn default() -> Self {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        Self { keep_revisions: 50, keep_conflicts_ms: 90 * DAY, trash_ms: 30 * DAY }
    }
}

/// Limpeza diária: só antes do checkpoint mais recente de cada cofre, nunca
/// uma entrada citada por ele, nunca o log de membros. Devolve quantas
/// entradas apagou.
pub async fn prune(pool: &deadpool_postgres::Pool, now_ms: i64, policy: PrunePolicy) -> ApiResult<u64> {
    let client = pool.get().await?;
    let latest = client
        .query(
            "SELECT DISTINCT ON (vault_id) vault_id, seq, checkpoint FROM checkpoints ORDER BY vault_id, seq DESC",
            &[],
        )
        .await?;
    let mut removed = 0;
    for row in latest {
        let vault_id: String = row.get(0);
        let cp_seq: i64 = row.get(1);
        let Ok(cp) = serde_json::from_slice::<Checkpoint>(&row.get::<_, Vec<u8>>(2)) else {
            continue;
        };
        let keep: Vec<i64> = cp.items.iter().filter(|i| !i.deleted).map(|i| i.seq as i64).collect();
        let now = now_ms as f64 / 1000.0;
        // Itens cuja última entrada é uma remoção antiga saem inteiros.
        removed += client
            .execute(
                "DELETE FROM item_log l WHERE l.vault_id = $1 AND l.seq <= $2 AND l.item_id IN (
                    SELECT item_id FROM (
                        SELECT DISTINCT ON (item_id) item_id, deleted, created_at FROM item_log
                        WHERE vault_id = $1 ORDER BY item_id, seq DESC
                    ) last WHERE last.deleted AND last.created_at < to_timestamp($3) - make_interval(secs => $4)
                )",
                &[&vault_id, &cp_seq, &now, &(policy.trash_ms as f64 / 1000.0)],
            )
            .await?;
        // Revisões além das N mais recentes, exceto conflitos recentes e as citadas.
        removed += client
            .execute(
                "DELETE FROM item_log WHERE vault_id = $1 AND seq IN (
                    SELECT seq FROM (
                        SELECT seq, conflict, created_at,
                               ROW_NUMBER() OVER (PARTITION BY item_id ORDER BY seq DESC) AS n
                        FROM item_log WHERE vault_id = $1
                    ) r
                    WHERE r.seq <= $2 AND r.n > $3 AND r.seq <> ALL($4)
                      AND NOT (r.conflict AND r.created_at >= to_timestamp($5) - make_interval(secs => $6))
                )",
                &[&vault_id, &cp_seq, &policy.keep_revisions, &keep, &now, &(policy.keep_conflicts_ms as f64 / 1000.0)],
            )
            .await?;
    }
    Ok(removed)
}
