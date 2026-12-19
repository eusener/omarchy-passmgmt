//! Compartilhamento de cofres: criar, renomear, compartilhar com conferência
//! da impressão digital, permissões, membros, cofres recebidos e o que o sync
//! encontrou para a interface mostrar depois (convites à espera de conferência
//! e promoções em cofres órfãos).

use serde::{Deserialize, Serialize};

use crate::sync::{SyncReport, cached_members};
use crate::vault::members::{MemberLog, Permission};
use crate::vault::store::VaultStore;

use super::OpenAccount;
use super::{Error, now_ms};
use crate::crypto::account::AccountPublicKeys;
use crate::sync::{SyncError, load_contacts, save_contacts};
use crate::vault::sharing::{Contacts, PinCheck, account_fingerprint};
use omapasswd_proto::api::AccountPublic;

pub const PENDING_META: &str = "pending_shares";
pub const PROMOTIONS_META: &str = "promotions";

/// Um compartilhamento recebido, à espera de o usuário conferir quem criou o cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub vault_id: String,
    pub creator: String,
}

/// Promoção em cofre órfão, guardada até o usuário dispensar o aviso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub vault_id: String,
    pub seq: u64,
    pub account_id: String,
    pub departed: Vec<String>,
    #[serde(default)]
    pub dismissed: bool,
}

pub fn permission_str(p: Permission) -> &'static str {
    match p {
        Permission::Read => "read",
        Permission::Write => "write",
        Permission::Manage => "manage",
    }
}

