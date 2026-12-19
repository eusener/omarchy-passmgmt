//! Desbloqueio sem a senha mestra no celular (biometria).
//!
//! Ao ativar, o `core` gera uma KEK aleatória e grava em disco a chave de
//! conta embrulhada por ela (`biometric.json` na pasta da conta). A KEK volta
//! para o app, que a cifra com uma chave do Keystore liberada só pela
//! biometria. Para destravar, o app devolve a KEK. É o mesmo mecanismo do
//! desbloqueio rápido do desktop, mas persistido, porque o Android encerra o
//! processo do app a qualquer momento.
//!
//! O desbloqueio sem senha deixa de valer depois de 14 dias sem a senha
//! mestra, e quando o sync mostra que o desbloqueio mudou em outro
//! dispositivo ([`super::after_sync`]).

use std::path::Path;

use secrecy::SecretString;
use serde::{Deserialize, Serialize};

use crate::crypto::account::unlock_with_account_key;
use crate::crypto::envelope::Padding;
use crate::crypto::{Envelope, Purpose, SymmetricKey};
use omapasswd_proto::b64;

use super::device::{AccountError, DeviceFile, Sealer, account_dir};
use super::{OpenAccount, now_ms};

const FILE: &str = "biometric.json";

/// Quanto tempo a biometria vale sem a senha mestra.
pub const PASSWORD_MAX_AGE_MS: i64 = 14 * 24 * 60 * 60 * 1000;

#[derive(Serialize, Deserialize)]
struct Stored {
    /// Chave de conta embrulhada pela KEK (base64url).
    envelope: String,
}

fn aad(account_id: &str) -> [&[u8]; 2] {
    [account_id.as_bytes(), b"biometric"]
}

fn path(data_dir: &Path, account_id: &str) -> std::path::PathBuf {
    account_dir(data_dir, account_id).join(FILE)
}

pub fn is_enabled(data_dir: &Path, account_id: &str) -> bool {
    path(data_dir, account_id).is_file()
}

/// A senha mestra foi usada há mais de 14 dias (ou o relógio voltou para antes dela)?
pub fn password_expired(device: &DeviceFile, now: i64) -> bool {
    now < device.password_used_at || now - device.password_used_at >= PASSWORD_MAX_AGE_MS
}

/// Ativa a biometria: confere a senha mestra de novo, anota o uso dela, grava
/// o envelope e devolve a KEK para o app proteger com o Keystore.
pub fn enable(
    data_dir: &Path,
    sealer: &dyn Sealer,
    acc: &mut OpenAccount,
    password: &SecretString,
) -> Result<SymmetricKey, AccountError> {
    acc.device.unlock(password)?;
    let kek = SymmetricKey::generate().map_err(|e| AccountError::Invalid(e.to_string()))?;
    let env = Envelope::seal(
        &kek,
        Purpose::UnlockMethod,
        &aad(&acc.device.account_id),
        acc.unlocked.account_key.expose(),
        Padding::None,
    )
    .map_err(|e| AccountError::Invalid(e.to_string()))?;
    let stored = serde_json::to_vec(&Stored { envelope: b64::encode(env.as_bytes()) }).expect("serializa");
    write_private(&path(data_dir, &acc.device.account_id), &stored)?;
    acc.device.password_used_at = now_ms();
    super::device::save(data_dir, sealer, &acc.device)?;
    Ok(kek)
}

/// Desativa: apaga o envelope. O app apaga a chave do Keystore e a KEK cifrada.
pub fn disable(data_dir: &Path, account_id: &str) -> Result<(), AccountError> {
    match std::fs::remove_file(path(data_dir, account_id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Destrava com a KEK que a biometria liberou, sem rede. Não conta como uso da
/// senha mestra.
pub fn unlock_with_kek(data_dir: &Path, device: &DeviceFile, kek: &SymmetricKey) -> Result<OpenAccount, AccountError> {
    let required = |why: &str| AccountError::PasswordRequired(why.to_owned());
    let bytes = match std::fs::read(path(data_dir, &device.account_id)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(required("a biometria não está ativada: use a senha mestra"));
        }
        Err(e) => return Err(e.into()),
    };
    if password_expired(device, now_ms()) {
        return Err(required("faz 14 dias que a senha mestra não é usada: digite-a para continuar"));
    }
    let stored: Stored = serde_json::from_slice(&bytes).map_err(|e| AccountError::Invalid(e.to_string()))?;
    let env = b64::decode(&stored.envelope).map_err(|_| AccountError::Invalid("envelope da biometria".into()))?;
    let key = Envelope::from_bytes(env)
        .open(kek, Purpose::UnlockMethod, &aad(&device.account_id))
        .map_err(|_| required("a biometria não abriu a conta: use a senha mestra"))?;
    let key = SymmetricKey::from_bytes(
        key.as_slice().try_into().map_err(|_| AccountError::Invalid("envelope da biometria".into()))?,
    );
    let unlocked = unlock_with_account_key(&device.key_record, key)
        .map_err(|_| required("o desbloqueio mudou em outro dispositivo: use a senha mestra"))?;
    let cache = crate::vault::cache::Cache::open(&account_dir(data_dir, &device.account_id).join("cache.db"))
        .map_err(|e| AccountError::Invalid(e.to_string()))?;
    Ok(OpenAccount::open(device.clone(), unlocked, cache))
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), AccountError> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
