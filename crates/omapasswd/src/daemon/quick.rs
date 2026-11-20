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

/// O polkit aceita a digital (pam_fprintd no `/etc/pam.d/polkit-1`, como o
/// `omarchy setup security fingerprint` deixa) e o usuário tem um dedo
/// cadastrado no fprintd? Com isso, a tela de desbloqueio oferece a digital.
/// A consulta ao fprintd fica guardada por 30 s (o status é consultado sempre).
pub fn fingerprint_ready() -> bool {
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, v)) = *cache
        && at.elapsed() < Duration::from_secs(30)
    {
        return v;
    }
    let v = polkit_uses_fingerprint(&std::fs::read_to_string("/etc/pam.d/polkit-1").unwrap_or_default())
        && std::env::var("USER").ok().is_some_and(|user| {
            std::process::Command::new("fprintd-list")
                .arg(&user)
                .output()
                .is_ok_and(|o| o.status.success() && has_enrolled_finger(&String::from_utf8_lossy(&o.stdout)))
        });
    *cache = Some((Instant::now(), v));
    v
}

/// Uma linha `auth` ativa com pam_fprintd.so.
pub fn polkit_uses_fingerprint(pam: &str) -> bool {
    pam.lines().map(str::trim).any(|l| !l.starts_with('#') && l.starts_with("auth") && l.contains("pam_fprintd.so"))
}

/// A saída do `fprintd-list` lista os dedos como ` - #0: right-index-finger`.
pub fn has_enrolled_finger(out: &str) -> bool {
    out.lines().any(|l| l.trim_start().starts_with("- #"))
}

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

#[cfg(test)]
mod fingerprint_tests {
    use super::*;

    #[test]
    fn detects_fingerprint_in_polkit_pam_and_enrolled_fingers() {
        let omarchy = "auth      [success=1 default=ignore] pam_exec.so quiet /usr/bin/omarchy-hw-laptop-closed\n\
                       auth      sufficient pam_fprintd.so\nauth include system-auth\n";
        assert!(polkit_uses_fingerprint(omarchy));
        assert!(!polkit_uses_fingerprint("#auth sufficient pam_fprintd.so\nauth include system-auth\n"));
        assert!(!polkit_uses_fingerprint(""));
        let enrolled = "found 1 devices\nDevice at /net/reactivated/Fprint/Device/0\n\
                        Fingerprints for user ana on Goodix (press):\n - #0: right-index-finger\n";
        assert!(has_enrolled_finger(enrolled));
        assert!(!has_enrolled_finger("found 1 devices\nUser ana has no fingers enrolled for Goodix.\n"));
    }
}
