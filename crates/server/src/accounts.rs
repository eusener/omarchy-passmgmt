//! Cadastro, pré-login, login, sessões e dispositivos.

use axum::Json;
use axum::extract::{Path, State};
use omapasswd_core::crypto::account::{AccountKeyRecord, AccountPublicKeys};
use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_proto::api::{
    AccountLookup, AccountLookupResponse, AccountPublic, AccountResponse, DeviceCertificateBody, DeviceSummary,
    EncodedBytes, KdfParamsDto, KeyChangeRequest, KeyRecordUpdate, LoginRequest, PreloginRequest, PreloginResponse,
    RegisterRequest, RevocationList, RevokeDeviceRequest, SecondFactorInfo, SessionResponse,
};

use crate::AppState;
use crate::auth::{self, Auth, SESSION_TTL_SECS, sha256};
use crate::error::{ApiError, ApiResult};
use crate::invites;
use crate::ratelimit::{self, ClientIp};

/// E-mails são comparados sem caixa e sem espaços nas pontas.
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && email.len() <= 254
        && !email.contains(char::is_whitespace)
}

fn params_from(dto: &KdfParamsDto) -> KdfParams {
    KdfParams { memory_kib: dto.memory_kib, iterations: dto.iterations, parallelism: dto.parallelism }
}

/// Chave HMAC do servidor, criada na primeira vez que é pedida.
async fn server_secret(client: &impl deadpool_postgres::GenericClient, name: &str) -> ApiResult<Vec<u8>> {
    let fresh = auth::random::<32>()?.to_vec();
    client
        .execute("INSERT INTO server_meta (key, value) VALUES ($1, $2) ON CONFLICT (key) DO NOTHING", &[&name, &fresh])
        .await?;
    Ok(client.query_one("SELECT value FROM server_meta WHERE key = $1", &[&name]).await?.get(0))
}

/// `POST /v1/accounts`
pub async fn register(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<RegisterRequest>,
) -> ApiResult<Json<SessionResponse>> {
    state.limiter.hit(&format!("anon:{ip}"), ratelimit::ANONYMOUS)?;
    let email = normalize_email(&req.email);
    if !valid_email(&email) {
        return Err(ApiError::BadRequest("e-mail inválido".into()));
    }
    if req.account_id.len() != 32 || !req.account_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ApiError::BadRequest("account_id deve ter 32 dígitos hexadecimais".into()));
    }
    params_from(&req.kdf_params)
        .check()
        .map_err(|_| ApiError::BadRequest("parâmetros de derivação fora do permitido".into()))?;
    if req.kdf_salt.len() != 16 || req.auth_secret.len() != 32 {
        return Err(ApiError::BadRequest("salt ou auth_secret com tamanho errado".into()));
    }
    let record: AccountKeyRecord =
        serde_json::from_slice(&req.key_record).map_err(|_| ApiError::BadRequest("key_record inválido".into()))?;
    if record.account_id != req.account_id {
        return Err(ApiError::BadRequest("key_record de outra conta".into()));
    }
    let verifier = auth::make_verifier(&req.auth_secret)?;

    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    invites::consume(&tx, &req.invite, &req.account_id).await?;
    let p = &req.kdf_params;
    let inserted = tx
        .execute(
            "INSERT INTO accounts (account_id, email, kdf_salt, kdf_memory_kib, kdf_iterations, kdf_parallelism, auth_verifier, key_record)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
            &[
                &req.account_id,
                &email,
                &req.kdf_salt,
                &(p.memory_kib as i32),
                &(p.iterations as i32),
                &(p.parallelism as i32),
                &verifier,
                &req.key_record,
            ],
        )
        .await?;
    if inserted != 1 {
        return Err(ApiError::Conflict("já existe uma conta com esse e-mail ou id".into()));
    }
    crate::vaults::create_vault(&tx, &req.account_id, &record, &req.personal_vault).await?;
    let device_id = add_device(&tx, &req.account_id, &req.device.name, &req.device.kind).await?;
    let token = auth::create_session(&tx, &req.account_id, &device_id).await?;
    tx.commit().await?;
    tracing::info!(account = %req.account_id, "conta criada");
    Ok(Json(SessionResponse {
        account_id: req.account_id,
        device_id,
        session_token: token,
        expires_in: SESSION_TTL_SECS,
    }))
}

