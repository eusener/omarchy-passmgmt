//! Sincronização offline-first com o servidor.
//!
//! Para cada cofre:
//!
//! 1. **Membros:** baixa as entradas novas do log de membros e verifica o log
//!    inteiro a partir da criação (âncora: a chave fixada do criador).
//! 2. **Chaves:** aceita as entregas de chave contra o log verificado e desce a
//!    cadeia de épocas.
//! 3. **Itens:** confere a cabeça anunciada (rollback), baixa as entradas
//!    novas, verifica a cadeia, as assinaturas e as permissões, e aplica. Se o
//!    item tem edição local pendente, faz o merge em três vias.
//! 4. **Envio:** manda a fila offline (a versão mais recente de cada item),
//!    assinando na posição seguinte à cabeça. Em 409, puxa de novo, mescla se
//!    preciso, reassina e reenvia.
//!
//! Qualquer falha de integridade congela o cofre (sem leitura nem escrita de
//! sync) e é devolvida para o app alertar o usuário.

use std::collections::{HashMap, HashSet};

use omapasswd_proto::api::{
    AccountLookup, AccountLookupResponse, AccountPublic, CheckpointBody, CreateVaultRequest, EncodedBytes, GrantList,
    HeadConflict, ItemRecord, ItemRecords, MemberChanges, MemberEntries, NewVault, VaultSummary,
};

use crate::crypto::SymmetricKey;
use crate::crypto::kem::XWingSecretKey;
use crate::crypto::sign::{SigningPublicKey, SigningSecretKey};
use crate::vault::cache::{CacheError, Cursor, StoredItem};
use crate::vault::checkpoint::{CHECKPOINT_EVERY, Checkpoint, verify_from_checkpoint};
use crate::vault::grants::{VaultGrant, unwind_epochs};
use crate::vault::item::{self, Timestamp};
use crate::vault::itemlog::{ItemChange, ItemEntry, ItemLogVerifier};
use crate::vault::members::{LogError, MemberEntry, MemberLog, MemberOp, Permission};
use crate::vault::merge;
use crate::vault::sharing::{Contacts, Draft, ShareError, Signed};
use crate::vault::store::{StoreError, VaultStore};

/// Erros de sincronização.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("rede: {0}")]
    Http(#[from] reqwest::Error),
    #[error("servidor respondeu {status}: {body}")]
    Server { status: u16, body: String },
    #[error("alerta de integridade no cofre {vault}: {reason}")]
    Integrity { vault: String, reason: String },
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("resposta inválida do servidor: {0}")]
    Invalid(String),
    /// O servidor exige um cliente mais novo: o app continua offline e não envia nada.
    #[error("atualize o omapasswd para sincronizar (o servidor exige a versão {required})")]
    ClientOutdated { required: String },
    /// O cofre foi criado por uma conta cujas chaves o usuário ainda não
    /// conferiu: fica de fora até ele aceitar o compartilhamento.
    #[error("cofre {vault} compartilhado por uma conta ainda não conferida")]
    UnknownCreator { vault: String, creator: String },
    #[error(transparent)]
    Share(#[from] ShareError),
}

const CONTACTS_META: &str = "contacts";

