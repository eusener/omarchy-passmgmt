//! Watchtower, compartilhamento, dispositivos, Emergency Kit e integridade.
//!
//! As consultas de vazamento e as operações de dispositivo vão à rede sem
//! segurar a conta aberta; o compartilhamento segura, porque o `core` grava o
//! log de membros no mesmo passo.

use std::collections::{BTreeMap, BTreeSet};

use omapasswd_core::app::watchtower as wt;
use omapasswd_core::app::{devices, integrity, now_ms, sharing};
use omapasswd_core::breach::hash_parts;
use omapasswd_core::vault::item::Item;
use omapasswd_core::vault::members::Permission as CorePermission;
use omapasswd_core::vault::watchtower::ItemRef;
use secrecy::SecretString;

use crate::client::Client;
use crate::error::FfiError;
use crate::items::{ItemSummary, summary};

// ---------------------------------------------------------------------------
// Watchtower
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BreachedItem {
    pub item: ItemSummary,
    /// Em quantos vazamentos a senha aparece.
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReusedGroup {
    /// Quantos itens usam a senha, contando os dispensados.
    pub total: u64,
    pub items: Vec<ItemSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WeakItem {
    pub item: ItemSummary,
    /// Força estimada, de 0 a 4.
    pub strength: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WatchtowerReport {
    pub breach_check: bool,
    pub breached: Vec<BreachedItem>,
    pub reused: Vec<ReusedGroup>,
    pub weak: Vec<WeakItem>,
    pub no_2fa: Vec<ItemSummary>,
    pub ignored: Vec<ItemSummary>,
    /// Logins cuja faixa de vazamentos ainda não foi baixada.
    pub unchecked: u64,
    pub last_check: Option<i64>,
    /// A checagem de 7 em 7 dias venceu: o app roda [`Client::watchtower_check`].
    pub check_due: bool,
    /// A checagem pela rede parou no meio (o que veio ficou guardado).
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// Compartilhamento
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Permission {
    Read,
    Write,
    Manage,
}

impl From<CorePermission> for Permission {
    fn from(p: CorePermission) -> Self {
        match p {
            CorePermission::Read => Self::Read,
            CorePermission::Write => Self::Write,
            CorePermission::Manage => Self::Manage,
        }
    }
}

impl From<Permission> for CorePermission {
    fn from(p: Permission) -> Self {
        match p {
            Permission::Read => Self::Read,
            Permission::Write => Self::Write,
            Permission::Manage => Self::Manage,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Member {
    pub account_id: String,
    pub email: String,
    pub permission: Permission,
    pub you: bool,
    pub creator: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Promotion {
    pub vault_id: String,
    pub vault: String,
    pub seq: u64,
    pub email: String,
    pub you: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VaultMembers {
    pub vault_id: String,
    pub members: Vec<Member>,
    pub can_manage: bool,
    pub promotions: Vec<Promotion>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ShareOutcome {
    /// Primeira vez com essa conta: o usuário confere a impressão digital por
    /// outro meio e chama [`Client::share_vault`] de novo com ela.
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
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PendingShare {
    pub vault_id: String,
    pub email: String,
    pub fingerprint: String,
    /// A conta já conferida apresenta outra chave: aceitar é perigoso.
    pub key_changed: bool,
}

// ---------------------------------------------------------------------------
// Dispositivos, Emergency Kit e integridade
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    /// `desktop` ou `mobile`.
    pub kind: String,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EmergencyKit {
    pub account_id: String,
    pub email: String,
    pub server_url: String,
    pub secret_key: String,
    pub server_fingerprint: String,
    /// O texto do QR impresso no Kit.
    pub qr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ForkInfo {
    pub mine_seq: u64,
    pub theirs_seq: u64,
    /// As duas cabeças assinadas, em JSON, para o usuário guardar como prova.
    pub proof: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VaultIntegrity {
    pub vault_id: String,
    pub name: String,
    /// O código curto, igual ao do desktop sincronizado.
    pub code: String,
    pub last_compared: Option<i64>,
    /// Mais de 30 dias sem comparar com outro dispositivo.
    pub needs_comparison: bool,
    pub fork: Option<ForkInfo>,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct IntegrityInfo {
    /// A conta tem só este aparelho: não há com quem comparar.
    pub single_device: bool,
    pub vaults: Vec<VaultIntegrity>,
}

fn find<'a>(all: &'a [(String, Item)], r: &ItemRef) -> Option<&'a Item> {
    all.iter().find(|(v, i)| *v == r.vault_id && i.id == r.id).map(|(_, i)| i)
}

impl Client {
    async fn report(&self, breach_check: bool, error: Option<String>) -> Result<WatchtowerReport, FfiError> {
        let st = self.state.lock().await;
        let acc = st.open.as_ref().ok_or(FfiError::Locked)?;
        let (all, r) = wt::report(acc, breach_check);
        let sum = |r: &ItemRef| find(&all, r).map(|i| summary(acc, &r.vault_id, i));
        Ok(WatchtowerReport {
            breach_check,
            breached: r
                .breached
                .iter()
                .filter_map(|b| Some(BreachedItem { item: sum(&b.item)?, count: b.count }))
                .collect(),
            reused: r
                .reused
                .iter()
                .map(|g| ReusedGroup { total: g.total as u64, items: g.items.iter().filter_map(sum).collect() })
                .collect(),
            weak: r.weak.iter().filter_map(|w| Some(WeakItem { item: sum(&w.item)?, strength: w.strength })).collect(),
            no_2fa: r.no_2fa.iter().filter_map(sum).collect(),
            ignored: r.ignored.iter().filter_map(sum).collect(),
            unchecked: if breach_check { r.unchecked as u64 } else { 0 },
            last_check: wt::last_check(acc),
            check_due: breach_check && wt::weekly_due(acc, now_ms()),
            error,
        })
    }

    async fn ctx(&self) -> Result<omapasswd_core::app::AccountCtx, FfiError> {
        let st = self.state.lock().await;
        Ok(st.open.as_ref().ok_or(FfiError::Locked)?.ctx()?)
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Client {
    /// O relatório só com o que já está no aparelho. Com `breach_check`
    /// desligado (Ajustes), nada aparece como vazado.
    pub async fn watchtower_report(&self, breach_check: bool) -> Result<WatchtowerReport, FfiError> {
        self.report(breach_check, None).await
    }

    /// Baixa as faixas de vazamento que faltam ou venceram (todas, com
    /// `force`) e devolve o relatório. Só prefixos de 5 caracteres do SHA-1
    /// saem do aparelho.
    pub async fn watchtower_check(&self, force: bool) -> Result<WatchtowerReport, FfiError> {
        let now = now_ms();
        let wanted: BTreeSet<String> = {
            let st = self.state.lock().await;
            wt::prefixes_to_fetch(st.open.as_ref().ok_or(FfiError::Locked)?, force, now)
        };
        let http = wt::client()?;
        let mut fetched = BTreeMap::new();
        let mut failure = None;
        for prefix in &wanted {
            match http.range(prefix).await {
                Ok(range) => {
                    fetched.insert(prefix.clone(), range);
                }
                Err(e) => {
                    failure = Some(e.to_string());
                    break;
                }
            }
        }
        {
            let st = self.state.lock().await;
            let acc = st.open.as_ref().ok_or(FfiError::Locked)?;
            let ranges: Vec<_> = fetched.iter().collect();
            wt::store_ranges(acc, &ranges, failure.is_none(), now)?;
        }
        self.report(true, failure).await
    }

    /// A senha que vai ser salva está em algum vazamento? Usa o cache se a
    /// faixa estiver valendo.
    pub async fn check_password(&self, password: String) -> Result<u64, FfiError> {
        let password = zeroize::Zeroizing::new(password);
        let now = now_ms();
        {
            let st = self.state.lock().await;
            if let Some(n) = wt::cached_password_count(st.open.as_ref().ok_or(FfiError::Locked)?, &password, now) {
                return Ok(n);
            }
        }
        let (prefix, suffix) = hash_parts(&password);
        let range = wt::client()?.range(&prefix).await.map_err(|e| FfiError::Unavailable { detail: e.to_string() })?;
        if let Some(acc) = self.state.lock().await.open.as_ref() {
            let _ = wt::range_cache(acc).put(&prefix, &range, now);
        }
        Ok(range.get(suffix.as_str()).copied().unwrap_or(0))
    }

    /// Dispensa (ou volta a mostrar) os alertas de um item até a senha mudar.
    pub async fn watchtower_ignore(&self, vault_id: String, item_id: String, ignored: bool) -> Result<(), FfiError> {
        {
            let mut st = self.state.lock().await;
            wt::ignore(st.open.as_mut().ok_or(FfiError::Locked)?, &vault_id, &item_id, ignored)?;
        }
        self.kick_sync();
        Ok(())
    }

    pub async fn create_vault(&self, name: String) -> Result<String, FfiError> {
        let mut st = self.state.lock().await;
        Ok(sharing::create_vault(st.open.as_mut().ok_or(FfiError::Locked)?, &name).await?)
    }

    pub async fn rename_vault(&self, vault_id: String, name: String) -> Result<(), FfiError> {
        let mut st = self.state.lock().await;
        Ok(sharing::rename_vault(st.open.as_mut().ok_or(FfiError::Locked)?, &vault_id, &name).await?)
    }

    pub async fn vault_members(&self, vault_id: String) -> Result<VaultMembers, FfiError> {
        let mut st = self.state.lock().await;
        let m = sharing::members(st.open.as_mut().ok_or(FfiError::Locked)?, &vault_id).await?;
        Ok(VaultMembers {
            vault_id: m.vault_id,
            can_manage: m.can_manage,
            members: m
                .members
                .into_iter()
                .map(|m| Member {
                    account_id: m.account_id,
                    email: m.email,
                    permission: m.permission.into(),
                    you: m.you,
                    creator: m.creator,
                })
                .collect(),
            promotions: m.promotions.into_iter().filter(|p| !p.dismissed).map(promotion).collect(),
        })
    }

    /// Compartilha com outra conta. Na primeira vez, devolve a impressão
    /// digital para o usuário conferir; com ela confirmada, compartilha.
    pub async fn share_vault(
        &self,
        vault_id: String,
        email: String,
        permission: Permission,
        fingerprint: Option<String>,
    ) -> Result<ShareOutcome, FfiError> {
        let mut st = self.state.lock().await;
        let acc = st.open.as_mut().ok_or(FfiError::Locked)?;
        Ok(match sharing::share(acc, &vault_id, &email, permission.into(), fingerprint.as_deref()).await? {
            sharing::ShareOutcome::NeedsConfirmation { email, fingerprint } => {
                ShareOutcome::NeedsConfirmation { email, fingerprint }
            }
            sharing::ShareOutcome::Shared { email, permission } => {
                ShareOutcome::Shared { email, permission: permission.into() }
            }
        })
    }

    pub async fn set_member_permission(
        &self,
        vault_id: String,
        account_id: String,
        permission: Permission,
    ) -> Result<(), FfiError> {
        let mut st = self.state.lock().await;
        let acc = st.open.as_mut().ok_or(FfiError::Locked)?;
        Ok(sharing::set_permission(acc, &vault_id, &account_id, permission.into()).await?)
    }

    pub async fn remove_member(&self, vault_id: String, account_id: String) -> Result<(), FfiError> {
        let mut st = self.state.lock().await;
        Ok(sharing::remove_member(st.open.as_mut().ok_or(FfiError::Locked)?, &vault_id, &account_id).await?)
    }

    /// Cofres recebidos esperando a conferência de quem compartilhou.
    pub async fn pending_shares(&self) -> Result<Vec<PendingShare>, FfiError> {
        let mut st = self.state.lock().await;
        Ok(sharing::pending(st.open.as_mut().ok_or(FfiError::Locked)?)
            .await?
            .into_iter()
            .map(|p| PendingShare {
                vault_id: p.vault_id,
                email: p.email,
                fingerprint: p.fingerprint,
                key_changed: p.key_changed,
            })
            .collect())
    }

    /// Aceita um cofre recebido, com a impressão digital conferida. Devolve
    /// quantos itens vieram.
    pub async fn accept_share(&self, vault_id: String, fingerprint: String) -> Result<u64, FfiError> {
        let n = {
            let mut st = self.state.lock().await;
            sharing::accept(st.open.as_mut().ok_or(FfiError::Locked)?, &vault_id, &fingerprint).await?
        };
        self.listener.on_items_changed();
        Ok(n as u64)
    }

    /// A impressão digital desta conta, para quem vai compartilhar conferir.
    pub async fn own_fingerprint(&self) -> Result<String, FfiError> {
        let st = self.state.lock().await;
        Ok(sharing::own_fingerprint(st.open.as_ref().ok_or(FfiError::Locked)?))
    }

    /// Avisos de cofres que ficaram sem quem gerencie e passaram a outro membro.
    pub async fn promotions(&self) -> Result<Vec<Promotion>, FfiError> {
        let st = self.state.lock().await;
        Ok(sharing::active_promotions(st.open.as_ref().ok_or(FfiError::Locked)?).into_iter().map(promotion).collect())
    }

    pub async fn dismiss_promotion(&self, vault_id: String, seq: u64) -> Result<(), FfiError> {
        let st = self.state.lock().await;
        sharing::dismiss_promotion(st.open.as_ref().ok_or(FfiError::Locked)?, &vault_id, seq);
        Ok(())
    }

    pub async fn devices(&self) -> Result<Vec<DeviceInfo>, FfiError> {
        let ctx = self.ctx().await?;
        Ok(devices::list(&ctx)
            .await?
            .into_iter()
            .map(|d| DeviceInfo {
                device_id: d.device_id,
                name: d.name,
                kind: d.kind,
                created_at: d.created_at,
                last_seen_at: d.last_seen_at,
                current: d.current,
            })
            .collect())
    }

    /// Revoga outro dispositivo. Devolve `true` quando ele foi perdido ou
    /// roubado: o app recomenda o fluxo de conta comprometida no desktop.
    pub async fn revoke_device(&self, device_id: String, lost_or_stolen: bool) -> Result<bool, FfiError> {
        let ctx = self.ctx().await?;
        devices::revoke(&ctx, &device_id, lost_or_stolen).await?;
        Ok(lost_or_stolen)
    }

    /// O Emergency Kit, só com a senha mestra conferida de novo.
    pub async fn emergency_kit(&self, password: String) -> Result<EmergencyKit, FfiError> {
        let device = self.device()?;
        let password = SecretString::from(password);
        let kit = tokio::task::spawn_blocking(move || devices::Kit::with_password(&device, &password))
            .await
            .map_err(FfiError::internal)??;
        Ok(EmergencyKit {
            qr: kit.qr(),
            account_id: kit.account_id,
            email: kit.email,
            server_url: kit.server_url,
            secret_key: kit.secret_key,
            server_fingerprint: kit.server_fingerprint,
        })
    }

    pub async fn integrity(&self) -> Result<IntegrityInfo, FfiError> {
        let st = self.state.lock().await;
        let acc = st.open.as_ref().ok_or(FfiError::Locked)?;
        Ok(IntegrityInfo {
            single_device: integrity::single_device(acc),
            vaults: integrity::vaults(acc, now_ms())
                .into_iter()
                .map(|v| VaultIntegrity {
                    name: omapasswd_core::app::items::vault_name(acc, &v.vault_id),
                    fork: v.fork.map(|p| ForkInfo {
                        mine_seq: p.mine.seq,
                        theirs_seq: p.theirs.seq,
                        proof: serde_json::to_string(&p).unwrap_or_default(),
                    }),
                    vault_id: v.vault_id,
                    code: v.code,
                    last_compared: v.last_compared,
                    needs_comparison: v.needs_comparison,
                    frozen: v.frozen,
                })
                .collect(),
        })
    }

    /// Quantas alterações estão na fila, ainda não enviadas ao servidor: o
    /// "Sair da conta" avisa que elas seriam perdidas.
    pub async fn pending_changes(&self) -> Result<u64, FfiError> {
        let st = self.state.lock().await;
        let acc = st.open.as_ref().ok_or(FfiError::Locked)?;
        Ok(acc.store.cache().outbox().map_err(FfiError::internal)?.len() as u64)
    }
}

fn promotion(p: sharing::Promotion) -> Promotion {
    Promotion { vault_id: p.vault_id, vault: p.vault, seq: p.seq, email: p.email, you: p.you }
}
