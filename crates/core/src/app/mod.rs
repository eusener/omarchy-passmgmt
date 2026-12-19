//! Orquestração de uma conta neste dispositivo, comum ao daemon do desktop e
//! ao app do celular (via `omapasswd-ffi`): o `device.json`, a entrada no
//! dispositivo, o desbloqueio, o sync e as operações do cofre.
//!
//! Nada aqui depende do sistema operacional além de arquivos: o que muda por
//! plataforma (como o `device.json` é selado) entra por traits.

pub mod account;
pub mod biometric;
pub mod device;
pub mod devices;
pub mod enroll;
pub mod integrity;
pub mod items;
pub mod sharing;
pub mod watchtower;

use std::path::Path;
use std::time::Duration;

use secrecy::SecretString;

pub use account::{AccountCtx, OpenAccount, SyncFailure};
pub use device::{AccountError, DeviceFile, PlainSealer, Sealer};

/// Hora atual em milissegundos desde a época Unix.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Atraso depois de `failures` erros seguidos de senha: nenhum nos dois
/// primeiros, depois 1, 2, 4… até 30 segundos.
pub fn unlock_delay(failures: u32) -> Duration {
    if failures < 3 {
        return Duration::ZERO;
    }
    Duration::from_secs((1u64 << (failures - 3).min(5)).min(30))
}

/// Parâmetros da KDF para contas novas. Os testes de integração usam o piso
/// (`OMAPASSWD_TEST_KDF_FLOOR=1`, só em builds de depuração) para não gastar
/// 128 MiB por cadastro.
pub fn kdf_for_new_accounts() -> crate::crypto::kdf::KdfParams {
    use crate::crypto::kdf::KdfParams;
    if cfg!(debug_assertions) && std::env::var_os("OMAPASSWD_TEST_KDF_FLOOR").is_some() {
        KdfParams::FLOOR
    } else {
        KdfParams::DEFAULT
    }
}

/// Erro de uma operação do cofre, com um motivo estável que cada interface
/// traduz (o daemon em códigos JSON-RPC, o FFI num enum do Kotlin).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Unavailable(String),
    /// Cofre em que a conta só tem permissão de leitura.
    #[error("{0}")]
    ReadOnly(String),
    /// A chave SSH importada é protegida por senha.
    #[error("{0}")]
    NeedsPassphrase(String),
    #[error("{0}")]
    WrongPassphrase(String),
    /// A chave da outra conta mudou desde que o usuário a conferiu.
    #[error("{0}")]
    KeyChanged(String),
    #[error("{0}")]
    Sync(String),
    #[error("{0}")]
    Internal(String),
}

impl Error {
    pub fn internal(e: impl std::fmt::Display) -> Self {
        Self::Internal(e.to_string())
    }
}

/// O que [`after_sync`] fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AfterSync {
    /// A chave de conta foi trocada em outro dispositivo.
    pub key_rotated: bool,
    /// O desbloqueio mudou (chave nova ou senha nova): o envelope da biometria
    /// foi apagado, e o celular trava e pede a senha mestra.
    pub unlock_changed: bool,
}

/// Depois de um sync: grava o registro de chaves adotado e, se o desbloqueio
/// mudou em outro dispositivo, apaga o envelope da biometria.
pub fn after_sync(data_dir: &Path, sealer: &dyn Sealer, acc: &mut OpenAccount) -> Result<AfterSync, AccountError> {
    let mut out = AfterSync::default();
    if let Some(rotated) = acc.record_changed.take() {
        out.key_rotated = rotated;
        device::save(data_dir, sealer, &acc.device)?;
    }
    if std::mem::take(&mut acc.unlock_changed) {
        out.unlock_changed = true;
        biometric::disable(data_dir, &acc.device.account_id)?;
    }
    Ok(out)
}

