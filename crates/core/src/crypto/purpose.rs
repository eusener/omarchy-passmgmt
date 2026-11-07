//! Rótulos de propósito. Cada uso de chave tem um propósito distinto, que entra
//! nos dados autenticados ou na mensagem assinada, para que um texto cifrado ou
//! uma assinatura de um contexto nunca seja aceito em outro.

/// Propósito de um envelope, embrulho de chave ou registro assinado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Purpose {
    Item = 1,
    Attachment = 2,
    VaultKeyGrant = 3,
    EpochChain = 4,
    AccountKey = 5,
    PrivateKeys = 6,
    UnlockMethod = 7,
    Backup = 8,
    DeviceLink = 9,
    ServerTlsAttestation = 10,
    ServerHead = 11,
    ServerKeyRotation = 12,
    DeviceKey = 13,
    LanCompare = 14,
    VaultName = 15,
    MemberLog = 16,
    ItemLog = 17,
    Checkpoint = 18,
    LocalCache = 19,
    AccountKeyChange = 20,
}

impl Purpose {
    /// Todos os propósitos, para validação e testes.
    pub const ALL: [Purpose; 20] = [
        Purpose::Item,
        Purpose::Attachment,
        Purpose::VaultKeyGrant,
        Purpose::EpochChain,
        Purpose::AccountKey,
        Purpose::PrivateKeys,
        Purpose::UnlockMethod,
        Purpose::Backup,
        Purpose::DeviceLink,
        Purpose::ServerTlsAttestation,
        Purpose::ServerHead,
        Purpose::ServerKeyRotation,
        Purpose::DeviceKey,
        Purpose::LanCompare,
        Purpose::VaultName,
        Purpose::MemberLog,
        Purpose::ItemLog,
        Purpose::Checkpoint,
        Purpose::LocalCache,
        Purpose::AccountKeyChange,
    ];

    /// O rótulo textual, usado em HKDF e em mensagens assinadas.
    pub fn label(self) -> &'static str {
        match self {
            Purpose::Item => "item",
            Purpose::Attachment => "attachment",
            Purpose::VaultKeyGrant => "vault-key-grant",
            Purpose::EpochChain => "epoch-chain",
            Purpose::AccountKey => "account-key",
            Purpose::PrivateKeys => "private-keys",
            Purpose::UnlockMethod => "unlock-method",
            Purpose::Backup => "backup",
            Purpose::DeviceLink => "device-link",
            Purpose::ServerTlsAttestation => "server-tls-attestation",
            Purpose::ServerHead => "server-head",
            Purpose::ServerKeyRotation => "server-key-rotation",
            Purpose::DeviceKey => "device-key",
            Purpose::LanCompare => "lan-compare",
            Purpose::VaultName => "vault-name",
            Purpose::MemberLog => "member-log",
            Purpose::ItemLog => "item-log",
            Purpose::Checkpoint => "checkpoint",
            Purpose::LocalCache => "local-cache",
            Purpose::AccountKeyChange => "account-key-change",
        }
    }

    pub fn from_byte(b: u8) -> Option<Purpose> {
        Purpose::ALL.iter().copied().find(|p| *p as u8 == b)
    }
}

/// Prefixo de domínio de todos os rótulos do protocolo v1.
pub const DOMAIN: &str = "omapasswd/v1/";

/// O rótulo completo `omapasswd/v1/<propósito>`.
pub fn domain_label(purpose: Purpose) -> String {
    format!("{DOMAIN}{}", purpose.label())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_round_trip_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for p in Purpose::ALL {
            assert_eq!(Purpose::from_byte(p as u8), Some(p));
            assert!(seen.insert(p.label()));
        }
        assert_eq!(Purpose::from_byte(0), None);
    }
}
