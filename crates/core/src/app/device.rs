//! O arquivo `device.json` de cada conta deste dispositivo e o desbloqueio
//! offline com a senha mestra.
//!
//! ```text
//! <data_dir>/<account_id>/device.json   servidor, e-mail, Secret Key, chave do servidor fixada,
//!                                        key_record em cache, token de sessão cifrado
//! <data_dir>/<account_id>/cache.db       cache local (só texto cifrado)
//! <data_dir>/CACHEDIR.TAG                para ferramentas de backup pularem a pasta
//! ```
//!
//! A Secret Key fica no dispositivo (modo 0600). O arquivo passa por um
//! [`Sealer`]: no desktop ele é gravado como está ([`PlainSealer`]); no
//! celular, selado pelo Keystore do Android. Sozinha ela não decifra nada:
//! falta a senha mestra. O token de sessão e a chave do dispositivo ficam
//! cifrados com uma chave local derivada das chaves privadas da conta, então
//! só servem depois do desbloqueio, e continuam abrindo quando outro
//! dispositivo troca a chave de conta (remoção de um método de desbloqueio).

use std::path::{Path, PathBuf};

use crate::crypto::account::{AccountKeyRecord, UnlockedAccount, unlock_with_password};
use crate::crypto::envelope::Padding;
use crate::crypto::kdf::SecretKey;
use crate::crypto::sign::SigningPublicKey;
use crate::crypto::{Envelope, Purpose};
use crate::net;
use omapasswd_proto::b64;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};

pub use super::now_ms;

