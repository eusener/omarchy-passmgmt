//! Detecção de bifurcação (fork) pela comparação de cabeças assinadas.
//!
//! Dois dispositivos da conta comparam, fora do servidor, as cabeças que o
//! servidor assinou para cada cofre:
//!
//! - mesma sequência e mesmo hash: consistente;
//! - mesma sequência e hash diferente: fork;
//! - sequências diferentes: quem tem a maior mostra as entradas
//!   intermediárias, e o outro confere se elas estendem a sua cabeça; se não
//!   estendem, é fork.
//!
//! As duas cabeças, assinadas pela chave do servidor, são a prova: o servidor
//! não consegue negar que mostrou versões diferentes.

use serde::{Deserialize, Serialize};

use super::cache::Cache;
use super::itemlog::ItemEntry;
use crate::crypto::server_identity::SignedHead;
use crate::crypto::sign::SigningPublicKey;

/// Comparações velhas: depois disto o app sugere conferir.
pub const COMPARE_STALE_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// Resultado de uma comparação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Comparison {
    Consistent,
    /// Faltam as entradas entre `from` (exclusiva) e `to` (inclusiva) para decidir.
    NeedEntries {
        from: u64,
        to: u64,
    },
    Fork(Box<ForkProof>),
}

/// Prova de fork: duas cabeças assinadas incompatíveis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForkProof {
    pub mine: SignedHead,
    pub theirs: SignedHead,
}

/// Erros que impedem comparar (não são fork).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompareError {
    #[error("cabeça com assinatura inválida")]
    BadSignature,
    #[error("cabeças de cofres ou logs diferentes")]
    Mismatch,
}

/// Compara a cabeça deste dispositivo com a do outro. Se as sequências forem
/// diferentes, `between` são as entradas do lado mais adiantado, da seguinte à
/// cabeça menor até a maior.
pub fn compare(
    server_key: &SigningPublicKey,
    mine: &SignedHead,
    theirs: &SignedHead,
    between: Option<&[ItemEntry]>,
) -> Result<Comparison, CompareError> {
    mine.verify(server_key)
        .map_err(|_| CompareError::BadSignature)?;
    theirs
        .verify(server_key)
        .map_err(|_| CompareError::BadSignature)?;
    if mine.vault_id != theirs.vault_id || mine.log != theirs.log {
        return Err(CompareError::Mismatch);
    }
    let fork = || {
        Comparison::Fork(Box::new(ForkProof {
            mine: mine.clone(),
            theirs: theirs.clone(),
        }))
    };
    if mine.seq == theirs.seq {
        return Ok(if mine.hash == theirs.hash {
            Comparison::Consistent
        } else {
            fork()
        });
    }
    let (low, high) = if mine.seq < theirs.seq {
        (mine, theirs)
    } else {
        (theirs, mine)
    };
    let Some(entries) = between else {
        return Ok(Comparison::NeedEntries {
            from: low.seq,
            to: high.seq,
        });
    };
    let expected: Vec<u64> = (low.seq + 1..=high.seq).collect();
    if entries.iter().map(|e| e.seq).collect::<Vec<_>>() != expected {
        return Ok(Comparison::NeedEntries {
            from: low.seq,
            to: high.seq,
        });
    }
    let mut prev = low.hash.clone();
    for e in entries {
        if e.prev_hash.as_slice() != prev.as_slice() {
            return Ok(fork());
        }
        prev = e.hash().to_vec();
    }
    Ok(if prev == high.hash {
        Comparison::Consistent
    } else {
        fork()
    })
}

/// Congela o cofre e guarda a prova; o app mostra o alerta com as duas cabeças.
pub fn record_fork(cache: &Cache, proof: &ForkProof) -> Result<(), super::cache::CacheError> {
    let vault_id = &proof.mine.vault_id;
    cache.set_meta(
        &format!("fork:{vault_id}"),
        &serde_json::to_vec(proof).expect("serializa"),
    )?;
    if let Ok(mut v) = cache.vault(vault_id) {
        v.frozen = true;
        cache.put_vault(&v)?;
    }
    Ok(())
}

