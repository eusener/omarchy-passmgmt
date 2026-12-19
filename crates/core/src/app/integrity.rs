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

const PAIRING_HEADS: &str = "pairing_heads";

/// Guarda as cabeças que vieram no pareamento por QR, para comparar depois
/// do primeiro sync (quando este aparelho já tem as suas).
pub fn remember_pairing_heads(acc: &OpenAccount, heads: &[SignedHead]) {
    if !heads.is_empty() {
        let _ = acc.store.cache().set_meta(PAIRING_HEADS, &serde_json::to_vec(heads).expect("serializa"));
    }
}

/// Depois de um sync: compara as cabeças guardadas no pareamento e registra
/// o resultado de cada cofre. Roda uma vez só. Devolve os cofres com fork.
pub fn settle_pairing_heads(acc: &OpenAccount, now: i64) -> Vec<String> {
    let cache = acc.store.cache();
    let Some(heads) = cache
        .meta(PAIRING_HEADS)
        .ok()
        .flatten()
        .filter(|b| !b.is_empty())
        .and_then(|b| serde_json::from_slice::<Vec<SignedHead>>(&b).ok())
    else {
        return Vec::new();
    };
    let _ = cache.set_meta(PAIRING_HEADS, &[]);
    let Ok(server_key) = acc.device.server_key() else { return Vec::new() };
    fork::compare_and_record(cache, &server_key, &heads, now)
        .into_iter()
        .filter(|(_, c)| matches!(c, fork::Comparison::Fork(_)))
        .map(|(v, _)| v)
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