/// Contas fixadas (chaves conferidas pelo usuário), guardadas no cache.
pub fn load_contacts(store: &VaultStore) -> Contacts {
    store.cache().meta(CONTACTS_META).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_contacts(store: &VaultStore, contacts: &Contacts) -> Result<(), SyncError> {
    store.cache().set_meta(CONTACTS_META, &serde_json::to_vec(contacts).expect("serializa"))?;
    Ok(())
}

/// Versão deste cliente.
pub const CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `a < b` comparando versões `x.y.z` numericamente.
pub fn version_lt(a: &str, b: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> { v.split(['.', '-']).take(3).map(|p| p.parse().unwrap_or(0)).collect() };
    parse(a) < parse(b)
}

/// Código curto das cabeças dos logs de um cofre, para conferir entre
/// dispositivos ("Integridade"): 16 caracteres em 4 grupos.
pub fn integrity_code(member_head: &[u8; 32], item_head: &[u8; 32]) -> String {
    use sha2::{Digest, Sha256};
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let digest = Sha256::digest([member_head.as_slice(), item_head.as_slice()].concat());
    let chars: Vec<char> = digest.iter().take(16).map(|b| ALPHABET[(*b & 31) as usize] as char).collect();
    chars.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

impl From<crate::vault::cache::CacheError> for SyncError {
    fn from(e: crate::vault::cache::CacheError) -> Self {
        SyncError::Store(e.into())
    }
}

/// Cliente da API autenticada.
#[derive(Clone)]
pub struct Api {
    http: reqwest::Client,
    base: String,
    token: String,
}

impl Api {
    pub fn new(http: reqwest::Client, base: &str, token: &str) -> Self {
        Self { http, base: base.trim_end_matches('/').to_owned(), token: token.to_owned() }
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, SyncError> {
        let r = self.http.get(format!("{}{path}", self.base)).bearer_auth(&self.token).send().await?;
        check(r).await?.json().await.map_err(|e| SyncError::Invalid(e.to_string()))
    }

    /// Como `get`, devolvendo também o cabeçalho `Date` da resposta.
    async fn get_dated<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<(T, Option<String>), SyncError> {
        let r = self.http.get(format!("{}{path}", self.base)).bearer_auth(&self.token).send().await?;
        let r = check(r).await?;
        let date = r.headers().get(reqwest::header::DATE).and_then(|d| d.to_str().ok()).map(str::to_owned);
        Ok((r.json().await.map_err(|e| SyncError::Invalid(e.to_string()))?, date))
    }

    async fn post<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<reqwest::Response, SyncError> {
        Ok(self.http.post(format!("{}{path}", self.base)).bearer_auth(&self.token).json(body).send().await?)
    }

    /// Chaves públicas de contas do servidor, por e-mail ou id.
    pub async fn lookup(&self, emails: &[String], account_ids: &[String]) -> Result<Vec<AccountPublic>, SyncError> {
        let body = AccountLookup { emails: emails.to_vec(), account_ids: account_ids.to_vec() };
        let r = check(self.post("/v1/accounts/lookup", &body).await?).await?;
        let r: AccountLookupResponse = r.json().await.map_err(|e| SyncError::Invalid(e.to_string()))?;
        Ok(r.accounts)
    }
}

async fn check(r: reqwest::Response) -> Result<reqwest::Response, SyncError> {
    if r.status().is_success() {
        Ok(r)
    } else {
        let status = r.status().as_u16();
        Err(SyncError::Server { status, body: r.text().await.unwrap_or_default() })
    }
}

/// O que uma rodada de sincronização fez.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncReport {
    pub pulled: usize,
    pub pushed: usize,
    pub conflicts: usize,
    /// Cofres compartilhados por contas ainda não conferidas.
    pub pending_shares: Vec<PendingShare>,
    /// Promoções em cofres órfãos vistas nesta rodada (inclusive a própria).
    pub promotions: Vec<Promotion>,
    /// Cofres que o servidor não lista mais (a conta foi removida deles).
    pub removed_vaults: Vec<String>,
    /// Desvio do relógio local em relação ao servidor, em segundos (positivo:
    /// adiantado), quando o servidor mandou o cabeçalho `Date`.
    pub clock_skew: Option<i64>,
    pub attachments_uploaded: usize,
    pub attachments_downloaded: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingShare {
    pub vault_id: String,
    pub creator: String,
}

/// Um membro que se promoveu a gerente porque os gerentes foram apagados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promotion {
    pub vault_id: String,
    pub seq: u64,
    pub account_id: String,
    pub departed: Vec<String>,
}

struct VaultState {
    members: MemberLog,
    verifier: ItemLogVerifier,
}

/// Sincroniza os cofres de uma conta destravada.
pub struct Syncer {
    api: Api,
    account_id: String,
    sign: SigningSecretKey,
    kem: XWingSecretKey,
    /// Contas fixadas (criadores de cofres compartilhados) e as chaves
    /// anteriores da própria conta, lidas do cache a cada rodada.
    trust: Contacts,
    vaults: HashMap<String, VaultState>,
    /// A cada quantas entradas do log de itens publicar um checkpoint.
    pub checkpoint_every: u64,
    /// Chave de identidade do servidor fixada: exige cabeças assinadas.
    server_key: Option<SigningPublicKey>,
    promotions: Vec<Promotion>,
}

const MEMBERS_LOG: &str = "members";
const ITEMS_LOG: &str = "items";
const GRANTS_LOG: &str = "grants";

/// Restaura, sem rede, as chaves dos cofres já sincronizados: verifica o log
/// de membros guardado no cache e aceita as entregas guardadas. Usado logo
/// depois do desbloqueio, antes de qualquer sync. Devolve os cofres abertos.
pub fn restore_keys(
    store: &mut VaultStore,
    account_id: &str,
    sign: &SigningPublicKey,
    kem: &XWingSecretKey,
) -> Result<Vec<String>, SyncError> {
    let contacts = load_contacts(store);
    let mut opened = Vec::new();
    for v in store.cache().vaults()? {
        if v.frozen {
            continue;
        }
        let entries: Vec<MemberEntry> = store
            .cache()
            .log_entries_from(&v.vault_id, MEMBERS_LOG, 0)?
            .into_iter()
            .filter_map(|(_, b)| serde_json::from_slice(&b).ok())
            .collect();
        if entries.is_empty() {
            continue;
        }
        let Ok(log) = MemberLog::verify_any(&entries, |id| known_keys(&contacts, account_id, sign, id)) else {
            // Um cofre de criador não conferido nunca chega ao cache; qualquer
            // outra falha já congelou o cofre no sync que a encontrou.
            continue;
        };
        let mut best: Option<(u32, crate::crypto::SymmetricKey)> = None;
        for (_, bytes) in store.cache().log_entries_from(&v.vault_id, GRANTS_LOG, 0)? {
            let Ok(grant) = serde_json::from_slice::<VaultGrant>(&bytes) else {
                continue;
            };
            let Ok(key) = grant.accept(&log, account_id, kem) else {
                continue;
            };
            if best.as_ref().is_none_or(|(e, _)| grant.epoch > *e) {
                best = Some((grant.epoch, key));
            }
        }
        let Some((epoch, key)) = best else { continue };
        let keys =
            unwind_epochs(&v.vault_id, epoch, key, &log.epoch_chains()).map_err(|e| integrity(&v.vault_id, e))?;
        for (e, k) in keys {
            store.add_vault_key(&v.vault_id, e, k);
        }
        opened.push(v.vault_id.clone());
    }
    Ok(opened)
}

/// Chaves aceitas como âncora para cofres criados por `id`: a atual e as
/// anteriores (da própria conta ou de um contato que trocou de chave).
fn known_keys(trust: &Contacts, me: &str, my_key: &SigningPublicKey, id: &str) -> Vec<SigningPublicKey> {
    if id == me { std::iter::once(my_key.clone()).chain(trust.own_previous()).collect() } else { trust.sign_keys(id) }
}

/// O log de membros de um cofre como está no cache, verificado de novo (sem
/// rede). Serve para mostrar membros e permissões sem esperar um sync.
pub fn cached_members(
    store: &VaultStore,
    vault_id: &str,
    account_id: &str,
    sign: &SigningPublicKey,
) -> Option<MemberLog> {
    let contacts = load_contacts(store);
    let entries: Vec<MemberEntry> = store
        .cache()
        .log_entries_from(vault_id, MEMBERS_LOG, 0)
        .ok()?
        .into_iter()
        .filter_map(|(_, b)| serde_json::from_slice(&b).ok())
        .collect();
    MemberLog::verify_any(&entries, |id| known_keys(&contacts, account_id, sign, id)).ok()
}

impl Syncer {
    pub fn new(api: Api, account_id: &str, sign: SigningSecretKey, kem: XWingSecretKey) -> Self {
        Self {
            api,
            account_id: account_id.to_owned(),
            sign,
            kem,
            trust: Contacts::default(),
            vaults: HashMap::new(),
            checkpoint_every: CHECKPOINT_EVERY,
            server_key: None,
            promotions: Vec::new(),
        }
    }

    pub fn api(&self) -> &Api {
        &self.api
    }

    /// Passa a assinar e a abrir entregas com chaves novas (conta comprometida).
    /// A chave antiga continua ancorando os cofres criados com ela.
    pub fn set_keys(&mut self, sign: SigningSecretKey, kem: XWingSecretKey) {
        self.trust.own_previous_sign_keys.push(self.sign.public_key().as_bytes().to_vec());
        self.sign = sign;
        self.kem = kem;
    }

    /// O log de membros verificado de um cofre (depois de um sync).
    pub fn members(&self, vault_id: &str) -> Option<&MemberLog> {
        self.vaults.get(vault_id).map(|v| &v.members)
    }

    /// Fixa a chave de identidade do servidor: a partir daí toda resposta de
    /// log precisa trazer a cabeça assinada por ela.
    pub fn pin_server_key(&mut self, key: SigningPublicKey) {
        self.server_key = Some(key);
    }

    /// Códigos de integridade dos cofres já verificados.
    pub fn integrity_codes(&self) -> Vec<(String, String)> {
        let mut out: Vec<_> = self
            .vaults
            .iter()
            .map(|(id, v)| (id.clone(), integrity_code(&v.members.current().head_hash, &v.verifier.head_hash)))
            .collect();
        out.sort();
        out
    }

    fn known_keys(&self, account_id: &str) -> Vec<SigningPublicKey> {
        known_keys(&self.trust, &self.account_id, &self.sign.public_key(), account_id)
    }

    /// Uma rodada completa: todos os cofres a que a conta tem acesso.
    pub async fn sync(&mut self, store: &mut VaultStore, now: Timestamp) -> Result<SyncReport, SyncError> {
        let (info, date): (omapasswd_proto::api::InfoResponse, _) = self.api.get_dated("/v1/info").await?;
        if version_lt(CLIENT_VERSION, &info.min_client_version) {
            return Err(SyncError::ClientOutdated { required: info.min_client_version });
        }
        self.trust = load_contacts(store);
        let summaries: Vec<VaultSummary> = self.api.get("/v1/vaults").await?;
        let mut report = SyncReport {
            clock_skew: date.and_then(|d| crate::vault::totp::clock_skew(&d, now)),
            ..SyncReport::default()
        };
        self.forget_unlisted(store, &summaries, &mut report)?;
        for s in &summaries {
            if store.cache().vault(&s.vault_id).is_ok_and(|v| v.frozen) {
                continue;
            }
            match self.sync_vault(store, s, now, &mut report).await {
                Err(SyncError::Integrity { vault, reason }) => {
                    freeze(store, &vault)?;
                    return Err(SyncError::Integrity { vault, reason });
                }
                Err(SyncError::UnknownCreator { vault, creator }) => {
                    report.pending_shares.push(PendingShare { vault_id: vault, creator });
                }
                other => other?,
            }
        }
        report.promotions = std::mem::take(&mut self.promotions);
        Ok(report)
    }

    /// Apaga do cache os cofres que o servidor não lista mais: quem foi
    /// removido deixa de receber o cofre. Cofres criados pela própria conta
    /// ficam, porque um servidor que os escondesse não pode apagar a cópia local.
    fn forget_unlisted(
        &mut self,
        store: &mut VaultStore,
        summaries: &[VaultSummary],
        report: &mut SyncReport,
    ) -> Result<(), SyncError> {
        let listed: HashSet<&str> = summaries.iter().map(|s| s.vault_id.as_str()).collect();
        for v in store.cache().vaults()? {
            if listed.contains(v.vault_id.as_str()) {
                continue;
            }
            let creator = store
                .cache()
                .log_entries_from(&v.vault_id, MEMBERS_LOG, 0)?
                .first()
                .and_then(|(_, b)| serde_json::from_slice::<MemberEntry>(b).ok())
                .map(|e| e.author);
            if creator.as_deref() == Some(self.account_id.as_str()) {
                continue;
            }
            store.delete_vault(&v.vault_id)?;
            self.vaults.remove(&v.vault_id);
            report.removed_vaults.push(v.vault_id);
        }
        Ok(())
    }

    async fn sync_vault(
        &mut self,
        store: &mut VaultStore,
        summary: &VaultSummary,
        now: Timestamp,
        report: &mut SyncReport,
    ) -> Result<(), SyncError> {
        let vault_id = summary.vault_id.as_str();
        self.sync_members(store, vault_id).await?;
        self.sync_keys(store, vault_id, now).await?;
        self.promote_if_orphan(store, vault_id, now).await?;
        self.rotate_if_member_rekeyed(store, vault_id, now).await?;
        let state = self.vaults.get(vault_id).expect("membros sincronizados");
        let head_hash = summary.items.as_ref().map(|h| h.hash.as_slice());
        let head_seq = summary.items.as_ref().map(|h| h.seq).unwrap_or(0);
        state.verifier.check_head(head_seq, head_hash).map_err(|e| integrity(vault_id, e))?;
        report.pulled += self.pull_items(store, vault_id, now, report).await?;
        recover_deletes(store, vault_id)?;
        // Os anexos sobem antes dos itens que os citam, para que outro
        // dispositivo nunca receba um item com anexo que ainda não existe.
        self.upload_attachments(store, vault_id, report).await?;
        report.pushed += self.push(store, vault_id, now, report).await?;
        self.download_attachments(store, vault_id, report).await?;
        Ok(())
    }

    async fn sync_members(&mut self, store: &mut VaultStore, vault_id: &str) -> Result<(), SyncError> {
        let mut all: Vec<MemberEntry> = store
            .cache()
            .log_entries_from(vault_id, MEMBERS_LOG, 0)?
            .into_iter()
            .map(|(_, bytes)| serde_json::from_slice(&bytes).map_err(|e| SyncError::Invalid(e.to_string())))
            .collect::<Result<_, _>>()?;
        let path = match all.last() {
            Some(e) => format!("/v1/vaults/{vault_id}/members?since={}", e.seq),
            None => format!("/v1/vaults/{vault_id}/members"),
        };
        let fresh: MemberEntries = self.api.get(&path).await?;
        let fresh_head = fresh.server_head.clone();
        let fresh: Vec<MemberEntry> = fresh
            .entries
            .iter()
            .map(|b| serde_json::from_slice(&b.0).map_err(|e| SyncError::Invalid(e.to_string())))
            .collect::<Result<_, _>>()?;
        all.extend(fresh.iter().cloned());
        let log = match MemberLog::verify_any(&all, |id| self.known_keys(id)) {
            Ok(log) => log,
            Err(LogError::UnknownCreator) if fresh.len() == all.len() => {
                let creator = all.first().map(|e| e.author.clone()).unwrap_or_default();
                return Err(SyncError::UnknownCreator { vault: vault_id.to_owned(), creator });
            }
            Err(e) => return Err(integrity(vault_id, e)),
        };
        self.check_promotions(vault_id, &fresh).await?;
        if let Some(key) = &self.server_key {
            let head = check_server_head(
                fresh_head.as_ref(),
                key,
                vault_id,
                MEMBERS_LOG,
                log.current().head_seq,
                &log.current().head_hash,
            )
            .map_err(|e| integrity(vault_id, e))?;
            store.cache().put_server_head(
                vault_id,
                MEMBERS_LOG,
                head.seq,
                &serde_json::to_vec(&head).expect("serializa"),
                now_ms(),
            )?;
        }
        for e in &fresh {
            store.cache().append_log(vault_id, MEMBERS_LOG, e.seq, &serde_json::to_vec(e).expect("serializa"))?;
        }
        let verifier = match self.vaults.remove(vault_id) {
            Some(v) => v.verifier,
            None => match store.cache().cursor(vault_id, ITEMS_LOG)? {
                Some(c) => ItemLogVerifier::resume(vault_id, c.seq, c.hash.try_into().unwrap_or([0; 32])),
                None => ItemLogVerifier::new(vault_id),
            },
        };
        self.vaults.insert(vault_id.to_owned(), VaultState { members: log, verifier });
        Ok(())
    }

    async fn sync_keys(&mut self, store: &mut VaultStore, vault_id: &str, _now: Timestamp) -> Result<(), SyncError> {
        let state = self.vaults.get(vault_id).expect("membros");
        let grants: GrantList = self.api.get(&format!("/v1/vaults/{vault_id}/grants")).await?;
        let mut best: Option<(u32, crate::crypto::SymmetricKey)> = None;
        for g in &grants.grants {
            let grant: VaultGrant = serde_json::from_slice(&g.0).map_err(|e| SyncError::Invalid(e.to_string()))?;
            // Guarda a entrega para destravar offline depois.
            store.cache().append_log(vault_id, GRANTS_LOG, grant.epoch as u64, &g.0)?;
            let key = match grant.accept(&state.members, &self.account_id, &self.kem) {
                Ok(key) => key,
                // Entrega válida, mas para uma chave anterior desta conta (depois
                // do fluxo de conta comprometida): espera a próxima rotação.
                Err(crate::vault::grants::GrantError::Open) => continue,
                Err(e) => return Err(integrity(vault_id, e)),
            };
            if best.as_ref().is_none_or(|(e, _)| grant.epoch > *e) {
                best = Some((grant.epoch, key));
            }
        }
        let Some((epoch, key)) = best else {
            // Sem entrega que abra, mas com as chaves já na memória (a troca de
            // chaves acabou de acontecer): segue com elas até o gerente rotacionar.
            if store.current_key(vault_id).is_ok() {
                return Ok(());
            }
            return Err(SyncError::Invalid(format!("sem entrega de chave para o cofre {vault_id}")));
        };
        let keys =
            unwind_epochs(vault_id, epoch, key, &state.members.epoch_chains()).map_err(|e| integrity(vault_id, e))?;
        if store.cache().vault(vault_id).is_err() {
            store.cache().put_vault(&crate::vault::cache::StoredVault {
                vault_id: vault_id.to_owned(),
                name_envelope: None,
                epoch,
                wrapped_key: None,
                frozen: false,
            })?;
        }
        for (e, k) in keys {
            store.add_vault_key(vault_id, e, k);
        }
        if let Some((_, name)) = &state.members.current().name {
            store.set_vault_name_envelope(vault_id, name)?;
        }
        Ok(())
    }

    /// Uma promoção em cofre órfão só vale se os gerentes que ela tira do
    /// cofre de fato não existem mais. Se algum ainda existe, o servidor
    /// mentiu para quem se promoveu, e o cofre congela com alerta.
    async fn check_promotions(&mut self, vault_id: &str, fresh: &[MemberEntry]) -> Result<(), SyncError> {
        for e in fresh {
            let MemberOp::PromoteOnOrphan { departed } = &e.op else { continue };
            if !departed.is_empty() {
                let alive = self.api.lookup(&[], departed).await?;
                if let Some(a) = alive.iter().find(|a| departed.contains(&a.account_id)) {
                    return Err(integrity(
                        vault_id,
                        format!("{} se promoveu a gerente, mas o gerente {} ainda existe", e.author, a.email),
                    ));
                }
            }
            self.promotions.push(Promotion {
                vault_id: vault_id.to_owned(),
                seq: e.seq,
                account_id: e.author.clone(),
                departed: departed.clone(),
            });
        }
        Ok(())
    }

    /// Sem gerente ativo (todos apagados no servidor), o membro de escrita
    /// mais antigo se promove e rotaciona a chave na mesma hora.
    async fn promote_if_orphan(
        &mut self,
        store: &mut VaultStore,
        vault_id: &str,
        now: Timestamp,
    ) -> Result<(), SyncError> {
        let cur = self.vaults[vault_id].members.current().clone();
        match cur.permission(&self.account_id) {
            Some(Permission::Write) => {}
            _ => return Ok(()),
        }
        let managers: Vec<String> = cur.managers().cloned().collect();
        if !managers.is_empty() {
            let alive = self.api.lookup(&[], &managers).await?;
            if alive.iter().any(|a| managers.contains(&a.account_id)) {
                return Ok(());
            }
        }
        let mut after = cur.clone();
        for m in &managers {
            after.members.remove(m);
        }
        if after.oldest_writer() != Some(&self.account_id) {
            return Ok(());
        }
        // A promoção entra no relatório quando o log é relido (`check_promotions`).
        self.change(store, vault_id, now, move |d, key| {
            d.promote_on_orphan(managers.clone())?.rotate(key)?;
            Ok(())
        })
        .await
    }

    /// Um membro trocou as chaves (conta comprometida) depois da última
    /// rotação: quem gerencia rotaciona, porque a chave vigente foi entregue
    /// à chave antiga dele, que pode estar com outra pessoa.
    async fn rotate_if_member_rekeyed(
        &mut self,
        store: &mut VaultStore,
        vault_id: &str,
        now: Timestamp,
    ) -> Result<(), SyncError> {
        let log = &self.vaults[vault_id].members;
        if log.current().permission(&self.account_id) != Some(Permission::Manage) {
            return Ok(());
        }
        let last_rotation = log
            .entries()
            .iter()
            .rev()
            .find(|e| matches!(e.op, MemberOp::RotateEpoch { .. }))
            .map(|e| e.seq)
            .unwrap_or(0);
        let rekeyed = log.entries().iter().any(|e| {
            e.seq > last_rotation && e.author != self.account_id && matches!(e.op, MemberOp::ChangeKeys { .. })
        });
        if !rekeyed {
            return Ok(());
        }
        self.change(store, vault_id, now, |d, key| {
            d.rotate(key)?;
            Ok(())
        })
        .await
    }

    /// Monta, assina e envia uma mudança de membros sobre o estado mais
    /// recente do cofre. Se o servidor recusar por concorrência (outra
    /// mudança ou um item novo entrou), sincroniza o cofre e monta de novo.
    pub async fn change<F>(
        &mut self,
        store: &mut VaultStore,
        vault_id: &str,
        now: Timestamp,
        build: F,
    ) -> Result<(), SyncError>
    where
        F: Fn(&mut Draft, &SymmetricKey) -> Result<(), ShareError>,
    {
        for attempt in 0..4 {
            if attempt > 0 || !self.vaults.contains_key(vault_id) {
                self.sync_members(store, vault_id).await?;
                self.sync_keys(store, vault_id, now).await?;
                let mut ignored = SyncReport::default();
                self.pull_items(store, vault_id, now, &mut ignored).await?;
            }
            let state = &self.vaults[vault_id];
            let key = store.current_key(vault_id)?.1.clone();
            let mut draft = Draft::new(&state.members, &self.account_id, &self.sign, now, state.verifier.head_seq);
            build(&mut draft, &key)?;
            let signed = draft.finish();
            if self.send_changes(vault_id, &signed).await? {
                if let Some((epoch, key)) = signed.new_key {
                    store.add_vault_key(vault_id, epoch, key);
                }
                self.sync_members(store, vault_id).await?;
                self.sync_keys(store, vault_id, now).await?;
                return Ok(());
            }
        }
        Err(SyncError::Invalid("o cofre mudou várias vezes seguidas; tente de novo".into()))
    }

    /// Envia as mudanças; `false` se o servidor recusou por concorrência.
    async fn send_changes(&self, vault_id: &str, signed: &Signed) -> Result<bool, SyncError> {
        let body = MemberChanges {
            entries: signed.entries.iter().map(|e| EncodedBytes(serde_json::to_vec(e).expect("serializa"))).collect(),
            grants: signed.grants.iter().map(|g| EncodedBytes(serde_json::to_vec(g).expect("serializa"))).collect(),
        };
        let r = self.api.post(&format!("/v1/vaults/{vault_id}/changes"), &body).await?;
        if r.status().as_u16() == 409 {
            return Ok(false);
        }
        check(r).await?;
        Ok(true)
    }

    /// Cria um cofre: entrada de criação e entrega da época 0 assinadas pela
    /// conta, e o nome no log. Devolve o id.
    pub async fn create_vault(
        &mut self,
        store: &mut VaultStore,
        name: &str,
        now: Timestamp,
    ) -> Result<String, SyncError> {
        let vault_id = crate::crypto::account::new_id().map_err(|e| SyncError::Invalid(e.to_string()))?;
        let key = SymmetricKey::generate().map_err(|e| SyncError::Invalid(e.to_string()))?;
        let me = self.account_id.clone();
        let genesis = MemberEntry::sign(
            &self.sign,
            &vault_id,
            0,
            [0; 32],
            &me,
            now,
            0,
            MemberOp::Create {
                sign_key: self.sign.public_key().as_bytes().to_vec(),
                kem_key: self.kem.public_key().as_bytes().to_vec(),
            },
        )
        .map_err(|e| SyncError::Invalid(e.to_string()))?;
        let grant = VaultGrant::issue(&self.sign, &me, &me, &self.kem.public_key(), &vault_id, 0, &key)
            .map_err(|e| SyncError::Invalid(e.to_string()))?;
        let body = CreateVaultRequest {
            vault: NewVault {
                vault_id: vault_id.clone(),
                genesis: serde_json::to_vec(&genesis).expect("serializa"),
                grant: serde_json::to_vec(&grant).expect("serializa"),
            },
        };
        check(self.api.post("/v1/vaults", &body).await?).await?;
        store.create_vault(&vault_id, name, key, None)?;
        self.rename_vault(store, &vault_id, name, now).await?;
        Ok(vault_id)
    }

    /// Renomeia um cofre para todos os membros.
    pub async fn rename_vault(
        &mut self,
        store: &mut VaultStore,
        vault_id: &str,
        name: &str,
        now: Timestamp,
    ) -> Result<(), SyncError> {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err(SyncError::Invalid("o cofre precisa de um nome".into()));
        }
        // O nome é cifrado dentro do `change`, já na época mais recente.
        let mut sealed = None;
        for _ in 0..2 {
            if !self.vaults.contains_key(vault_id) {
                self.sync_members(store, vault_id).await?;
                self.sync_keys(store, vault_id, now).await?;
            }
            let (epoch, env) = store.seal_vault_name(vault_id, &name)?;
            sealed = Some((epoch, env));
            let (epoch, env) = sealed.clone().expect("acabou de ser definido");
            match self
                .change(store, vault_id, now, move |d, _| {
                    d.rename(epoch, env.clone())?;
                    Ok(())
                })
                .await
            {
                // A época mudou entre cifrar e enviar: cifra de novo.
                Err(SyncError::Share(ShareError::Log(LogError::Invalid(..)))) => continue,
                other => other?,
            }
            break;
        }
        if let Some((_, env)) = sealed {
            store.set_vault_name_envelope(vault_id, &env)?;
        }
        Ok(())
    }

    /// Baixa, verifica e aplica as entradas novas. Devolve quantas aplicou.
    async fn pull_items(
        &mut self,
        store: &mut VaultStore,
        vault_id: &str,
        now: Timestamp,
        report: &mut SyncReport,
    ) -> Result<usize, SyncError> {
        let since = self.vaults[vault_id].verifier.head_seq;
        let records: ItemRecords = self.api.get(&format!("/v1/vaults/{vault_id}/items?since={since}")).await?;
        let server_head = records.server_head.clone();
        let mut batch = Vec::with_capacity(records.records.len());
        for r in records.records {
            let entry: ItemEntry = serde_json::from_slice(&r.entry).map_err(|e| SyncError::Invalid(e.to_string()))?;
            batch.push((entry, r.envelope));
        }
        let gap = since == 0 && batch.first().is_some_and(|(e, _)| e.seq > 1);
        if gap {
            // Dispositivo novo depois de uma limpeza: verifica pelo checkpoint.
            // Sem checkpoint, o começo do log simplesmente sumiu: omissão.
            let body: CheckpointBody = match self.api.get(&format!("/v1/vaults/{vault_id}/checkpoint")).await {
                Err(SyncError::Server { status: 404, .. }) => {
                    return Err(SyncError::Integrity {
                        vault: vault_id.to_owned(),
                        reason: "o servidor omitiu o começo do log de itens e não tem checkpoint que o cubra".into(),
                    });
                }
                other => other?,
            };
            let cp: Checkpoint =
                serde_json::from_slice(&body.checkpoint).map_err(|e| SyncError::Invalid(e.to_string()))?;
            let (retained, after): (Vec<_>, Vec<_>) = batch.iter().cloned().partition(|(e, _)| e.seq <= cp.seq);
            let state = self.vaults.get_mut(vault_id).expect("membros");
            state.verifier =
                verify_from_checkpoint(&cp, &retained, &after, &state.members).map_err(|e| integrity(vault_id, e))?;
        } else {
            let state = self.vaults.get_mut(vault_id).expect("membros");
            state.verifier.verify(&batch, &state.members).map_err(|e| integrity(vault_id, e))?;
        }
        let state = &self.vaults[vault_id];
        if let Some(key) = &self.server_key {
            let head = check_server_head(
                server_head.as_ref(),
                key,
                vault_id,
                ITEMS_LOG,
                state.verifier.head_seq,
                &state.verifier.head_hash,
            )
            .map_err(|e| integrity(vault_id, e))?;
            store.cache().put_server_head(
                vault_id,
                ITEMS_LOG,
                head.seq,
                &serde_json::to_vec(&head).expect("serializa"),
                now_ms(),
            )?;
        }
        store.cache().set_cursor(
            vault_id,
            ITEMS_LOG,
            &Cursor { seq: state.verifier.head_seq, hash: state.verifier.head_hash.to_vec() },
        )?;
        for (entry, envelope) in &batch {
            store.cache().append_log(vault_id, ITEMS_LOG, entry.seq, &serde_json::to_vec(entry).expect("serializa"))?;
            if apply_remote(store, entry, envelope, now)? {
                report.conflicts += 1;
            }
            // Anexos citados pela versão recebida e que ainda não estão aqui.
            if !entry.deleted
                && let Ok(item) = store.get_item(vault_id, &entry.item_id)
            {
                for a in &item.attachments {
                    if !store.cache().has_attachment(&a.id)? {
                        store.cache().want_attachment(vault_id, &a.id)?;
                    }
                }
            }
        }
        Ok(batch.len())
    }

    /// Envia os anexos gravados aqui. Já existir no servidor conta como
    /// enviado (outra tentativa que não recebeu a resposta). Sem permissão de
    /// escrita, o anexo fica só local e o item, de qualquer modo, é recusado.
    async fn upload_attachments(
        &self,
        store: &mut VaultStore,
        vault_id: &str,
        report: &mut SyncReport,
    ) -> Result<(), SyncError> {
        for (id, envelope) in store.cache().attachments_to_upload(vault_id)? {
            let r = self
                .api
                .http
                .put(format!("{}/v1/vaults/{vault_id}/attachments/{id}", self.api.base))
                .bearer_auth(&self.api.token)
                .body(envelope)
                .send()
                .await?;
            match r.status().as_u16() {
                200..=299 | 409 => {
                    store.cache().mark_attachment_uploaded(&id)?;
                    report.attachments_uploaded += 1;
                }
                403 => {}
                _ => {
                    check(r).await?;
                }
            }
        }
        Ok(())
    }

    /// Baixa os anexos citados por itens recebidos. Um anexo que o servidor
    /// não tem (404) deixa de ser procurado; o item mostra que ele falta.
    async fn download_attachments(
        &self,
        store: &mut VaultStore,
        vault_id: &str,
        report: &mut SyncReport,
    ) -> Result<(), SyncError> {
        for id in store.cache().wanted_attachments(vault_id)? {
            let r = self
                .api
                .http
                .get(format!("{}/v1/vaults/{vault_id}/attachments/{id}", self.api.base))
                .bearer_auth(&self.api.token)
                .send()
                .await?;
            if r.status().as_u16() == 404 {
                store.cache().drop_attachment_want(vault_id, &id)?;
                continue;
            }
            let bytes = check(r).await?.bytes().await?;
            store.cache().put_downloaded_attachment(&id, vault_id, &bytes)?;
            report.attachments_downloaded += 1;
        }
        Ok(())
    }

    /// Publica um checkpoint com as entradas guardadas até a cabeça.
    async fn publish_checkpoint(
        &self,
        store: &mut VaultStore,
        vault_id: &str,
        now: Timestamp,
    ) -> Result<(), SyncError> {
        let entries: Vec<ItemEntry> = store
            .cache()
            .log_entries_from(vault_id, ITEMS_LOG, 0)?
            .into_iter()
            .filter_map(|(_, b)| serde_json::from_slice(&b).ok())
            .collect();
        let cp = Checkpoint::build(&self.sign, &self.account_id, vault_id, &entries, now)
            .map_err(|e| SyncError::Invalid(e.to_string()))?;
        let r = self
            .api
            .post(
                &format!("/v1/vaults/{vault_id}/checkpoints"),
                &CheckpointBody { checkpoint: serde_json::to_vec(&cp).expect("serializa") },
            )
            .await?;
        check(r).await?;
        Ok(())
    }

    /// Envia a versão mais recente de cada item pendente.
    async fn push(
        &mut self,
        store: &mut VaultStore,
        vault_id: &str,
        now: Timestamp,
        report: &mut SyncReport,
    ) -> Result<usize, SyncError> {
        let mut pushed = 0;
        for _round in 0..8 {
            let mut latest: HashMap<String, crate::vault::cache::OutboxEntry> = HashMap::new();
            for e in store.cache().outbox()?.into_iter().filter(|e| e.vault_id == vault_id) {
                latest.insert(e.item_id.clone(), e);
            }
            let Some(entry) = latest.into_values().min_by_key(|e| e.id) else {
                return Ok(pushed);
            };
            // Alteração feita antes de uma rotação: recifra na época vigente,
            // porque o servidor e os outros membros recusam a época encerrada.
            let (current_epoch, _) = store.current_key(vault_id)?;
            let (epoch, envelope) = if entry.epoch < current_epoch {
                let item = store.open_item(vault_id, &entry.item_id, entry.epoch, &entry.envelope)?;
                store.seal_item(vault_id, &item)?
            } else {
                (entry.epoch, entry.envelope.clone())
            };
            let state = self.vaults.get_mut(vault_id).expect("membros");
            let base_rev = store.cache().base(vault_id, &entry.item_id)?.map(|b| b.0).unwrap_or(0);
            let change = ItemChange {
                vault_id: vault_id.to_owned(),
                item_id: entry.item_id.clone(),
                rev: base_rev + 1,
                epoch,
                author: self.account_id.clone(),
                timestamp: now,
                deleted: entry.deleted,
                conflict: false,
                envelope: envelope.clone(),
            };
            let signed = ItemEntry::sign(&self.sign, &change, state.verifier.head_seq + 1, state.verifier.head_hash)
                .map_err(|e| SyncError::Invalid(e.to_string()))?;
            let r = self
                .api
                .post(
                    &format!("/v1/vaults/{vault_id}/items"),
                    &ItemRecord { entry: serde_json::to_vec(&signed).expect("serializa"), envelope: envelope.clone() },
                )
                .await?;
            match r.status().as_u16() {
                201 => {
                    let appended: omapasswd_proto::api::AppendResponse =
                        r.json().await.map_err(|e| SyncError::Invalid(e.to_string()))?;
                    state.verifier.record_own(&signed);
                    state
                        .verifier
                        .verify(&[(signed.clone(), envelope.clone())], &state.members)
                        .map_err(|e| integrity(vault_id, e))?;
                    if let Some(key) = &self.server_key {
                        let head = check_server_head(
                            appended.server_head.as_ref(),
                            key,
                            vault_id,
                            ITEMS_LOG,
                            state.verifier.head_seq,
                            &state.verifier.head_hash,
                        )
                        .map_err(|e| integrity(vault_id, e))?;
                        store.cache().put_server_head(
                            vault_id,
                            ITEMS_LOG,
                            head.seq,
                            &serde_json::to_vec(&head).expect("serializa"),
                            now_ms(),
                        )?;
                    }
                    store.cache().set_cursor(
                        vault_id,
                        ITEMS_LOG,
                        &Cursor { seq: state.verifier.head_seq, hash: state.verifier.head_hash.to_vec() },
                    )?;
                    store.cache().append_log(
                        vault_id,
                        ITEMS_LOG,
                        signed.seq,
                        &serde_json::to_vec(&signed).expect("serializa"),
                    )?;
                    store.cache().dequeue_item(vault_id, &entry.item_id)?;
                    store.cache().set_base(vault_id, &entry.item_id, change.rev, change.epoch, &envelope)?;
                    let head = state.verifier.head_seq;
                    // Um item movido para outro cofre já não está neste.
                    let stored = match store.cache().item(vault_id, &entry.item_id) {
                        Err(CacheError::NotFound) => None,
                        other => Some(other?),
                    };
                    if let Some(mut stored) = stored.filter(|s| s.envelope == entry.envelope) {
                        stored.pending = false;
                        stored.rev = change.rev;
                        stored.epoch = epoch;
                        stored.envelope = envelope.clone();
                        store.cache_mut().put_item(&stored, now, false)?;
                    }
                    pushed += 1;
                    if self.checkpoint_every > 0 && head.is_multiple_of(self.checkpoint_every) {
                        self.publish_checkpoint(store, vault_id, now).await?;
                    }
                }
                409 => {
                    let body: serde_json::Value = r.json().await.map_err(|e| SyncError::Invalid(e.to_string()))?;
                    if body["error"] == "epoch_conflict" {
                        // Houve uma rotação que este cliente ainda não viu.
                        self.sync_members(store, vault_id).await?;
                        self.sync_keys(store, vault_id, now).await?;
                    } else {
                        let _: HeadConflict =
                            serde_json::from_value(body).map_err(|e| SyncError::Invalid(e.to_string()))?;
                    }
                    self.pull_items(store, vault_id, now, report).await?;
                }
                _ => {
                    check(r).await?;
                }
            }
        }
        Ok(pushed)
    }
}

/// Até que `seq` do log de itens as exclusões do cofre já foram conferidas.
pub fn deletes_checked_meta(vault_id: &str) -> String {
    format!("deletes_checked:{vault_id}")
}

/// Aplica as exclusões que estão no log e não no item. Até a 0.9.0 elas eram
/// recebidas e ignoradas, e o cursor já passou delas: só o log guardado aqui
/// ainda as tem. Lê apenas as entradas depois da última conferência.
fn recover_deletes(store: &mut VaultStore, vault_id: &str) -> Result<(), SyncError> {
    let key = deletes_checked_meta(vault_id);
    let checked = store
        .cache()
        .meta(&key)?
        .and_then(|b| std::str::from_utf8(&b).ok().and_then(|s| s.parse::<u64>().ok()))
        .unwrap_or(0);
    let entries = store.cache().log_entries(vault_id, ITEMS_LOG, checked)?;
    let Some(&(head, _)) = entries.last() else { return Ok(()) };
    let mut latest: HashMap<String, Option<Timestamp>> = HashMap::new();
    for (seq, bytes) in &entries {
        match serde_json::from_slice::<ItemEntry>(bytes) {
            Ok(e) => {
                latest.insert(e.item_id, e.deleted.then_some(e.timestamp));
            }
            Err(e) => tracing::warn!(vault_id, seq, "entrada ilegível no log guardado: {e}"),
        }
    }
    let deletes: Vec<_> = latest.into_iter().filter_map(|(id, at)| Some((id, at?))).collect();
    let recovered = store.cache_mut().apply_deletes(vault_id, &deletes, &key, head.to_string().as_bytes())?;
    if recovered > 0 {
        tracing::info!(vault_id, recovered, "exclusões recuperadas do log");
    }
    Ok(())
}

/// Aplica uma entrada remota verificada. Devolve `true` se houve conflito.
fn apply_remote(store: &mut VaultStore, entry: &ItemEntry, envelope: &[u8], now: Timestamp) -> Result<bool, SyncError> {
    let vault_id = &entry.vault_id;
    let item_id = &entry.item_id;
    let deleted_at = entry.deleted.then_some(entry.timestamp);
    let remote = StoredItem {
        vault_id: vault_id.clone(),
        item_id: item_id.clone(),
        rev: entry.rev,
        epoch: entry.epoch,
        envelope: envelope.to_vec(),
        deleted_at,
        pending: false,
    };
    let pending = store.cache().outbox()?.into_iter().any(|o| &o.vault_id == vault_id && &o.item_id == item_id);
    let current = store.cache().item(vault_id, item_id).ok();
    // Mesmo conteúdo: a própria alteração voltando do servidor, que só atualiza
    // a base, ou a exclusão feita em outro dispositivo, que reenvia o envelope
    // sem mudar nada nele. Com algo na fila, vale o que está aqui: a versão
    // salva pode voltar do servidor depois de o usuário já ter apagado o item.
    if let Some(c) = current.as_ref().filter(|c| c.envelope == envelope) {
        store.cache().set_base(vault_id, item_id, entry.rev, entry.epoch, envelope)?;
        if entry.deleted && c.deleted_at.is_none() && !pending {
            store.cache_mut().put_item(&remote, now, false)?;
        }
        return Ok(false);
    }
    if !pending || entry.deleted {
        if !pending {
            store.cache_mut().put_item(&remote, now, entry.conflict)?;
            store.cache().set_base(vault_id, item_id, entry.rev, entry.epoch, envelope)?;
        }
        return Ok(false);
    }

    // Edição local pendente: merge em três vias.
    let local_stored = current.expect("pendente implica item local");
    let local = store.open_item(vault_id, item_id, local_stored.epoch, &local_stored.envelope)?;
    let remote_item = store.open_item(vault_id, item_id, entry.epoch, envelope)?;
    let base_item = match store.cache().base(vault_id, item_id)? {
        Some((_, e, env)) => store.open_item(vault_id, item_id, e, &env)?,
        None => remote_item.clone(),
    };
    let merged = merge::merge(&base_item, &local, &remote_item).map_err(StoreError::from)?;
    // A versão remota vira a atual (arquiva a local; marcada se a local perdeu).
    store.cache_mut().put_item(&remote, now, merged.conflict && !merged.local_won)?;
    store.cache().set_base(vault_id, item_id, entry.rev, entry.epoch, envelope)?;
    store.cache().dequeue_item(vault_id, item_id)?;
    if item::encode(&merged.item) != item::encode(&remote_item) {
        // O resultado do merge é uma edição local nova (arquiva a remota; marcada se ela perdeu).
        let (epoch, sealed) = store.seal_item(vault_id, &merged.item)?;
        store.cache_mut().put_item(
            &StoredItem { envelope: sealed.clone(), epoch, pending: true, rev: entry.rev, ..remote.clone() },
            now,
            merged.conflict && merged.local_won,
        )?;
        store.cache().enqueue(&crate::vault::cache::OutboxEntry {
            id: 0,
            vault_id: vault_id.clone(),
            item_id: item_id.clone(),
            base_rev: Some(entry.rev),
            epoch,
            envelope: sealed,
            deleted: false,
            created_at: now,
        })?;
    }
    Ok(merged.conflict)
}

/// Confere a cabeça assinada pelo servidor contra a cabeça que o cliente
/// acabou de verificar. Uma cabeça mais adiante só quer dizer que chegou algo
/// depois da consulta; atrás, ou igual com outro hash, é adulteração.
pub fn check_server_head(
    encoded: Option<&omapasswd_proto::api::EncodedBytes>,
    key: &SigningPublicKey,
    vault_id: &str,
    log: &str,
    verified_seq: u64,
    verified_hash: &[u8; 32],
) -> Result<crate::crypto::server_identity::SignedHead, String> {
    let encoded = encoded.ok_or("resposta sem a cabeça assinada pelo servidor")?;
    let head: crate::crypto::server_identity::SignedHead =
        serde_json::from_slice(&encoded.0).map_err(|_| "cabeça assinada malformada".to_owned())?;
    head.verify(key).map_err(|_| "cabeça com assinatura inválida".to_owned())?;
    if head.vault_id != vault_id || head.log != log {
        return Err("cabeça assinada de outro cofre ou log".into());
    }
    if head.seq < verified_seq || (head.seq == verified_seq && head.hash.as_slice() != verified_hash.as_slice()) {
        return Err(format!(
            "a cabeça assinada (seq {}) não corresponde ao log verificado (seq {verified_seq})",
            head.seq
        ));
    }
    Ok(head)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn freeze(store: &mut VaultStore, vault_id: &str) -> Result<(), SyncError> {
    if let Ok(mut v) = store.cache().vault(vault_id) {
        v.frozen = true;
        store.cache().put_vault(&v)?;
    }
    Ok(())
}

fn integrity(vault: &str, e: impl std::fmt::Display) -> SyncError {
    SyncError::Integrity { vault: vault.to_owned(), reason: e.to_string() }
}

// ---------------------------------------------------------------------------
// Notificações e consulta periódica
// ---------------------------------------------------------------------------

use std::time::Duration;

use futures_util::StreamExt;

/// Intervalo máximo entre sincronizações quando não há notificação.
pub const POLL_INTERVAL: Duration = Duration::from_secs(300);

/// Por que o laço acordou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wake {
    /// O servidor avisou que este cofre mudou.
    Changed(String),
    /// Passou o intervalo sem aviso.
    Poll,
    /// O canal de notificações não está disponível (proxy derrubando, servidor sem SSE).
    Unavailable,
}

impl Api {
    /// Espera um aviso de cofre alterado por até `timeout`.
    pub async fn wait_for_change(&self, timeout: Duration) -> Wake {
        let request = self
            .http
            .get(format!("{}/v1/events", self.base))
            .bearer_auth(&self.token)
            .header("accept", "text/event-stream")
            .send();
        let fut = async {
            let Ok(response) = request.await else {
                return Wake::Unavailable;
            };
            if !response.status().is_success() {
                return Wake::Unavailable;
            }
            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            while let Some(chunk) = stream.next().await {
                let Ok(chunk) = chunk else {
                    return Wake::Unavailable;
                };
                buffer.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(end) = buffer.find("\n\n") {
                    let event: String = buffer.drain(..end + 2).collect();
                    if let Some(vault) = parse_vault_event(&event) {
                        return Wake::Changed(vault);
                    }
                }
            }
            Wake::Unavailable
        };
        tokio::time::timeout(timeout, fut).await.unwrap_or(Wake::Poll)
    }
}

fn parse_vault_event(block: &str) -> Option<String> {
    let mut is_vault = false;
    let mut data = None;
    for line in block.lines() {
        if let Some(v) = line.strip_prefix("event:") {
            is_vault = v.trim() == "vault";
        } else if let Some(d) = line.strip_prefix("data:") {
            data = Some(d.trim().to_owned());
        }
    }
    if !is_vault {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(&data?).ok()?;
    value.get("vault_id")?.as_str().map(str::to_owned)
}

/// Uma volta do laço de sincronização: espera um aviso (ou o intervalo) e
/// sincroniza. Sem SSE, cai para consulta a cada `poll_interval`.
pub struct SyncLoop {
    pub poll_interval: Duration,
}

impl Default for SyncLoop {
    fn default() -> Self {
        Self { poll_interval: POLL_INTERVAL }
    }
}

impl SyncLoop {
    pub async fn tick(
        &self,
        api: &Api,
        syncer: &mut Syncer,
        store: &mut VaultStore,
        now: impl Fn() -> Timestamp,
    ) -> Result<(Wake, SyncReport), SyncError> {
        let wake = api.wait_for_change(self.poll_interval).await;
        if wake == Wake::Unavailable {
            tokio::time::sleep(self.poll_interval).await;
        }
        let report = syncer.sync(store, now()).await?;
        Ok((wake, report))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_head_must_be_present_signed_and_consistent() {
        use crate::crypto::server_identity::ServerIdentity;
        use omapasswd_proto::api::EncodedBytes;
        let id = ServerIdentity::generate().unwrap();
        let key = id.public_key();
        let enc = |h: &crate::crypto::server_identity::SignedHead| EncodedBytes(serde_json::to_vec(h).unwrap());
        assert!(check_server_head(None, &key, "v", "items", 0, &[0; 32]).is_err(), "sem cabeça é recusado");
        let ok = id.sign_head("v", "items", 3, &[5; 32], 1).unwrap();
        assert!(check_server_head(Some(&enc(&ok)), &key, "v", "items", 3, &[5; 32]).is_ok());
        assert!(check_server_head(Some(&enc(&ok)), &key, "v", "items", 2, &[4; 32]).is_ok(), "cabeça adiante é normal");
        assert!(
            check_server_head(Some(&enc(&ok)), &key, "v", "items", 4, &[6; 32]).is_err(),
            "cabeça atrás é rollback"
        );
        assert!(check_server_head(Some(&enc(&ok)), &key, "v", "items", 3, &[9; 32]).is_err(), "mesma seq, outro hash");
        assert!(check_server_head(Some(&enc(&ok)), &key, "outro", "items", 3, &[5; 32]).is_err());
        let other = ServerIdentity::generate().unwrap();
        assert!(check_server_head(Some(&enc(&ok)), &other.public_key(), "v", "items", 3, &[5; 32]).is_err());
    }

    #[test]
    fn versions_and_integrity_codes() {
        assert!(version_lt("0.1.0", "0.2.0"));
        assert!(version_lt("0.9.9", "1.0.0"));
        assert!(!version_lt("1.0.0", "1.0.0"));
        assert!(!version_lt("1.10.0", "1.9.0"));
        let code = integrity_code(&[1; 32], &[2; 32]);
        assert_eq!(code.len(), 19);
        assert_eq!(code, integrity_code(&[1; 32], &[2; 32]));
        assert_ne!(code, integrity_code(&[1; 32], &[3; 32]));
    }

    #[test]
    fn parses_server_sent_events() {
        let block = "event: vault\ndata: {\"vault_id\":\"abc\",\"log\":\"items\",\"seq\":3}\n\n";
        assert_eq!(parse_vault_event(block), Some("abc".into()));
        assert_eq!(parse_vault_event(": keep-alive\n\n"), None);
        assert_eq!(parse_vault_event("event: other\ndata: {}\n\n"), None);
    }
}
