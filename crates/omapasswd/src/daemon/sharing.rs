//! Cofres compartilhados pelo daemon: criar, renomear, compartilhar, mudar
//! permissões, remover membros, aceitar compartilhamentos recebidos e mostrar
//! promoções em cofres órfãos.
//!
//! Antes de entregar a chave de um cofre a outra conta, o usuário confere a
//! impressão digital dela (na primeira vez) e o daemon fixa as chaves, como o
//! `known_hosts` do SSH. Se o servidor depois apresentar outra chave para a
//! mesma conta ou o mesmo e-mail, o compartilhamento para com `KEY_CHANGED`.

use omapasswd_core::crypto::account::AccountPublicKeys;
use omapasswd_core::sync::{SyncError, SyncReport, cached_members, load_contacts, save_contacts};
use omapasswd_core::vault::members::{MemberLog, Permission};
use omapasswd_core::vault::sharing::{PinCheck, ShareError, account_fingerprint};
use omapasswd_proto::api::AccountPublic;
use omapasswd_proto::ipc::codes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::accounts::now_ms;
use super::session::{MethodError, MethodResult, OpenAccount};

const PENDING_META: &str = "pending_shares";
const PROMOTIONS_META: &str = "promotions";

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

fn sync_err(e: SyncError) -> MethodError {
    match e {
        SyncError::Share(e) => err(codes::INVALID_PARAMS, e.to_string()),
        SyncError::Http(e) => err(codes::UNAVAILABLE, e.to_string()),
        SyncError::Server { status: 403, .. } => err(codes::DENIED, "o servidor recusou: falta permissão no cofre"),
        other => err(codes::SYNC, other.to_string()),
    }
}

fn permission(p: &Value) -> Result<Permission, MethodError> {
    match p.get("permission").and_then(Value::as_str).unwrap_or("write") {
        "read" => Ok(Permission::Read),
        "write" => Ok(Permission::Write),
        "manage" => Ok(Permission::Manage),
        other => Err(err(codes::INVALID_PARAMS, format!("permissão desconhecida: {other}"))),
    }
}

fn permission_str(p: Permission) -> &'static str {
    match p {
        Permission::Read => "read",
        Permission::Write => "write",
        Permission::Manage => "manage",
    }
}

fn str_param<'a>(p: &'a Value, key: &str) -> Result<&'a str, MethodError> {
    p.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| err(codes::INVALID_PARAMS, format!("falta {key}")))
}

/// Um compartilhamento recebido, à espera de o usuário conferir quem criou o cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Pending {
    vault_id: String,
    creator: String,
}

/// Promoção em cofre órfão, guardada até o usuário dispensar o aviso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Notice {
    vault_id: String,
    seq: u64,
    account_id: String,
    departed: Vec<String>,
    #[serde(default)]
    dismissed: bool,
}

