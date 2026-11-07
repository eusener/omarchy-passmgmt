//! Desbloqueio rápido pela autenticação do sistema.
//!
//! Depois de um desbloqueio completo (senha mestra ou chave FIDO2), o daemon
//! embrulha a chave de conta de cada conta aberta com uma chave aleatória que
//! existe **só na memória dele**, válida por 12 horas. Destravar rápido é
//! pedir ao polkit (action `dev.omapasswd.unlock`, `auth_self`: senha do
//! usuário ou digital pelo fprintd) e desembrulhar. Reiniciar o daemon ou o
//! sistema perde a chave efêmera, e o próximo desbloqueio volta a exigir a
//! senha mestra ou a chave FIDO2.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use omapasswd_core::crypto::account::{UnlockedAccount, unlock_with_account_key};
use omapasswd_core::crypto::envelope::Padding;
use omapasswd_core::crypto::{Envelope, Purpose, SymmetricKey};

use super::accounts::DeviceFile;

/// Validade do desbloqueio rápido desde o último desbloqueio completo.
pub const QUICK_TTL: Duration = Duration::from_secs(12 * 60 * 60);

/// Quem autoriza o desbloqueio rápido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authorizer {
    /// `pkcheck` com a action `dev.omapasswd.unlock`.
    Polkit,
    /// Resposta fixa, para testes.
    Fixed(bool),
}

impl Authorizer {
    pub async fn authorize(&self) -> bool {
        match self {
            Authorizer::Fixed(v) => *v,
            Authorizer::Polkit => tokio::process::Command::new("pkcheck")
                .args([
                    "--action-id",
                    "dev.omapasswd.unlock",
                    "--process",
                    &std::process::id().to_string(),
                    "--allow-user-interaction",
                ])
                .status()
                .await
                .map(|s| s.success())
                .unwrap_or(false),
        }
    }
}

/// Chaves de conta embrulhadas pela chave efêmera.
pub struct QuickUnlock {
    kek: SymmetricKey,
    wrapped: HashMap<String, (Vec<u8>, DeviceFile)>,
    created: Instant,
    ttl: Duration,
}

impl QuickUnlock {
    /// Embrulha as contas abertas agora.
    pub fn new<'a>(
        open: impl IntoIterator<Item = (&'a DeviceFile, &'a UnlockedAccount)>,
        ttl: Duration,
    ) -> Option<Self> {
        let kek = SymmetricKey::generate().ok()?;
        let mut wrapped = HashMap::new();
        for (device, unlocked) in open {
            let env = Envelope::seal(
                &kek,
                Purpose::UnlockMethod,
                &[device.account_id.as_bytes(), b"quick"],
                unlocked.account_key.expose(),
                Padding::None,
            )
            .ok()?;
            wrapped.insert(device.account_id.clone(), (env.into_bytes(), device.clone()));
        }
        Some(Self { kek, wrapped, created: Instant::now(), ttl })
    }

    pub fn expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.created) >= self.ttl
    }

    /// Desembrulha e destrava as contas.
    pub fn open(&self) -> Vec<(DeviceFile, UnlockedAccount)> {
        self.wrapped
            .iter()
            .filter_map(|(id, (env, device))| {
                let key = Envelope::from_bytes(env.clone())
                    .open(&self.kek, Purpose::UnlockMethod, &[id.as_bytes(), b"quick"])
                    .ok()?;
                let key = SymmetricKey::from_bytes(key.as_slice().try_into().ok()?);
                let unlocked = unlock_with_account_key(&device.key_record, key).ok()?;
                Some((device.clone(), unlocked))
            })
            .collect()
    }
}