pub fn fork_proof(cache: &Cache, vault_id: &str) -> Option<ForkProof> {
    cache
        .meta(&format!("fork:{vault_id}"))
        .ok()
        .flatten()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

/// Registra uma comparação bem-sucedida.
pub fn record_comparison(
    cache: &Cache,
    vault_id: &str,
    now: i64,
) -> Result<(), super::cache::CacheError> {
    cache.set_meta(&format!("compared:{vault_id}"), &now.to_be_bytes())
}

pub fn last_comparison(cache: &Cache, vault_id: &str) -> Option<i64> {
    cache
        .meta(&format!("compared:{vault_id}"))
        .ok()
        .flatten()
        .and_then(|b| b.try_into().ok())
        .map(i64::from_be_bytes)
}

/// Se o app deve sugerir uma conferência (nunca comparado, ou há mais de 30 dias).
pub fn needs_comparison(cache: &Cache, vault_id: &str, now: i64) -> bool {
    last_comparison(cache, vault_id).is_none_or(|t| now - t > COMPARE_STALE_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::server_identity::ServerIdentity;
    use crate::vault::cache::StoredVault;
    use crate::vault::itemlog::ItemChange;
    use crate::vault::members::tests::Person;

    fn chain(by: &Person, items: &[&str]) -> Vec<ItemEntry> {
        let mut out: Vec<ItemEntry> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let change = ItemChange {
                vault_id: "v".into(),
                item_id: (*item).into(),
                rev: 1,
                epoch: 0,
                author: by.id.clone(),
                timestamp: i as i64,
                deleted: false,
                conflict: false,
                envelope: item.as_bytes().to_vec(),
            };
            let prev = out.last().map(|e| e.hash()).unwrap_or([0; 32]);
            out.push(ItemEntry::sign(&by.key, &change, i as u64 + 1, prev).unwrap());
        }
        out
    }

    fn head(server: &ServerIdentity, e: &ItemEntry) -> SignedHead {
        server.sign_head("v", "items", e.seq, &e.hash(), 1).unwrap()
    }

    #[test]
    fn equal_heads_and_extensions_are_consistent() {
        let server = ServerIdentity::generate().unwrap();
        let ana = Person::new("ana");
        let log = chain(&ana, &["a", "b", "c", "d"]);
        let key = server.public_key();
        assert_eq!(
            compare(&key, &head(&server, &log[3]), &head(&server, &log[3]), None).unwrap(),
            Comparison::Consistent
        );
        let (h1, h3) = (head(&server, &log[1]), head(&server, &log[3]));
        assert_eq!(
            compare(&key, &h1, &h3, None).unwrap(),
            Comparison::NeedEntries { from: 2, to: 4 }
        );
        assert_eq!(
            compare(&key, &h1, &h3, Some(&log[2..4])).unwrap(),
            Comparison::Consistent
        );
        assert_eq!(
            compare(&key, &h3, &h1, Some(&log[2..4])).unwrap(),
            Comparison::Consistent
        );
    }

    #[test]
    fn adversarial_server_forking_the_vault_is_detected_frozen_and_proven() {
        let server = ServerIdentity::generate().unwrap();
        let key = server.public_key();
        let ana = Person::new("ana");
        // O servidor mostra ao desktop a, b, c e ao notebook a, b', c'.
        let desktop = chain(&ana, &["a", "b", "c"]);
        let mut laptop = chain(&ana, &["a", "x", "y"]);
        let mine = head(&server, &desktop[2]);
        let theirs = head(&server, &laptop[2]);
        let Comparison::Fork(proof) = compare(&key, &mine, &theirs, None).unwrap() else {
            panic!("devia ser fork")
        };

        // Com sequências diferentes, a cadeia do outro não estende a minha.
        laptop.extend(chain(&ana, &["a", "x", "y", "z"]).into_iter().skip(3));
        let longer = head(&server, &laptop[3]);
        assert!(matches!(
            compare(&key, &mine, &longer, Some(&laptop[3..4])).unwrap(),
            Comparison::Fork(_)
        ));

        let cache = Cache::in_memory().unwrap();
        cache
            .put_vault(&StoredVault {
                vault_id: "v".into(),
                name_envelope: None,
                epoch: 0,
                wrapped_key: None,
                frozen: false,
            })
            .unwrap();
        record_fork(&cache, &proof).unwrap();
        assert!(cache.vault("v").unwrap().frozen, "cofre congelado");
        let stored = fork_proof(&cache, "v").unwrap();
        assert!(
            stored.mine.verify(&key).is_ok() && stored.theirs.verify(&key).is_ok(),
            "as duas cabeças assinadas ficam como prova"
        );
    }

    #[test]
    fn heads_signed_by_another_key_are_not_evidence() {
        let server = ServerIdentity::generate().unwrap();
        let other = ServerIdentity::generate().unwrap();
        let ana = Person::new("ana");
        let log = chain(&ana, &["a"]);
        assert_eq!(
            compare(
                &server.public_key(),
                &head(&server, &log[0]),
                &head(&other, &log[0]),
                None
            ),
            Err(CompareError::BadSignature)
        );
    }

    #[test]
    fn stale_comparison_is_flagged_after_30_days() {
        let cache = Cache::in_memory().unwrap();
        assert!(needs_comparison(&cache, "v", 0));
        record_comparison(&cache, "v", 1_000).unwrap();
        assert!(!needs_comparison(&cache, "v", 1_000 + COMPARE_STALE_MS));
        assert!(needs_comparison(&cache, "v", 1_000 + COMPARE_STALE_MS + 1));
    }
}