fn read_meta<T: serde::de::DeserializeOwned + Default>(acc: &OpenAccount, key: &str) -> T {
    acc.store.cache().meta(key).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_meta<T: Serialize>(store: &omapasswd_core::vault::store::VaultStore, key: &str, value: &T) {
    let _ = store.cache().set_meta(key, &serde_json::to_vec(value).expect("serializa"));
}

/// Guarda o que o sync encontrou e que a GUI precisa mostrar depois.
pub fn remember(store: &omapasswd_core::vault::store::VaultStore, report: &SyncReport) {
    let pending: Vec<Pending> = report
        .pending_shares
        .iter()
        .map(|p| Pending { vault_id: p.vault_id.clone(), creator: p.creator.clone() })
        .collect();
    write_meta(store, PENDING_META, &pending);
    if report.promotions.is_empty() {
        return;
    }
    let mut notices: Vec<Notice> = store
        .cache()
        .meta(PROMOTIONS_META)
        .ok()
        .flatten()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    for p in &report.promotions {
        if !notices.iter().any(|n| n.vault_id == p.vault_id && n.seq == p.seq) {
            notices.push(Notice {
                vault_id: p.vault_id.clone(),
                seq: p.seq,
                account_id: p.account_id.clone(),
                departed: p.departed.clone(),
                dismissed: false,
            });
        }
    }
    write_meta(store, PROMOTIONS_META, &notices);
}

/// Se a conta trocou as chaves com uma declaração assinada pela chave que o
/// usuário conferiu, a fixação segue para a chave nova sem alerta.
fn follow(contacts: &mut omapasswd_core::vault::sharing::Contacts, a: &AccountPublic) -> bool {
    let statements: Vec<Vec<u8>> = a.key_changes.iter().map(|b| b.0.clone()).collect();
    contacts.follow_key_changes(&a.account_id, &statements, &a.public_keys, now_ms())
}

fn log_for(acc: &OpenAccount, vault_id: &str) -> Option<MemberLog> {
    cached_members(&acc.store, vault_id, &acc.unlocked.account_id, &acc.unlocked.public.sign)
}

/// Permissão da conta e se o cofre tem outros membros, sem rede.
pub fn vault_info(acc: &OpenAccount, vault_id: &str) -> (Option<&'static str>, bool) {
    match log_for(acc, vault_id) {
        Some(log) => {
            let cur = log.current();
            (cur.permission(&acc.unlocked.account_id).map(permission_str), cur.members.len() > 1)
        }
        None => (None, false),
    }
}

fn email_of(acc: &OpenAccount, account_id: &str, known: &[AccountPublic]) -> String {
    if account_id == acc.unlocked.account_id {
        return acc.device.email.clone();
    }
    load_contacts(&acc.store)
        .by_id
        .get(account_id)
        .map(|c| c.email.clone())
        .or_else(|| known.iter().find(|a| a.account_id == account_id).map(|a| a.email.clone()))
        .unwrap_or_default()
}

/// `vault.create`: cofre novo, já no servidor.
pub async fn create(acc: &mut OpenAccount, p: &Value) -> MethodResult {
    let name = str_param(p, "name")?.trim().to_owned();
    let (mut syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    let id = syncer.create_vault(&mut acc.store, &name, now_ms()).await.map_err(sync_err)?;
    Ok(json!({ "vault_id": id, "name": name }))
}

/// `vault.rename`
pub async fn rename(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let name = str_param(p, "name")?.to_owned();
    let (mut syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    syncer.rename_vault(&mut acc.store, vault_id, &name, now_ms()).await.map_err(sync_err)?;
    Ok(json!({ "vault_id": vault_id, "name": name.trim() }))
}

/// `vault.members`: membros pelo log verificado, com e-mails (dos contatos
/// fixados ou, para quem ainda não foi conferido, da busca no servidor).
pub async fn members(acc: &mut OpenAccount, vault_id: &str) -> MethodResult {
    let log = log_for(acc, vault_id).ok_or_else(|| err(codes::NOT_FOUND, "cofre ainda não sincronizado"))?;
    let cur = log.current().clone();
    let unknown: Vec<String> = {
        let contacts = load_contacts(&acc.store);
        cur.members
            .keys()
            .filter(|id| **id != acc.unlocked.account_id && !contacts.by_id.contains_key(*id))
            .cloned()
            .collect()
    };
    let mut known = Vec::new();
    if !unknown.is_empty()
        && let Ok((syncer, _, _)) = acc.connect().await
    {
        known = syncer.api().lookup(&[], &unknown).await.unwrap_or_default();
    }
    let mut list: Vec<Value> = cur
        .members
        .iter()
        .map(|(id, m)| {
            json!({
                "account_id": id,
                "email": email_of(acc, id, &known),
                "permission": permission_str(m.permission),
                "you": *id == acc.unlocked.account_id,
                "creator": *id == cur.creator,
                "since": m.added_seq,
            })
        })
        .collect();
    list.sort_by_key(|m| m["since"].as_u64());
    let notices: Vec<Notice> = read_meta(acc, PROMOTIONS_META);
    let promotions: Vec<Value> = notices
        .iter()
        .filter(|n| n.vault_id == vault_id)
        .map(|n| {
            json!({
                "seq": n.seq,
                "email": email_of(acc, &n.account_id, &known),
                "you": n.account_id == acc.unlocked.account_id,
                "dismissed": n.dismissed,
            })
        })
        .collect();
    Ok(json!({
        "vault_id": vault_id,
        "members": list,
        "can_manage": cur.permission(&acc.unlocked.account_id) == Some(Permission::Manage),
        "promotions": promotions,
    }))
}

/// `vault.share`: na primeira vez devolve a impressão digital para o usuário
/// conferir; com `fingerprint` igual (ou conta já conferida), compartilha.
pub async fn share(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let email = str_param(p, "email")?.trim().to_lowercase();
    let permission = permission(p)?;
    if email == acc.device.email.to_lowercase() {
        return Err(err(codes::INVALID_PARAMS, "você já é membro deste cofre"));
    }
    let confirmed = p.get("fingerprint").and_then(Value::as_str);
    let (mut syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    let found = syncer.api().lookup(std::slice::from_ref(&email), &[]).await.map_err(sync_err)?;
    let account = found
        .into_iter()
        .find(|a| a.email == email)
        .ok_or_else(|| err(codes::NOT_FOUND, "não existe conta com esse e-mail neste servidor"))?;
    let keys = AccountPublicKeys::from_bytes(&account.public_keys)
        .map_err(|_| err(codes::SYNC, "o servidor mandou chaves inválidas"))?;
    let fingerprint = account_fingerprint(&keys);
    let mut contacts = load_contacts(&acc.store);
    let mut check = contacts.check(&account.account_id, &account.email, &account.public_keys);
    if matches!(check, PinCheck::Changed { .. }) && follow(&mut contacts, &account) {
        save_contacts(&acc.store, &contacts).map_err(sync_err)?;
        check = PinCheck::Known;
    }
    match check {
        PinCheck::Known => {}
        PinCheck::Changed { previous_fingerprint } => {
            return Err(err(
                codes::KEY_CHANGED,
                format!(
                    "a chave de {email} mudou desde que você a conferiu (antes {previous_fingerprint}, agora {fingerprint}). \
                     Confirme com essa pessoa por outro meio antes de compartilhar."
                ),
            ));
        }
        PinCheck::New => {
            if confirmed != Some(fingerprint.as_str()) {
                return Ok(json!({ "needs_confirmation": true, "email": account.email, "fingerprint": fingerprint }));
            }
            contacts.pin(&account.account_id, &account.email, &account.public_keys, now_ms());
            save_contacts(&acc.store, &contacts).map_err(sync_err)?;
        }
    }
    let id = account.account_id.clone();
    syncer
        .change(&mut acc.store, vault_id, now_ms(), move |d, key| {
            d.add_member(&id, &keys, permission, key)?;
            Ok(())
        })
        .await
        .map_err(sync_err)?;
    Ok(json!({ "shared": true, "email": account.email, "permission": permission_str(permission) }))
}

/// `vault.set_permission`
pub async fn set_permission(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let id = str_param(p, "account_id")?.to_owned();
    let permission = permission(p)?;
    let (mut syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    syncer
        .change(&mut acc.store, vault_id, now_ms(), move |d, _| {
            d.set_permission(&id, permission)?;
            Ok(())
        })
        .await
        .map_err(sync_err)?;
    Ok(json!({ "ok": true }))
}

/// `vault.remove_member`: remove e rotaciona a chave do cofre.
pub async fn remove_member(acc: &mut OpenAccount, vault_id: &str, p: &Value) -> MethodResult {
    let id = str_param(p, "account_id")?.to_owned();
    if id == acc.unlocked.account_id {
        return Err(err(codes::INVALID_PARAMS, "para sair de um cofre, peça a outro gerente que remova você"));
    }
    let (mut syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    syncer
        .change(&mut acc.store, vault_id, now_ms(), move |d, key| {
            d.remove_member(&id, key)?;
            Ok(())
        })
        .await
        .map_err(sync_err)?;
    Ok(json!({ "ok": true }))
}

/// `shares.pending`: cofres recebidos de contas ainda não conferidas, com a
/// impressão digital de quem os criou.
pub async fn pending(acc: &mut OpenAccount) -> MethodResult {
    let pending: Vec<Pending> = read_meta(acc, PENDING_META);
    if pending.is_empty() {
        return Ok(json!([]));
    }
    let ids: Vec<String> = pending.iter().map(|p| p.creator.clone()).collect();
    let (syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    let found = syncer.api().lookup(&[], &ids).await.map_err(sync_err)?;
    let mut contacts = load_contacts(&acc.store);
    let mut followed = false;
    for a in &found {
        if matches!(contacts.check(&a.account_id, &a.email, &a.public_keys), PinCheck::Changed { .. }) {
            followed |= follow(&mut contacts, a);
        }
    }
    if followed {
        save_contacts(&acc.store, &contacts).map_err(sync_err)?;
    }
    let out: Vec<Value> = pending
        .iter()
        .filter_map(|p| {
            let a = found.iter().find(|a| a.account_id == p.creator)?;
            let keys = AccountPublicKeys::from_bytes(&a.public_keys).ok()?;
            let changed = matches!(contacts.check(&a.account_id, &a.email, &a.public_keys), PinCheck::Changed { .. });
            Some(json!({
                "vault_id": p.vault_id,
                "email": a.email,
                "fingerprint": account_fingerprint(&keys),
                "key_changed": changed,
            }))
        })
        .collect();
    Ok(Value::Array(out))
}

/// `shares.accept`: fixa quem criou o cofre, se a impressão digital
/// conferida bater, e sincroniza para o cofre aparecer.
pub async fn accept(acc: &mut OpenAccount, p: &Value) -> MethodResult {
    let vault_id = str_param(p, "vault_id")?;
    let confirmed = str_param(p, "fingerprint")?;
    let pending: Vec<Pending> = read_meta(acc, PENDING_META);
    let share = pending
        .iter()
        .find(|s| s.vault_id == vault_id)
        .ok_or_else(|| err(codes::NOT_FOUND, "esse compartilhamento não está pendente"))?
        .clone();
    let (syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    let found = syncer.api().lookup(&[], std::slice::from_ref(&share.creator)).await.map_err(sync_err)?;
    let a = found.into_iter().next().ok_or_else(|| err(codes::NOT_FOUND, "quem criou o cofre não existe mais"))?;
    let keys = AccountPublicKeys::from_bytes(&a.public_keys)
        .map_err(|_| err(codes::SYNC, "o servidor mandou chaves inválidas"))?;
    let mut contacts = load_contacts(&acc.store);
    if let PinCheck::Changed { .. } = contacts.check(&a.account_id, &a.email, &a.public_keys)
        && !follow(&mut contacts, &a)
    {
        return Err(err(codes::KEY_CHANGED, format!("a chave de {} mudou desde que você a conferiu", a.email)));
    }
    if account_fingerprint(&keys) != confirmed {
        return Err(err(codes::INVALID_PARAMS, "a impressão digital não confere"));
    }
    contacts.pin(&a.account_id, &a.email, &a.public_keys, now_ms());
    save_contacts(&acc.store, &contacts).map_err(sync_err)?;
    drop(syncer);
    let report = acc.sync().await.map_err(|e| err(codes::SYNC, e.message))?;
    Ok(json!({ "accepted": true, "still_pending": report.pending_shares.len() }))
}

/// `account.fingerprint`: a impressão digital da própria conta, para ditar
/// a quem vai compartilhar um cofre com ela.
pub fn own_fingerprint(acc: &OpenAccount) -> MethodResult {
    Ok(json!({ "email": acc.device.email, "fingerprint": account_fingerprint(&acc.unlocked.public) }))
}

/// `promotion.dismiss`
pub fn dismiss_promotion(acc: &mut OpenAccount, vault_id: &str, seq: u64) -> MethodResult {
    let mut notices: Vec<Notice> = read_meta(acc, PROMOTIONS_META);
    for n in notices.iter_mut().filter(|n| n.vault_id == vault_id && n.seq == seq) {
        n.dismissed = true;
    }
    write_meta(&acc.store, PROMOTIONS_META, &notices);
    Ok(json!({ "ok": true }))
}

/// Avisos de promoção ainda não dispensados, para o topo da janela.
pub fn active_promotions(acc: &OpenAccount) -> Vec<Value> {
    let notices: Vec<Notice> = read_meta(acc, PROMOTIONS_META);
    notices
        .iter()
        .filter(|n| !n.dismissed)
        .map(|n| {
            json!({
                "vault_id": n.vault_id,
                "vault": acc.store.vault_name(&n.vault_id).unwrap_or_default(),
                "seq": n.seq,
                "email": email_of(acc, &n.account_id, &[]),
                "you": n.account_id == acc.unlocked.account_id,
            })
        })
        .collect()
}

impl From<ShareError> for MethodError {
    fn from(e: ShareError) -> Self {
        err(codes::INVALID_PARAMS, e.to_string())
    }
}
