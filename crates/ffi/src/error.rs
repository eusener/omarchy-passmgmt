//! Erros da borda: um motivo estável por variante, que o Kotlin traduz em
//! mensagens. O texto que acompanha algumas variantes é só para diagnóstico.

use omapasswd_core::app::{AccountError, Error};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    /// E-mail, senha ou Secret Key incorretos (sem dizer qual).
    #[error("credenciais incorretas")]
    BadCredentials,
    /// Senha errada demais: a próxima tentativa só depois da espera.
    #[error("espere {wait_ms} ms")]
    TooSoon { wait_ms: u64 },
    /// Confirme a impressão digital do servidor e chame de novo com ela.
    #[error("confirme a impressão digital {fingerprint}")]
    NeedsConfirmation { fingerprint: String },
    #[error("a impressão digital não confere")]
    FingerprintMismatch,
    #[error("Secret Key em formato inválido")]
    SecretKeyFormat,
    #[error("parâmetros de derivação fracos: {detail}")]
    WeakKdf { detail: String },
    #[error("convite recusado")]
    InviteRejected,
    #[error("e-mail já cadastrado")]
    EmailTaken,
    /// A conta exige chave de segurança para registrar um dispositivo novo.
    #[error("a conta exige chave de segurança")]
    SecondFactorRequired,
    #[error("servidor inacessível: {detail}")]
    Unavailable { detail: String },
    #[error("o servidor respondeu {status}")]
    Server { status: u16 },
    /// Não há conta neste aparelho.
    #[error("nenhuma conta neste aparelho")]
    NoAccount,
    /// O `device.json` não abre (chave do Keystore perdida): entre de novo.
    #[error("arquivo do dispositivo ilegível")]
    DeviceUnreadable,
    /// O cofre está travado.
    #[error("cofre travado")]
    Locked,
    /// O desbloqueio sem senha não vale agora: use a senha mestra.
    #[error("{detail}")]
    PasswordRequired { detail: String },
    #[error("{detail}")]
    NotFound { detail: String },
    #[error("{detail}")]
    Invalid { detail: String },
    #[error("{detail}")]
    ReadOnly { detail: String },
    #[error("{detail}")]
    NeedsPassphrase { detail: String },
    #[error("{detail}")]
    WrongPassphrase { detail: String },
    #[error("{detail}")]
    KeyChanged { detail: String },
    #[error("{detail}")]
    Sync { detail: String },
    /// Falha do `SecretStore` do app.
    #[error("{detail}")]
    Store { detail: String },
    #[error("{detail}")]
    Internal { detail: String },
}

impl FfiError {
    pub fn internal(e: impl std::fmt::Display) -> Self {
        Self::Internal { detail: e.to_string() }
    }
}

impl From<uniffi::UnexpectedUniFFICallbackError> for FfiError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Store { detail: e.reason }
    }
}

impl From<Error> for FfiError {
    fn from(e: Error) -> Self {
        match e {
            Error::NotFound(message) => Self::NotFound { detail: message },
            Error::Invalid(message) => Self::Invalid { detail: message },
            Error::Unavailable(message) => Self::Unavailable { detail: message },
            Error::ReadOnly(message) => Self::ReadOnly { detail: message },
            Error::NeedsPassphrase(message) => Self::NeedsPassphrase { detail: message },
            Error::WrongPassphrase(message) => Self::WrongPassphrase { detail: message },
            Error::KeyChanged(message) => Self::KeyChanged { detail: message },
            Error::Sync(message) => Self::Sync { detail: message },
            Error::Internal(message) => Self::Internal { detail: message },
        }
    }
}

impl From<AccountError> for FfiError {
    fn from(e: AccountError) -> Self {
        match e {
            AccountError::BadCredentials => Self::BadCredentials,
            AccountError::WeakKdf(message) => Self::WeakKdf { detail: message },
            AccountError::SecretKeyFormat(_) => Self::SecretKeyFormat,
            AccountError::NeedsConfirmation { fingerprint } => Self::NeedsConfirmation { fingerprint },
            AccountError::FingerprintMismatch => Self::FingerprintMismatch,
            AccountError::InviteRejected => Self::InviteRejected,
            AccountError::EmailTaken => Self::EmailTaken,
            AccountError::SecondFactorRequired | AccountError::SecurityKey(_) => Self::SecondFactorRequired,
            AccountError::Net(e) => Self::Unavailable { detail: e.to_string() },
            AccountError::Http(e) => Self::Unavailable { detail: e.to_string() },
            AccountError::Server(status) => Self::Server { status },
            AccountError::PasswordRequired(message) => Self::PasswordRequired { detail: message },
            AccountError::Io(e) => Self::internal(e),
            AccountError::Invalid(message) => Self::Internal { detail: message },
        }
    }
}