/// O log de membros do cofre já sincronizado e conferido, sem rede.
pub fn log_for(acc: &OpenAccount, vault_id: &str) -> Option<MemberLog> {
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

/// Lê um valor JSON guardado nos metadados do cache, ou o padrão.
pub fn read_meta<T: serde::de::DeserializeOwned + Default>(store: &VaultStore, key: &str) -> T {
    store.cache().meta(key).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn write_meta<T: Serialize>(store: &VaultStore, key: &str, value: &T) {
    let _ = store.cache().set_meta(key, &serde_json::to_vec(value).expect("serializa"));
}

/// Guarda o que o sync encontrou e que a GUI precisa mostrar depois.
pub fn remember(store: &crate::vault::store::VaultStore, report: &SyncReport) {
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

// ---------------------------------------------------------------------------
// Operações de compartilhamento
// ---------------------------------------------------------------------------
//
// Antes de entregar a chave de um cofre a outra conta, o usuário confere a
// impressão digital dela (na primeira vez) e as chaves ficam fixadas, como o
// `known_hosts` do SSH. Se o servidor depois apresentar outra chave para a
// mesma conta ou o mesmo e-mail, o compartilhamento para com `KeyChanged`.

fn sync_err(e: SyncError) -> Error {
    match e {
        SyncError::Share(e) => Error::Invalid(e.to_string()),
        SyncError::Http(e) => Error::Unavailable(e.to_string()),
        SyncError::Server { status: 403, .. } => Error::ReadOnly("o servidor recusou: falta permissão no cofre".into()),
        other => Error::Sync(other.to_string()),
    }
}

fn offline(e: super::SyncFailure) -> Error {
    Error::Unavailable(e.message)
}

pub fn parse_permission(s: &str) -> Result<Permission, Error> {
    match s {
        "read" => Ok(Permission::Read),
        "write" => Ok(Permission::Write),
        "manage" => Ok(Permission::Manage),
        other => Err(Error::Invalid(format!("permissão desconhecida: {other}"))),
    }
}

/// Se a conta trocou as chaves com uma declaração assinada pela chave que o
/// usuário conferiu, a fixação segue para a chave nova sem alerta.
fn follow(contacts: &mut Contacts, a: &AccountPublic) -> bool {
    let statements: Vec<Vec<u8>> = a.key_changes.iter().map(|b| b.0.clone()).collect();
    contacts.follow_key_changes(&a.account_id, &statements, &a.public_keys, now_ms())
}

/// E-mail de uma conta: o próprio, o dos contatos fixados ou o que o servidor mostrou.
pub fn email_of(acc: &OpenAccount, account_id: &str, known: &[AccountPublic]) -> String {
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

/// Um membro do cofre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub account_id: String,
    pub email: String,
    pub permission: Permission,
    pub you: bool,
    pub creator: bool,
    /// Posição no log de membros em que entrou.
    pub since: u64,
}

/// Aviso de promoção em cofre órfão, para a tela de membros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promotion {
    pub vault_id: String,
    pub vault: String,
    pub seq: u64,
    pub email: String,
    pub you: bool,
    pub dismissed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Members {
    pub vault_id: String,
    pub members: Vec<Member>,
    pub can_manage: bool,
    pub promotions: Vec<Promotion>,
}

/// Resultado de [`share`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareOutcome {
    /// Primeira vez com essa conta: o usuário confere a impressão digital por
    /// outro meio e chama [`share`] de novo com ela.
    NeedsConfirmation {
        email: String,
        fingerprint: String,
    },
    Shared {
        email: String,
        permission: Permission,
    },
}

/// Um cofre recebido de quem o usuário ainda não conferiu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingShare {
    pub vault_id: String,
    pub email: String,
    pub fingerprint: String,
    pub key_changed: bool,
}

/// Cofre novo, já no servidor.
pub async fn create_vault(acc: &mut OpenAccount, name: &str) -> Result<String, Error> {
    let (mut syncer, _, _) = acc.connect().await.map_err(offline)?;
    syncer.create_vault(&mut acc.store, name.trim(), now_ms()).await.map_err(sync_err)
}

pub async fn rename_vault(acc: &mut OpenAccount, vault_id: &str, name: &str) -> Result<(), Error> {
    let (mut syncer, _, _) = acc.connect().await.map_err(offline)?;
    syncer.rename_vault(&mut acc.store, vault_id, name, now_ms()).await.map_err(sync_err)
}

/// Membros pelo log verificado, com e-mails (dos contatos fixados ou, para
/// quem ainda não foi conferido, da busca no servidor, se houver rede).
pub async fn members(acc: &mut OpenAccount, vault_id: &str) -> Result<Members, Error> {
    let log = log_for(acc, vault_id).ok_or_else(|| Error::NotFound("cofre ainda não sincronizado".into()))?;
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
    let mut list: Vec<Member> = cur
        .members
        .iter()
        .map(|(id, m)| Member {
            account_id: id.clone(),
            email: email_of(acc, id, &known),
            permission: m.permission,
            you: *id == acc.unlocked.account_id,
            creator: *id == cur.creator,
            since: m.added_seq,
        })
        .collect();
    list.sort_by_key(|m| m.since);
    let notices: Vec<Notice> = read_meta(&acc.store, PROMOTIONS_META);
    let vault = acc.store.vault_name(vault_id).unwrap_or_default();
    let promotions = notices
        .iter()
        .filter(|n| n.vault_id == vault_id)
        .map(|n| Promotion {
            vault_id: n.vault_id.clone(),
            vault: vault.clone(),
            seq: n.seq,
            email: email_of(acc, &n.account_id, &known),
            you: n.account_id == acc.unlocked.account_id,
            dismissed: n.dismissed,
        })
        .collect();
    Ok(Members {
        vault_id: vault_id.to_owned(),
        members: list,
        can_manage: cur.permission(&acc.unlocked.account_id) == Some(Permission::Manage),
        promotions,
    })
}

/// Compartilha o cofre com a conta do e-mail. Na primeira vez devolve a
/// impressão digital para o usuário conferir; com `confirmed` igual (ou com a
/// conta já conferida), entrega a chave do cofre.
pub async fn share(
    acc: &mut OpenAccount,
    vault_id: &str,
    email: &str,
    permission: Permission,
    confirmed: Option<&str>,
) -> Result<ShareOutcome, Error> {
    let email = email.trim().to_lowercase();
    if email.is_empty() {
        return Err(Error::Invalid("informe o e-mail".into()));
    }
    if email == acc.device.email.to_lowercase() {
        return Err(Error::Invalid("você já é membro deste cofre".into()));
    }
    let (mut syncer, _, _) = acc.connect().await.map_err(offline)?;
    let found = syncer.api().lookup(std::slice::from_ref(&email), &[]).await.map_err(sync_err)?;
    let account = found
        .into_iter()
        .find(|a| a.email == email)
        .ok_or_else(|| Error::NotFound("não existe conta com esse e-mail neste servidor".into()))?;
    let keys = AccountPublicKeys::from_bytes(&account.public_keys)
        .map_err(|_| Error::Sync("o servidor mandou chaves inválidas".into()))?;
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
            return Err(Error::KeyChanged(format!(
                "a chave de {email} mudou desde que você a conferiu (antes {previous_fingerprint}, agora {fingerprint}). \
                 Confirme com essa pessoa por outro meio antes de compartilhar."
            )));
        }
        PinCheck::New => {
            if confirmed != Some(fingerprint.as_str()) {
                return Ok(ShareOutcome::NeedsConfirmation { email: account.email, fingerprint });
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
    Ok(ShareOutcome::Shared { email: account.email, permission })
}

pub async fn set_permission(
    acc: &mut OpenAccount,
    vault_id: &str,
    account_id: &str,
    permission: Permission,
) -> Result<(), Error> {
    let id = account_id.to_owned();
    let (mut syncer, _, _) = acc.connect().await.map_err(offline)?;
    syncer
        .change(&mut acc.store, vault_id, now_ms(), move |d, _| {
            d.set_permission(&id, permission)?;
            Ok(())
        })
        .await
        .map_err(sync_err)
}

/// Remove o membro e rotaciona a chave do cofre.
pub async fn remove_member(acc: &mut OpenAccount, vault_id: &str, account_id: &str) -> Result<(), Error> {
    if account_id == acc.unlocked.account_id {
        return Err(Error::Invalid("para sair de um cofre, peça a outro gerente que remova você".into()));
    }
    let id = account_id.to_owned();
    let (mut syncer, _, _) = acc.connect().await.map_err(offline)?;
    syncer
        .change(&mut acc.store, vault_id, now_ms(), move |d, key| {
            d.remove_member(&id, key)?;
            Ok(())
        })
        .await
        .map_err(sync_err)
}

/// Cofres recebidos de contas ainda não conferidas, com a impressão digital
/// de quem os criou.
pub async fn pending(acc: &mut OpenAccount) -> Result<Vec<PendingShare>, Error> {
    let pending: Vec<Pending> = read_meta(&acc.store, PENDING_META);
    if pending.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = pending.iter().map(|p| p.creator.clone()).collect();
    let (syncer, _, _) = acc.connect().await.map_err(offline)?;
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
    Ok(pending
        .iter()
        .filter_map(|p| {
            let a = found.iter().find(|a| a.account_id == p.creator)?;
            let keys = AccountPublicKeys::from_bytes(&a.public_keys).ok()?;
            let key_changed =
                matches!(contacts.check(&a.account_id, &a.email, &a.public_keys), PinCheck::Changed { .. });
            Some(PendingShare {
                vault_id: p.vault_id.clone(),
                email: a.email.clone(),
                fingerprint: account_fingerprint(&keys),
                key_changed,
            })
        })
        .collect())
}

/// Aceita um cofre recebido: fixa quem o criou, se a impressão digital
/// conferida bater, e sincroniza para o cofre aparecer. Devolve quantos
/// compartilhamentos continuam pendentes.
pub async fn accept(acc: &mut OpenAccount, vault_id: &str, confirmed: &str) -> Result<usize, Error> {
    let pending: Vec<Pending> = read_meta(&acc.store, PENDING_META);
    let share = pending
        .iter()
        .find(|s| s.vault_id == vault_id)
        .ok_or_else(|| Error::NotFound("esse compartilhamento não está pendente".into()))?
        .clone();
    let (syncer, _, _) = acc.connect().await.map_err(offline)?;
    let found = syncer.api().lookup(&[], std::slice::from_ref(&share.creator)).await.map_err(sync_err)?;
    let a = found.into_iter().next().ok_or_else(|| Error::NotFound("quem criou o cofre não existe mais".into()))?;
    let keys = AccountPublicKeys::from_bytes(&a.public_keys)
        .map_err(|_| Error::Sync("o servidor mandou chaves inválidas".into()))?;
    let mut contacts = load_contacts(&acc.store);
    if let PinCheck::Changed { .. } = contacts.check(&a.account_id, &a.email, &a.public_keys)
        && !follow(&mut contacts, &a)
    {
        return Err(Error::KeyChanged(format!("a chave de {} mudou desde que você a conferiu", a.email)));
    }
    if account_fingerprint(&keys) != confirmed {
        return Err(Error::Invalid("a impressão digital não confere".into()));
    }
    contacts.pin(&a.account_id, &a.email, &a.public_keys, now_ms());
    save_contacts(&acc.store, &contacts).map_err(sync_err)?;
    drop(syncer);
    let report = acc.sync().await.map_err(|e| Error::Sync(e.message))?;
    Ok(report.pending_shares.len())
}

/// A impressão digital da própria conta, para ditar a quem vai compartilhar.
pub fn own_fingerprint(acc: &OpenAccount) -> String {
    account_fingerprint(&acc.unlocked.public)
}

pub fn dismiss_promotion(acc: &OpenAccount, vault_id: &str, seq: u64) {
    let mut notices: Vec<Notice> = read_meta(&acc.store, PROMOTIONS_META);
    for n in notices.iter_mut().filter(|n| n.vault_id == vault_id && n.seq == seq) {
        n.dismissed = true;
    }
    write_meta(&acc.store, PROMOTIONS_META, &notices);
}

/// Avisos de promoção ainda não dispensados, para o topo da tela.
pub fn active_promotions(acc: &OpenAccount) -> Vec<Promotion> {
    let notices: Vec<Notice> = read_meta(&acc.store, PROMOTIONS_META);
    notices
        .iter()
        .filter(|n| !n.dismissed)
        .map(|n| Promotion {
            vault_id: n.vault_id.clone(),
            vault: acc.store.vault_name(&n.vault_id).unwrap_or_default(),
            seq: n.seq,
            email: email_of(acc, &n.account_id, &[]),
            you: n.account_id == acc.unlocked.account_id,
            dismissed: false,
        })
        .collect()
}
