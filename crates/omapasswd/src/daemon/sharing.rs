//! Cofres compartilhados pelo daemon: criar, renomear, compartilhar, mudar
//! permissões, remover membros, aceitar compartilhamentos recebidos e mostrar
//! promoções em cofres órfãos. As regras (conferência da impressão digital e
//! fixação das chaves, como o `known_hosts` do SSH) moram em
//! `omapasswd_core::app::sharing`; aqui fica a tradução para JSON-RPC.

use omapasswd_core::app::sharing::{self as core_sharing, Member, Promotion, ShareOutcome, parse_permission};
use omapasswd_core::vault::sharing::ShareError;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::session::{MethodError, MethodResult, OpenAccount};

pub use omapasswd_core::app::sharing::{log_for, permission_str, remember, vault_info};

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

fn permission(p: &Value) -> Result<omapasswd_core::vault::members::Permission, MethodError> {
    Ok(parse_permission(p.get("permission").and_then(Value::as_str).unwrap_or("write"))?)
}

fn str_param<'a>(p: &'a Value, key: &str) -> Result<&'a str, MethodError> {
    p.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| err(codes::INVALID_PARAMS, format!("falta {key}")))
}

fn promotion_json(n: &Promotion, with_vault: bool) -> Value {
    let mut v = json!({ "seq": n.seq, "email": n.email, "you": n.you });
    if with_vault {
        v["vault_id"] = json!(n.vault_id);
        v["vault"] = json!(n.vault);
    } else {
        v["dismissed"] = json!(n.dismissed);
    }
    v
}

/// `vault.create`: cofre novo, já no servidor.
pub async fn create(acc: &mut OpenAccount, p: &Value) -> MethodResult {
    let name = str_param(p, "name")?.trim().to_owned();
    let id = core_sharing::create_vault(acc, &name).await?;
    Ok(json!({ "vault_id": id, "name": name }))
}

/// `vault.rename`
pub async fn rename(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let name = str_param(p, "name")?.to_owned();
    core_sharing::rename_vault(acc, vault_id, &name).await?;
    Ok(json!({ "vault_id": vault_id, "name": name.trim() }))
}

/// `vault.members`: membros pelo log verificado, com e-mails.
pub async fn members(acc: &mut OpenAccount, vault_id: &str) -> MethodResult {
    let m = core_sharing::members(acc, vault_id).await?;
    let list: Vec<Value> = m
        .members
        .iter()
        .map(|x: &Member| {
            json!({
                "account_id": x.account_id,
                "email": x.email,
                "permission": permission_str(x.permission),
                "you": x.you,
                "creator": x.creator,
                "since": x.since,
            })
        })
        .collect();
    Ok(json!({
        "vault_id": m.vault_id,
        "members": list,
        "can_manage": m.can_manage,
        "promotions": m.promotions.iter().map(|n| promotion_json(n, false)).collect::<Vec<_>>(),
    }))
}

/// `vault.share`: na primeira vez devolve a impressão digital para o usuário
/// conferir; com `fingerprint` igual (ou conta já conferida), compartilha.
pub async fn share(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let email = str_param(p, "email")?;
    let permission = permission(p)?;
    let confirmed = p.get("fingerprint").and_then(Value::as_str);
    match core_sharing::share(acc, vault_id, email, permission, confirmed).await? {
        ShareOutcome::NeedsConfirmation { email, fingerprint } => {
            Ok(json!({ "needs_confirmation": true, "email": email, "fingerprint": fingerprint }))
        }
        ShareOutcome::Shared { email, permission } => {
            Ok(json!({ "shared": true, "email": email, "permission": permission_str(permission) }))
        }
    }
}

/// `vault.set_permission`
pub async fn set_permission(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let id = str_param(p, "account_id")?.to_owned();
    core_sharing::set_permission(acc, vault_id, &id, permission(p)?).await?;
    Ok(json!({ "ok": true }))
}

/// `vault.remove_member`: remove e rotaciona a chave do cofre.
pub async fn remove_member(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let id = str_param(p, "account_id")?.to_owned();
    core_sharing::remove_member(acc, vault_id, &id).await?;
    Ok(json!({ "ok": true }))
}

/// `shares.pending`: cofres recebidos de contas ainda não conferidas.
pub async fn pending(acc: &mut OpenAccount) -> MethodResult {
    let list = core_sharing::pending(acc).await?;
    Ok(Value::Array(
        list.into_iter()
            .map(|s| {
                json!({
                    "vault_id": s.vault_id,
                    "email": s.email,
                    "fingerprint": s.fingerprint,
                    "key_changed": s.key_changed,
                })
            })
            .collect(),
    ))
}

/// `shares.accept`: fixa quem criou o cofre e sincroniza.
pub async fn accept(acc: &mut OpenAccount, p: &Value) -> MethodResult {
    let vault_id = str_param(p, "vault_id")?.to_owned();
    let confirmed = str_param(p, "fingerprint")?.to_owned();
    let still_pending = core_sharing::accept(acc, &vault_id, &confirmed).await?;
    Ok(json!({ "accepted": true, "still_pending": still_pending }))
}

/// `account.fingerprint`: a impressão digital da própria conta.
pub fn own_fingerprint(acc: &OpenAccount) -> MethodResult {
    Ok(json!({ "email": acc.device.email, "fingerprint": core_sharing::own_fingerprint(acc) }))
}

/// `promotion.dismiss`
pub fn dismiss_promotion(acc: &mut OpenAccount, vault_id: &str, seq: u64) -> MethodResult {
    core_sharing::dismiss_promotion(acc, vault_id, seq);
    Ok(json!({ "ok": true }))
}

/// Avisos de promoção ainda não dispensados, para o topo da janela.
pub fn active_promotions(acc: &OpenAccount) -> Vec<Value> {
    core_sharing::active_promotions(acc).iter().map(|n| promotion_json(n, true)).collect()
}

impl From<ShareError> for MethodError {
    fn from(e: ShareError) -> Self {
        err(codes::INVALID_PARAMS, e.to_string())
    }
}