async fn add_device(
    client: &impl deadpool_postgres::GenericClient,
    account_id: &str,
    name: &str,
    kind: &str,
) -> ApiResult<String> {
    if name.is_empty() || name.len() > 100 || !["desktop", "cli", "mobile", "browser"].contains(&kind) {
        return Err(ApiError::BadRequest("dispositivo inválido".into()));
    }
    let device_id = auth::new_id()?;
    client
        .execute(
            "INSERT INTO devices (device_id, account_id, name, kind) VALUES ($1, $2, $3, $4)",
            &[&device_id, &account_id, &name, &kind],
        )
        .await?;
    Ok(device_id)
}

/// `POST /v1/prelogin`: salt e parâmetros para derivar as chaves. Para um
/// e-mail sem conta devolve dados estáveis, derivados de um segredo do
/// servidor, no mesmo formato.
pub async fn prelogin(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<PreloginRequest>,
) -> ApiResult<Json<PreloginResponse>> {
    state.limiter.hit(&format!("anon:{ip}"), ratelimit::ANONYMOUS)?;
    let email = normalize_email(&req.email);
    let client = state.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT account_id, kdf_salt, kdf_memory_kib, kdf_iterations, kdf_parallelism FROM accounts WHERE email = $1",
            &[&email],
        )
        .await?;
    let response = match row {
        Some(r) => PreloginResponse {
            account_id: r.get(0),
            kdf_salt: r.get(1),
            kdf_params: KdfParamsDto {
                memory_kib: r.get::<_, i32>(2) as u32,
                iterations: r.get::<_, i32>(3) as u32,
                parallelism: r.get::<_, i32>(4) as u32,
            },
        },
        None => {
            let key = server_secret(&client, "prelogin-hmac").await?;
            let salt = auth::hmac(&key, &[b"salt", email.as_bytes()]);
            let id = auth::hmac(&key, &[b"account-id", email.as_bytes()]);
            let d = KdfParams::DEFAULT;
            PreloginResponse {
                account_id: hex::encode(&id[..16]),
                kdf_salt: salt[..16].to_vec(),
                kdf_params: KdfParamsDto {
                    memory_kib: d.memory_kib,
                    iterations: d.iterations,
                    parallelism: d.parallelism,
                },
            }
        }
    };
    Ok(Json(response))
}

/// `POST /v1/login`. E-mail inexistente e segredo errado produzem a mesma
/// resposta, no mesmo tempo.
pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: axum::http::HeaderMap,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<SessionResponse>> {
    let ip_key = format!("login:{ip}");
    state.limiter.check(&ip_key)?;
    let email = normalize_email(&req.email);
    let mut client = state.pool.get().await?;
    let row = client
        .query_opt(
            "SELECT account_id, auth_verifier, disabled_at IS NOT NULL, failed_logins, require_webauthn
             FROM accounts WHERE email = $1",
            &[&email],
        )
        .await?;
    let Some(row) = row else {
        auth::burn_verification_time(&req.auth_secret);
        state.limiter.hit(&ip_key, ratelimit::LOGIN_FAILURES)?;
        return Err(ApiError::Unauthorized);
    };
    let account_id: String = row.get(0);
    let verifier: String = row.get(1);
    let disabled: bool = row.get(2);
    let failures: i32 = row.get(3);
    // Atraso, nunca bloqueio, por conta.
    tokio::time::sleep(ratelimit::account_delay(failures)).await;
    if !auth::check_verifier(&verifier, &req.auth_secret) || disabled {
        client
            .execute(
                "UPDATE accounts SET failed_logins = failed_logins + 1, last_failed_at = now() WHERE account_id = $1",
                &[&account_id],
            )
            .await?;
        state.limiter.hit(&ip_key, ratelimit::LOGIN_FAILURES)?;
        return Err(ApiError::Unauthorized);
    }
    // Senha e Secret Key certas; a conta pode exigir também a chave de segurança.
    if row.get::<_, bool>(4) {
        let answered = req.second_factor.is_some();
        match crate::second_factor::check_login(&state, &headers, &client, &account_id, req.second_factor).await {
            Ok(()) => {}
            Err(ApiError::Unauthorized) if answered => {
                client
                    .execute(
                        "UPDATE accounts SET failed_logins = failed_logins + 1, last_failed_at = now() WHERE account_id = $1",
                        &[&account_id],
                    )
                    .await?;
                state.limiter.hit(&ip_key, ratelimit::LOGIN_FAILURES)?;
                return Err(ApiError::Unauthorized);
            }
            Err(e) => return Err(e),
        }
    }
    let tx = client.transaction().await?;
    tx.execute("UPDATE accounts SET failed_logins = 0 WHERE account_id = $1", &[&account_id]).await?;
    let device_id = add_device(&tx, &account_id, &req.device.name, &req.device.kind).await?;
    let token = auth::create_session(&tx, &account_id, &device_id).await?;
    tx.commit().await?;
    Ok(Json(SessionResponse { account_id, device_id, session_token: token, expires_in: SESSION_TTL_SECS }))
}

