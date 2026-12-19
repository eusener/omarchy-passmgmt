//! Interfaces que o app implementa em Kotlin.

use std::sync::Arc;

use omapasswd_core::app::Sealer;

use crate::error::FfiError;

/// Sela e abre blobs com uma chave do Android Keystore (D3). O conteúdo
/// aberto é o `device.json` no formato do desktop.
#[uniffi::export(with_foreign)]
pub trait SecretStore: Send + Sync {
    fn seal(&self, plain: Vec<u8>) -> Result<Vec<u8>, FfiError>;
    fn open(&self, sealed: Vec<u8>) -> Result<Vec<u8>, FfiError>;
}

/// Situação do cofre e do sync, para a barra de estado do app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyncStatus {
    Locked,
    Idle,
    Syncing,
    Offline,
    Error,
    /// Este aparelho foi revogado pela conta: o sync parou, nada da fila foi
    /// enviado, e o app oferece sair da conta.
    Revoked,
    /// O servidor exige uma versão mais nova do app.
    UpgradeRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SyncState {
    pub status: SyncStatus,
    /// Hora do último sync completo (ms desde a época Unix).
    pub last_sync_at: Option<i64>,
    pub message: Option<String>,
}

/// Por que o `core` travou o cofre sozinho.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LockReason {
    /// A chave de conta ou a senha mudou em outro dispositivo: a biometria foi
    /// desativada e o app pede a senha mestra.
    UnlockChanged,
}

/// Avisos do `core` para o app, chamados fora da thread principal.
#[uniffi::export(with_foreign)]
pub trait SyncListener: Send + Sync {
    fn on_state(&self, state: SyncState);
    /// Itens mudaram (sync ou edição): o app recarrega as listas.
    fn on_items_changed(&self);
    fn on_locked(&self, reason: LockReason);
}

/// O `SecretStore` do app como o [`Sealer`] do `core`.
#[derive(Clone)]
pub(crate) struct StoreSealer(pub Arc<dyn SecretStore>);

impl Sealer for StoreSealer {
    fn seal(&self, plain: &[u8]) -> std::io::Result<Vec<u8>> {
        self.0.seal(plain.to_vec()).map_err(std::io::Error::other)
    }
    fn open(&self, stored: &[u8]) -> std::io::Result<Vec<u8>> {
        self.0.open(stored.to_vec()).map_err(std::io::Error::other)
    }
}