/// Destrava uma conta com a senha mestra, sem rede: confere a senha contra o
/// registro de chaves guardado, anota a hora do uso da senha (regra dos 14
/// dias da biometria) e abre o cache local. Travar é largar o [`OpenAccount`]:
/// as chaves zeram no `Drop`.
pub fn unlock_with_password(
    data_dir: &Path,
    sealer: &dyn Sealer,
    device: &DeviceFile,
    password: &SecretString,
) -> Result<OpenAccount, AccountError> {
    let unlocked = device.unlock(password)?;
    let cache = crate::vault::cache::Cache::open(&device::account_dir(data_dir, &device.account_id).join("cache.db"))
        .map_err(|e| AccountError::Invalid(e.to_string()))?;
    let mut device = device.clone();
    device.password_used_at = now_ms();
    let _ = device::save(data_dir, sealer, &device);
    Ok(OpenAccount::open(device, unlocked, cache))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::account::{create_account, new_id};
    use crate::crypto::kdf::KdfParams;

    const PASSWORD: &str = "senha mestra de teste";

    /// Um `device.json` de uma conta criada sem servidor.
    fn device() -> DeviceFile {
        let account_id = new_id().unwrap();
        let new = create_account(&account_id, &SecretString::from(PASSWORD), KdfParams::FLOOR).unwrap();
        DeviceFile {
            server_url: "https://exemplo.invalid".into(),
            email: "ana@exemplo.invalid".into(),
            account_id,
            device_id: "dispositivo".into(),
            secret_key: new.secret_key.to_display().to_string(),
            server_identity: String::new(),
            key_record: new.record,
            session_token: String::new(),
            password_used_at: 0,
            device_key: String::new(),
            device_certificate: None,
        }
    }

    /// Selador de teste: inverte os bits, para provar que o arquivo no disco
    /// passa por ele e não é o JSON.
    struct Flip;
    impl Sealer for Flip {
        fn seal(&self, plain: &[u8]) -> std::io::Result<Vec<u8>> {
            Ok(plain.iter().map(|b| !b).collect())
        }
        fn open(&self, stored: &[u8]) -> std::io::Result<Vec<u8>> {
            Ok(stored.iter().map(|b| !b).collect())
        }
    }

    #[test]
    fn destrava_com_a_senha_e_anota_o_uso() {
        let dir = tempfile::tempdir().unwrap();
        let d = device();
        device::save(dir.path(), &PlainSealer, &d).unwrap();
        let open = unlock_with_password(dir.path(), &PlainSealer, &d, &SecretString::from(PASSWORD)).unwrap();
        assert_eq!(open.unlocked.account_id, d.account_id);
        assert!(dir.path().join(&d.account_id).join("cache.db").exists());
        let saved = device::load(&dir.path().join(&d.account_id), &PlainSealer).unwrap();
        assert!(saved.password_used_at > 0, "o uso da senha fica gravado");
    }

    #[test]
    fn senha_errada_nao_destrava() {
        let dir = tempfile::tempdir().unwrap();
        let d = device();
        device::save(dir.path(), &PlainSealer, &d).unwrap();
        let r = unlock_with_password(dir.path(), &PlainSealer, &d, &SecretString::from("outra senha"));
        assert!(matches!(r, Err(AccountError::BadCredentials)));
        let saved = device::load(&dir.path().join(&d.account_id), &PlainSealer).unwrap();
        assert_eq!(saved.password_used_at, 0, "tentativa errada não conta como uso da senha");
    }

    #[test]
    fn travar_e_largar_a_conta_e_destravar_de_novo_pede_a_senha() {
        let dir = tempfile::tempdir().unwrap();
        let d = device();
        device::save(dir.path(), &PlainSealer, &d).unwrap();
        let open = unlock_with_password(dir.path(), &PlainSealer, &d, &SecretString::from(PASSWORD)).unwrap();
        drop(open);
        // Nada da conta aberta sobrevive: só a senha destrava de novo.
        assert!(unlock_with_password(dir.path(), &PlainSealer, &d, &SecretString::from("x")).is_err());
        assert!(unlock_with_password(dir.path(), &PlainSealer, &d, &SecretString::from(PASSWORD)).is_ok());
    }

    #[test]
    fn device_json_passa_pelo_selador() {
        let dir = tempfile::tempdir().unwrap();
        let d = device();
        device::save(dir.path(), &Flip, &d).unwrap();
        let stored = std::fs::read(dir.path().join(&d.account_id).join("device.json")).unwrap();
        assert!(serde_json::from_slice::<DeviceFile>(&stored).is_err(), "no disco fica o selado");
        assert_eq!(device::load_all(dir.path(), &Flip), vec![d.clone()]);
        // Com a selagem perdida, a conta não abre e fica de fora da lista.
        assert!(device::load_all(dir.path(), &PlainSealer).is_empty());
    }

    #[test]
    fn curva_de_atraso() {
        assert_eq!(unlock_delay(0), Duration::ZERO);
        assert_eq!(unlock_delay(1), Duration::ZERO);
        assert_eq!(unlock_delay(2), Duration::ZERO);
        let secs: Vec<u64> = (3..=9).map(|f| unlock_delay(f).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 8, 16, 30, 30]);
        assert_eq!(unlock_delay(u32::MAX), Duration::from_secs(30));
    }
}
