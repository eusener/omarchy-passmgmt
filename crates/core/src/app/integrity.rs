//! Integridade por cofre: o código curto das cabeças dos logs (o mesmo em
//! todos os dispositivos sincronizados), a última comparação com outro
//! dispositivo e a prova de um fork detectado.

use crate::crypto::server_identity::SignedHead;
use crate::vault::fork::{self, ForkProof};

use super::OpenAccount;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultIntegrity {
    pub vault_id: String,
    /// Código curto da cabeça dos logs de membros e de itens.
    pub code: String,
    pub last_compared: Option<i64>,
    /// Mais de 30 dias sem comparar com outro dispositivo.
    pub needs_comparison: bool,
    /// Fork detectado: o sync do cofre para e o app mostra a prova.
    pub fork: Option<ForkProof>,
    pub frozen: bool,
}

/// A integridade de cada cofre da conta.
pub fn vaults(acc: &OpenAccount, now: i64) -> Vec<VaultIntegrity> {
    let cache = acc.store.cache();
    cache
        .vaults()
        .unwrap_or_default()
        .into_iter()
        .map(|v| {
            let head = |log: &str| {
                cache
                    .latest_server_head(&v.vault_id, log)
                    .ok()
                    .flatten()
                    .and_then(|(_, b, _)| serde_json::from_slice::<SignedHead>(&b).ok())
                    .and_then(|h| <[u8; 32]>::try_from(h.hash.as_slice()).ok())
                    .unwrap_or([0; 32])
            };
            VaultIntegrity {
                code: crate::sync::integrity_code(&head("members"), &head("items")),
                last_compared: fork::last_comparison(cache, &v.vault_id),
                needs_comparison: fork::needs_comparison(cache, &v.vault_id, now),
                fork: fork::fork_proof(cache, &v.vault_id),
                frozen: v.frozen,
                vault_id: v.vault_id,
            }
        })
        .collect()
}

/// A conta tem só este dispositivo (ninguém com quem comparar).
pub fn single_device(acc: &OpenAccount) -> bool {
    acc.store
        .cache()
        .meta("device_count")
        .ok()
        .flatten()
        .and_then(|b| b.try_into().ok())
        .map(u64::from_be_bytes)
        .unwrap_or(1)
        <= 1
}
