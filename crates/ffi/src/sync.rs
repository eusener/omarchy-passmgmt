//! Sincronização com o app aberto (D6): um sync completo ao destravar e o
//! laço que espera os avisos do servidor (SSE), uma alteração local ou o
//! intervalo de consulta. Travar cancela o laço; sem o app aberto e
//! destravado, nada sincroniza.

use std::sync::{Arc, Weak};
use std::time::Duration;

use omapasswd_core::app::{after_sync, device, integrity, now_ms};
use omapasswd_core::sync::Wake;

use crate::client::Client;
use crate::error::FfiError;
use crate::store::{LockReason, SyncState, SyncStatus};

/// Consulta ao servidor mesmo sem aviso.
pub const POLL: Duration = Duration::from_secs(5 * 60);
/// Offline, tenta de novo mais cedo.
const OFFLINE_RETRY: Duration = Duration::from_secs(30);
/// Junta alterações feitas em sequência num sync só.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// Marca, na pasta da conta, de que o servidor recusou este aparelho.
const REVOKED_FILE: &str = "revoked";

impl Client {
    fn state_of(&self, status: SyncStatus, message: Option<String>) -> SyncState {
        SyncState { status, last_sync_at: *self.last_sync.lock().expect("mutex"), message }
    }

    pub(crate) fn emit(&self, status: SyncStatus, message: Option<String>) -> SyncState {
        let state = self.state_of(status, message);
        self.listener.on_state(state.clone());
        state
    }

    pub(crate) fn revoked(&self, account_id: &str) -> bool {
        device::account_dir(&self.root, account_id).join(REVOKED_FILE).exists()
    }

    /// Um sync completo, avisando o app do estado. Se o desbloqueio mudou em
    /// outro dispositivo, a biometria é desativada e o cofre trava. Um
    /// aparelho revogado não tenta mais.
    pub(crate) async fn run_sync(&self) -> Result<SyncState, FfiError> {
        let (id, connector) = {
            let st = self.state.lock().await;
            let acc = st.open.as_ref().ok_or(FfiError::Locked)?;
            (acc.device.account_id.clone(), acc.connector())
        };
        if self.revoked(&id) {
            return Ok(self.emit(SyncStatus::Revoked, None));
        }
        self.emit(SyncStatus::Syncing, None);
        // Conecta sem segurar a conta: com a rede ruim isso leva segundos, e
        // a lista do cofre, logo depois de destravar, esperaria por ele.
        let link = match connector {
            Ok(c) => c.open().await,
            Err(f) => Err(f),
        };
        let mut st = self.state.lock().await;
        // Travou (ou trocou de conta) enquanto conectava.
        let acc = st.open.as_mut().filter(|a| a.device.account_id == id).ok_or(FfiError::Locked)?;
        let synced = match link {
            Ok(link) => acc.sync_over(link).await,
            Err(f) => Err(f),
        };
        let state = match synced {
            Ok(_) => {
                *self.last_sync.lock().expect("mutex") = Some(now_ms());
                let after = after_sync(&self.root, &self.sealer, acc)?;
                if after.unlock_changed {
                    st.open = None;
                    drop(st);
                    self.listener.on_locked(LockReason::UnlockChanged);
                    return Ok(self.emit(SyncStatus::Locked, None));
                }
                // Primeiro sync depois do pareamento por QR: compara as
                // cabeças com as do dispositivo que mostrou o QR.
                integrity::settle_pairing_heads(acc, now_ms());
                drop(st);
                self.listener.on_items_changed();
                self.state_of(SyncStatus::Idle, None)
            }
            Err(f) if f.revoked => {
                let _ = std::fs::write(device::account_dir(&self.root, &id).join(REVOKED_FILE), b"");
                self.state_of(SyncStatus::Revoked, Some(f.message))
            }
            Err(f) if f.outdated.is_some() => self.state_of(SyncStatus::UpgradeRequired, f.outdated),
            Err(f) if f.offline => self.state_of(SyncStatus::Offline, Some(f.message)),
            Err(f) => self.state_of(SyncStatus::Error, Some(f.message)),
        };
        self.listener.on_state(state.clone());
        Ok(state)
    }

    /// Inicia (ou reinicia) o laço, que começa com um sync completo.
    pub(crate) fn start_sync_loop(self: &Arc<Self>) {
        let me: Weak<Self> = Arc::downgrade(self);
        let kick = self.kick.clone();
        let handle = crate::runtime().spawn(async move {
            loop {
                let Some(client) = me.upgrade() else { return };
                let Ok(state) = client.run_sync().await else { return };
                let wait = match state.status {
                    SyncStatus::Locked | SyncStatus::Revoked | SyncStatus::UpgradeRequired => return,
                    SyncStatus::Offline => OFFLINE_RETRY,
                    _ => *client.poll.lock().expect("mutex"),
                };
                let api = if state.status == SyncStatus::Offline {
                    None
                } else {
                    client.state.lock().await.open.as_ref().and_then(|a| a.events_api.clone())
                };
                drop(client);
                let server_changed = async {
                    match api {
                        // Sem canal de avisos, não vira laço apertado: espera o intervalo.
                        Some(api) => {
                            if api.wait_for_change(wait).await == Wake::Unavailable {
                                tokio::time::sleep(wait).await;
                            }
                        }
                        None => std::future::pending::<()>().await,
                    }
                };
                tokio::select! {
                    _ = kick.notified() => tokio::time::sleep(DEBOUNCE).await,
                    _ = server_changed => {}
                    _ = tokio::time::sleep(wait) => {}
                }
            }
        });
        if let Some(old) = self.sync_task.lock().expect("mutex").replace(handle) {
            old.abort();
        }
    }

    pub(crate) fn stop_sync_loop(&self) {
        if let Some(task) = self.sync_task.lock().expect("mutex").take() {
            task.abort();
        }
    }

    /// Uma alteração local: o laço sincroniza logo.
    pub(crate) fn kick_sync(&self) {
        self.kick.notify_one();
    }

    /// Só para testes: encurta o intervalo de consulta.
    pub fn set_poll_interval_for_tests(&self, interval: Duration) {
        *self.poll.lock().expect("mutex") = interval;
    }

    /// Só para testes: o laço está rodando?
    pub fn sync_loop_running(&self) -> bool {
        self.sync_task.lock().expect("mutex").as_ref().is_some_and(|t| !t.is_finished())
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Client {
    /// Sincroniza agora ("Sincronizar agora" e puxar para atualizar).
    pub async fn sync_now(&self) -> Result<SyncState, FfiError> {
        self.run_sync().await
    }

    /// O estado atual, sem rede.
    pub async fn sync_state(&self) -> SyncState {
        let st = self.state.lock().await;
        match st.open.as_ref() {
            None => self.state_of(SyncStatus::Locked, None),
            Some(acc) if self.revoked(&acc.device.account_id) => self.state_of(SyncStatus::Revoked, None),
            Some(_) => self.state_of(SyncStatus::Idle, None),
        }
    }
}