/// O que o dispositivo guarda sobre uma conta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceFile {
    pub server_url: String,
    pub email: String,
    pub account_id: String,
    pub device_id: String,
    /// Secret Key no formato de exibição.
    pub secret_key: String,
    /// Chave de identidade do servidor fixada (base64url).
    pub server_identity: String,
    /// `AccountKeyRecord` em cache, para destravar sem rede.
    pub key_record: AccountKeyRecord,
    /// Token de sessão cifrado com a chave local da conta (base64url).
    pub session_token: String,
    /// Quando a senha mestra foi usada pela última vez (regra dos 14 dias).
    #[serde(default)]
    pub password_used_at: i64,
    /// Chave de assinatura deste dispositivo, cifrada com a chave local da conta (base64url).
    #[serde(default)]
    pub device_key: String,
    /// Certificado da chave do dispositivo, emitido pela conta.
    #[serde(default)]
    pub device_certificate: Option<crate::crypto::device::DeviceCertificate>,
}

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    /// A mesma mensagem para senha errada, Secret Key errada e e-mail
    /// inexistente: não revela qual segredo falhou.
    #[error("e-mail, senha ou Secret Key incorretos")]
    BadCredentials,
    /// Parâmetros públicos (anteriores à autenticação): dizer o motivo não
    /// revela nada sobre a senha ou a Secret Key.
    #[error(
        "o servidor pediu parâmetros de derivação abaixo do mínimo seguro ({0}); isso pode ser um ataque para facilitar a quebra da senha"
    )]
    WeakKdf(String),
    #[error("Secret Key em formato inválido: {0}")]
    SecretKeyFormat(String),
    #[error("confirme a impressão digital do servidor: {fingerprint}")]
    NeedsConfirmation { fingerprint: String },
    #[error("a impressão digital confirmada não é a do servidor")]
    FingerprintMismatch,
    #[error("convite inválido, expirado ou já usado")]
    InviteRejected,
    #[error("já existe uma conta com esse e-mail")]
    EmailTaken,
    #[error(
        "esta conta exige a chave de segurança para registrar um dispositivo novo: conecte a chave e informe o PIN"
    )]
    SecondFactorRequired,
    #[error("{0}")]
    SecurityKey(crate::crypto::fido::FidoError),
    #[error(transparent)]
    Net(#[from] net::NetError),
    #[error("rede: {0}")]
    Http(#[from] reqwest::Error),
    #[error("servidor respondeu {0}")]
    Server(u16),
    #[error("arquivo da conta: {0}")]
    Io(#[from] std::io::Error),
    #[error("arquivo da conta inválido: {0}")]
    Invalid(String),
    /// O desbloqueio sem senha não vale agora (desativado, 14 dias sem a
    /// senha ou desbloqueio mudado em outro dispositivo): use a senha mestra.
    #[error("{0}")]
    PasswordRequired(String),
}

/// Como o `device.json` é gravado no disco. O conteúdo aberto é sempre o JSON
/// do [`DeviceFile`], no mesmo formato em todas as plataformas.
pub trait Sealer: Send + Sync {
    fn seal(&self, plain: &[u8]) -> std::io::Result<Vec<u8>>;
    fn open(&self, stored: &[u8]) -> std::io::Result<Vec<u8>>;
}

/// Grava o arquivo como está, protegido só pelo modo 0600 (desktop).
pub struct PlainSealer;

impl Sealer for PlainSealer {
    fn seal(&self, plain: &[u8]) -> std::io::Result<Vec<u8>> {
        Ok(plain.to_vec())
    }
    fn open(&self, stored: &[u8]) -> std::io::Result<Vec<u8>> {
        Ok(stored.to_vec())
    }
}

/// Rótulo da chave local que sela o token e a chave do dispositivo.
const LOCAL_SEAL: &str = "device-file";

/// Pasta de uma conta.
pub fn account_dir(data_dir: &Path, account_id: &str) -> PathBuf {
    data_dir.join(account_id)
}

/// Lê o `device.json` de uma pasta de conta.
pub fn load(dir: &Path, sealer: &dyn Sealer) -> Result<DeviceFile, AccountError> {
    let stored = std::fs::read(dir.join("device.json"))?;
    let plain = sealer.open(&stored)?;
    serde_json::from_slice(&plain).map_err(|e| AccountError::Invalid(e.to_string()))
}

/// Contas já configuradas neste dispositivo. Pastas que não abrem (selagem
/// perdida, arquivo corrompido) ficam de fora.
pub fn load_all(data_dir: &Path, sealer: &dyn Sealer) -> Vec<DeviceFile> {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return Vec::new();
    };
    let mut out: Vec<DeviceFile> = entries.flatten().filter_map(|e| load(&e.path(), sealer).ok()).collect();
    out.sort_by(|a, b| a.email.cmp(&b.email));
    out
}

/// Grava o `device.json` de forma atômica, modo 0600, e o `CACHEDIR.TAG`.
pub fn save(data_dir: &Path, sealer: &dyn Sealer, device: &DeviceFile) -> Result<(), AccountError> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    std::fs::create_dir_all(data_dir)?;
    std::fs::set_permissions(data_dir, std::fs::Permissions::from_mode(0o700))?;
    let tag = data_dir.join("CACHEDIR.TAG");
    if !tag.exists() {
        std::fs::write(
            &tag,
            "Signature: 8a477f597d28d172789f06886806bc55\n# omapasswd: cache cifrado e Secret Key deste dispositivo.\n# Não inclua esta pasta em backups do home: use o backup do próprio omapasswd.\n",
        )?;
    }
    let dir = account_dir(data_dir, &device.account_id);
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let path = dir.join("device.json");
    let tmp = dir.join("device.json.tmp");
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    let plain = serde_json::to_vec_pretty(device).map_err(|e| AccountError::Invalid(e.to_string()))?;
    f.write_all(&sealer.seal(&plain)?)?;
    f.sync_all()?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

impl DeviceFile {
    pub fn server_key(&self) -> Result<SigningPublicKey, AccountError> {
        let bytes =
            b64::decode(&self.server_identity).map_err(|_| AccountError::Invalid("chave do servidor".into()))?;
        SigningPublicKey::from_bytes(&bytes).map_err(|_| AccountError::Invalid("chave do servidor".into()))
    }

    /// Destrava offline com a senha mestra e a Secret Key guardada.
    pub fn unlock(&self, password: &SecretString) -> Result<UnlockedAccount, AccountError> {
        let sk = SecretKey::parse(&self.secret_key).map_err(|e| AccountError::SecretKeyFormat(e.to_string()))?;
        let (unlocked, _auth) =
            unlock_with_password(&self.key_record, password, &sk).map_err(|_| AccountError::BadCredentials)?;
        Ok(unlocked)
    }

    pub fn session_token(&self, unlocked: &UnlockedAccount) -> Result<String, AccountError> {
        let bytes = b64::decode(&self.session_token).map_err(|_| AccountError::Invalid("token".into()))?;
        let plain = Envelope::from_bytes(bytes)
            .open(&unlocked.local_key(LOCAL_SEAL), Purpose::LocalCache, &[self.account_id.as_bytes(), b"session"])
            .map_err(|_| AccountError::Invalid("token".into()))?;
        String::from_utf8(plain.to_vec()).map_err(|_| AccountError::Invalid("token".into()))
    }
}

pub(crate) fn seal_device_key(
    unlocked: &UnlockedAccount,
    key: &crate::crypto::sign::SigningSecretKey,
) -> Result<String, AccountError> {
    let env = Envelope::seal(
        &unlocked.local_key(LOCAL_SEAL),
        Purpose::DeviceKey,
        &[unlocked.account_id.as_bytes(), b"device-key"],
        key.expose(),
        Padding::None,
    )
    .map_err(|e| AccountError::Invalid(e.to_string()))?;
    Ok(b64::encode(env.as_bytes()))
}

impl DeviceFile {
    /// A chave deste dispositivo, decifrada com a conta destravada.
    pub fn device_signing_key(&self, unlocked: &UnlockedAccount) -> Option<crate::crypto::sign::SigningSecretKey> {
        let bytes = b64::decode(&self.device_key).ok()?;
        let plain = Envelope::from_bytes(bytes)
            .open(&unlocked.local_key(LOCAL_SEAL), Purpose::DeviceKey, &[self.account_id.as_bytes(), b"device-key"])
            .ok()?;
        Some(crate::crypto::sign::SigningSecretKey::from_bytes(plain.as_slice().try_into().ok()?))
    }
}

pub(crate) fn seal_token(unlocked: &UnlockedAccount, token: &str) -> Result<String, AccountError> {
    let env = Envelope::seal(
        &unlocked.local_key(LOCAL_SEAL),
        Purpose::LocalCache,
        &[unlocked.account_id.as_bytes(), b"session"],
        token.as_bytes(),
        Padding::None,
    )
    .map_err(|e| AccountError::Invalid(e.to_string()))?;
    Ok(b64::encode(env.as_bytes()))
}