/// `POST /v1/session/refresh`: troca o token por um novo e invalida o antigo.
pub async fn refresh(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<SessionResponse>> {
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    tx.execute("DELETE FROM sessions WHERE token_hash = $1", &[&auth.token_hash]).await?;
    let token = auth::create_session(&tx, &auth.account_id, &auth.device_id).await?;
    tx.commit().await?;
    Ok(Json(SessionResponse {
        account_id: auth.account_id,
        device_id: auth.device_id,
        session_token: token,
        expires_in: SESSION_TTL_SECS,
    }))
}

/// `POST /v1/session/logout`
pub async fn logout(State(state): State<AppState>, auth: Auth) -> ApiResult<()> {
    let client = state.pool.get().await?;
    client.execute("DELETE FROM sessions WHERE token_hash = $1", &[&auth.token_hash]).await?;
    Ok(())
}

/// `GET /v1/account`
pub async fn me(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<AccountResponse>> {
    let client = state.pool.get().await?;
    let r = client
        .query_one(
            "SELECT email, key_record, identity_generation, key_record_signature, require_webauthn
             FROM accounts WHERE account_id = $1",
            &[&auth.account_id],
        )
        .await?;
    let factors = client
        .query(
            "SELECT credential_id, name, (extract(epoch FROM created_at) * 1000)::bigint
             FROM webauthn_credentials WHERE account_id = $1 ORDER BY created_at",
            &[&auth.account_id],
        )
        .await?;
    Ok(Json(AccountResponse {
        account_id: auth.account_id,
        email: r.get(0),
        key_record: r.get(1),
        identity_generation: r.get::<_, i32>(2) as u32,
        key_record_signature: r.get(3),
        require_second_factor: r.get(4),
        second_factors: factors
            .iter()
            .map(|f| SecondFactorInfo { credential_id: f.get(0), name: f.get(1), created_at: f.get(2) })
            .collect(),
    }))
}

/// `POST /v1/account/key-record`: um dispositivo acrescentou ou removeu um
/// método de desbloqueio. O registro novo tem de manter as chaves públicas e
/// a derivação da senha, não pode voltar a uma geração anterior da chave de
/// conta e vem assinado pela conta, para os outros dispositivos conferirem.
pub async fn update_key_record(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<KeyRecordUpdate>,
) -> ApiResult<()> {
    let next: AccountKeyRecord =
        serde_json::from_slice(&req.key_record).map_err(|_| ApiError::BadRequest("key_record inválido".into()))?;
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    let row =
        tx.query_one("SELECT key_record FROM accounts WHERE account_id = $1 FOR UPDATE", &[&auth.account_id]).await?;
    let current: AccountKeyRecord =
        serde_json::from_slice(&row.get::<_, Vec<u8>>(0)).map_err(|e| ApiError::Internal(e.to_string()))?;
    if next.account_id != current.account_id
        || next.public_keys != current.public_keys
        || next.kdf_salt != current.kdf_salt
        || next.kdf_params != current.kdf_params
    {
        return Err(ApiError::BadRequest("o registro muda o que não pode mudar".into()));
    }
    if next.account_key_generation < current.account_key_generation {
        return Err(ApiError::Conflict("o registro é de uma geração anterior".into()));
    }
    let keys = AccountPublicKeys::from_bytes(&current.public_keys).map_err(|e| ApiError::Internal(e.to_string()))?;
    omapasswd_core::crypto::account::verify_key_record(&req.key_record, &req.signature, &keys.sign)
        .map_err(|_| ApiError::BadRequest("assinatura do registro inválida".into()))?;
    tx.execute(
        "UPDATE accounts SET key_record = $2, key_record_signature = $3 WHERE account_id = $1",
        &[&auth.account_id, &req.key_record, &req.signature],
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// `POST /v1/accounts/lookup`: chaves públicas por e-mail ou id. Contas
/// apagadas não aparecem: para quem verifica um cofre, isso quer dizer que o
/// gerente foi apagado. Por e-mail, contas desativadas também ficam de fora,
/// para não receberem compartilhamentos; por id elas aparecem, porque uma
/// conta desativada pode voltar e não deixa o cofre órfão.
pub async fn lookup(
    State(state): State<AppState>,
    _auth: Auth,
    Json(req): Json<AccountLookup>,
) -> ApiResult<Json<AccountLookupResponse>> {
    if req.emails.len() + req.account_ids.len() > 200 {
        return Err(ApiError::BadRequest("contas demais numa consulta".into()));
    }
    let emails: Vec<String> = req.emails.iter().map(|e| normalize_email(e)).collect();
    let client = state.pool.get().await?;
    let rows = client
        .query(
            "SELECT account_id, email, key_record FROM accounts
             WHERE (disabled_at IS NULL AND email = ANY($1)) OR account_id = ANY($2)
             ORDER BY email",
            &[&emails, &req.account_ids],
        )
        .await?;
    let mut accounts = Vec::with_capacity(rows.len());
    for r in rows {
        let record: AccountKeyRecord =
            serde_json::from_slice(&r.get::<_, Vec<u8>>(2)).map_err(|e| ApiError::Internal(e.to_string()))?;
        let account_id: String = r.get(0);
        let changes = client
            .query("SELECT statement FROM key_changes WHERE account_id = $1 ORDER BY generation", &[&account_id])
            .await?;
        accounts.push(AccountPublic {
            account_id,
            email: r.get(1),
            public_keys: record.public_keys,
            key_changes: changes.iter().map(|c| EncodedBytes(c.get(0))).collect(),
        });
    }
    Ok(Json(AccountLookupResponse { accounts }))
}

/// `POST /v1/account/key-change`: troca tudo o que a conta tem de secreto.
/// A declaração precisa conferir com as chaves públicas guardadas (assinatura
/// da chave antiga) e com o registro novo (assinatura da chave nova). As
/// outras sessões da conta caem; os outros dispositivos refazem o primeiro
/// acesso com o novo Emergency Kit.
pub async fn change_keys(
    State(state): State<AppState>,
    auth: Auth,
    Json(req): Json<KeyChangeRequest>,
) -> ApiResult<axum::http::StatusCode> {
    use omapasswd_core::crypto::recovery::KeyChangeStatement;
    params_from(&req.kdf_params)
        .check()
        .map_err(|_| ApiError::BadRequest("parâmetros de derivação fora do permitido".into()))?;
    if req.kdf_salt.len() != 16 || req.auth_secret.len() != 32 {
        return Err(ApiError::BadRequest("salt ou auth_secret com tamanho errado".into()));
    }
    let statement = KeyChangeStatement::from_bytes(&req.statement)
        .map_err(|_| ApiError::BadRequest("declaração inválida".into()))?;
    let record: AccountKeyRecord =
        serde_json::from_slice(&req.key_record).map_err(|_| ApiError::BadRequest("key_record inválido".into()))?;
    if statement.account_id != auth.account_id || record.account_id != auth.account_id {
        return Err(ApiError::BadRequest("declaração ou registro de outra conta".into()));
    }
    if record.public_keys != statement.new_public {
        return Err(ApiError::BadRequest("o registro não traz as chaves da declaração".into()));
    }
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    let row = tx
        .query_one(
            "SELECT key_record, identity_generation FROM accounts WHERE account_id = $1 FOR UPDATE",
            &[&auth.account_id],
        )
        .await?;
    let current: AccountKeyRecord =
        serde_json::from_slice(&row.get::<_, Vec<u8>>(0)).map_err(|e| ApiError::Internal(e.to_string()))?;
    let generation = row.get::<_, i32>(1) as u32;
    let known = AccountPublicKeys::from_bytes(&current.public_keys).map_err(|e| ApiError::Internal(e.to_string()))?;
    if statement.new_generation != generation + 1 || statement.verify(&known).is_err() {
        return Err(ApiError::BadRequest("a declaração não confere com as chaves atuais".into()));
    }
    let verifier = auth::make_verifier(&req.auth_secret)?;
    let p = &req.kdf_params;
    tx.execute(
        "UPDATE accounts SET kdf_salt = $2, kdf_memory_kib = $3, kdf_iterations = $4, kdf_parallelism = $5,
                auth_verifier = $6, key_record = $7, identity_generation = $8, failed_logins = 0,
                key_record_signature = NULL
         WHERE account_id = $1",
        &[
            &auth.account_id,
            &req.kdf_salt,
            &(p.memory_kib as i32),
            &(p.iterations as i32),
            &(p.parallelism as i32),
            &verifier,
            &req.key_record,
            &(statement.new_generation as i32),
        ],
    )
    .await?;
    tx.execute(
        "INSERT INTO key_changes (account_id, generation, statement) VALUES ($1, $2, $3)",
        &[&auth.account_id, &(statement.new_generation as i32), &req.statement],
    )
    .await?;
    tx.execute("DELETE FROM sessions WHERE account_id = $1 AND device_id <> $2", &[&auth.account_id, &auth.device_id])
        .await?;
    tx.commit().await?;
    tracing::info!(account = %auth.account_id, generation = statement.new_generation, "chaves da conta trocadas");
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// `GET /v1/devices`
pub async fn devices(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Vec<DeviceSummary>>> {
    let client = state.pool.get().await?;
    let rows = client
        .query(
            "SELECT device_id, name, kind,
                    (extract(epoch FROM created_at) * 1000)::bigint,
                    (extract(epoch FROM last_seen_at) * 1000)::bigint,
                    certificate
             FROM devices WHERE account_id = $1 AND revoked_at IS NULL ORDER BY created_at",
            &[&auth.account_id],
        )
        .await?;
    Ok(Json(
        rows.iter()
            .map(|r| {
                let device_id: String = r.get(0);
                DeviceSummary {
                    current: device_id == auth.device_id,
                    device_id,
                    name: r.get(1),
                    kind: r.get(2),
                    created_at: r.get(3),
                    last_seen_at: r.get(4),
                    certificate: r.get(5),
                }
            })
            .collect(),
    ))
}

/// `POST /v1/devices/{id}/revoke`: encerra na hora as sessões do dispositivo.
pub async fn revoke_device(
    State(state): State<AppState>,
    auth: Auth,
    Path(device_id): Path<String>,
    Json(req): Json<RevokeDeviceRequest>,
) -> ApiResult<()> {
    let mut client = state.pool.get().await?;
    let tx = client.transaction().await?;
    let reason = if req.lost_or_stolen { "lost_or_stolen" } else { "revoked" };
    let n = tx
        .execute(
            "UPDATE devices SET revoked_at = now(), revoked_reason = $3
             WHERE device_id = $1 AND account_id = $2 AND revoked_at IS NULL",
            &[&device_id, &auth.account_id, &reason],
        )
        .await?;
    if n != 1 {
        return Err(ApiError::NotFound);
    }
    if let Some(rev) = &req.revocation {
        let parsed: omapasswd_core::crypto::device::DeviceRevocation =
            serde_json::from_slice(rev).map_err(|_| ApiError::BadRequest("revogação inválida".into()))?;
        if parsed.device_id != device_id || parsed.account_id != auth.account_id {
            return Err(ApiError::BadRequest("revogação de outro dispositivo".into()));
        }
        tx.execute(
            "INSERT INTO device_revocations (account_id, device_id, revocation) VALUES ($1, $2, $3)
             ON CONFLICT (account_id, device_id) DO UPDATE SET revocation = excluded.revocation",
            &[&auth.account_id, &device_id, rev],
        )
        .await?;
    }
    tx.execute("DELETE FROM sessions WHERE device_id = $1", &[&device_id]).await?;
    tx.commit().await?;
    Ok(())
}

/// `PUT /v1/devices/{id}/certificate`: só o próprio dispositivo publica a sua chave.
pub async fn put_certificate(
    State(state): State<AppState>,
    auth: Auth,
    Path(device_id): Path<String>,
    Json(body): Json<DeviceCertificateBody>,
) -> ApiResult<()> {
    if device_id != auth.device_id {
        return Err(ApiError::Forbidden);
    }
    let cert: omapasswd_core::crypto::device::DeviceCertificate =
        serde_json::from_slice(&body.certificate).map_err(|_| ApiError::BadRequest("certificado inválido".into()))?;
    if cert.device_id != device_id || cert.account_id != auth.account_id {
        return Err(ApiError::BadRequest("certificado de outro dispositivo".into()));
    }
    let client = state.pool.get().await?;
    client
        .execute(
            "UPDATE devices SET public_key = $2, certificate = $3 WHERE device_id = $1",
            &[&device_id, &cert.public_key, &body.certificate],
        )
        .await?;
    Ok(())
}

/// `GET /v1/devices/revocations`: revogações assinadas da conta.
pub async fn revocations(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<RevocationList>> {
    let client = state.pool.get().await?;
    let rows = client
        .query(
            "SELECT revocation FROM device_revocations WHERE account_id = $1 ORDER BY created_at",
            &[&auth.account_id],
        )
        .await?;
    Ok(Json(RevocationList { revocations: rows.iter().map(|r| r.get(0)).collect() }))
}

/// Hash de um token, exposto para testes de que o banco não guarda o token.
pub fn token_hash(token: &str) -> Vec<u8> {
    sha256(token.as_bytes())
}
