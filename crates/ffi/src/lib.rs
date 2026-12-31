//! Fachada do `omapasswd-core` para os apps móveis.
//!
//! O Kotlin (e, no futuro, o Swift) fala só com o que este crate exporta via
//! UniFFI. Toda a criptografia continua no `core`: aqui ficam só a tradução de
//! tipos e o runtime assíncrono (D2 do design da change `add-android-app`).

uniffi::setup_scaffolding!();

/// O runtime tokio do FFI, para o laço de sync e as tarefas em segundo plano.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::LazyLock<tokio::runtime::Runtime> = std::sync::LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("omapasswd-ffi")
            .enable_all()
            .build()
            .expect("runtime tokio")
    });
    &RUNTIME
}

mod account;
mod client;
mod error;
mod items;
mod qr;
mod store;
mod sync;

pub use account::{
    BreachedItem, DeviceInfo, EmergencyKit, ForkInfo, IntegrityInfo, Member, PendingShare, Permission, Promotion,
    ReusedGroup, ShareOutcome, VaultIntegrity, VaultMembers, WatchtowerReport, WeakItem,
};
pub use client::{
    AccountInfo, BiometricStatus, Client, EnterOutcome, EnterRequest, KitInfo, PairOffer, RegisterRequest,
};
pub use error::FfiError;
pub use items::{
    AttachmentInfo, CardData, CustomFieldRecord, FieldKind, IconHue, IconSymbol, IdentityData, ItemData, ItemIcon,
    ItemKind, ItemRecord, ItemRevision, ItemSummary, LoginUrlRecord, PassphraseOptions, PasswordOptions,
    RecoveryCodeRecord, TotpCode, TotpInfo, TrashedItem, VaultInfo, WifiSecurity, generate_passphrase,
    generate_password, item_icon, parse_totp, password_strength, totp_code,
};
pub use qr::{QrMatrix, qr_matrix};
pub use store::{LockReason, SecretStore, SyncListener, SyncState, SyncStatus};

/// Versão do `omapasswd-core` embutida na biblioteca. Serve de teste de fumaça
/// para conferir que o app carregou a biblioteca nativa certa.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Exemplo de método assíncrono: espera `millis` no runtime tokio do FFI e
/// devolve o valor recebido. Prova que o Kotlin consegue chamar `suspend fun`.
#[uniffi::export(async_runtime = "tokio")]
pub async fn echo_after(millis: u64, value: String) -> String {
    tokio::time::sleep(std::time::Duration::from_millis(millis)).await;
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versao_do_core() {
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
    }

    #[tokio::test]
    async fn eco_assincrono() {
        assert_eq!(echo_after(5, "oi".into()).await, "oi");
    }
}
