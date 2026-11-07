//! Checkpoints assinados do log de itens.
//!
//! Um membro com escrita publica, a cada [`CHECKPOINT_EVERY`] entradas, um
//! checkpoint assinado com a cabeça do log e, para cada item, a entrada que o
//! representa naquele ponto. Isso permite ao servidor apagar revisões antigas
//! (a cadeia passa a ter buracos antes do checkpoint) sem impedir um
//! dispositivo novo de verificar o cofre: ele confere o checkpoint contra o
//! log de membros, confere cada entrada antiga que restou contra a lista
//! assinada e só exige a cadeia contínua depois do checkpoint.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::itemlog::{ItemEntry, ItemLogError, ItemLogVerifier, envelope_hash};
use super::members::{MemberLog, Permission};
use crate::crypto::sign::{CompositeSignature, SigningSecretKey};
use crate::crypto::{CryptoError, Purpose};

/// Intervalo, em entradas do log de itens, entre checkpoints.
pub const CHECKPOINT_EVERY: u64 = 500;

/// O estado de um item no checkpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointItem {
    pub item_id: String,
    pub seq: u64,
    pub entry_hash: [u8; 32],
    pub deleted: bool,
}

/// Checkpoint assinado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub vault_id: String,
    pub seq: u64,
    pub head_hash: [u8; 32],
    pub items: Vec<CheckpointItem>,
    pub author: String,
    pub timestamp: i64,
    pub signature: Vec<u8>,
}

#[derive(Serialize)]
struct Unsigned<'a> {
    vault_id: &'a str,
    seq: u64,
    head_hash: &'a [u8; 32],
    items: &'a [CheckpointItem],
    author: &'a str,
    timestamp: i64,
}

impl Checkpoint {
    fn message(&self) -> Vec<u8> {
        serde_json::to_vec(&Unsigned {
            vault_id: &self.vault_id,
            seq: self.seq,
            head_hash: &self.head_hash,
            items: &self.items,
            author: &self.author,
            timestamp: self.timestamp,
        })
        .expect("serializa")
    }

    /// Monta o checkpoint a partir das entradas verificadas até `seq`
    /// (a última de cada item vence).
    pub fn build(
        key: &SigningSecretKey,
        author: &str,
        vault_id: &str,
        entries: &[ItemEntry],
        timestamp: i64,
    ) -> Result<Self, CryptoError> {
        let last = entries.last().ok_or(CryptoError::Input("sem entradas"))?;
        let mut latest: HashMap<&str, &ItemEntry> = HashMap::new();
        for e in entries {
            latest.insert(&e.item_id, e);
        }
        let mut items: Vec<CheckpointItem> = latest
            .values()
            .map(|e| CheckpointItem {
                item_id: e.item_id.clone(),
                seq: e.seq,
                entry_hash: e.hash(),
                deleted: e.deleted,
            })
            .collect();
        items.sort_by(|a, b| a.item_id.cmp(&b.item_id));
        let mut c = Checkpoint {
            vault_id: vault_id.into(),
            seq: last.seq,
            head_hash: last.hash(),
            items,
            author: author.into(),
            timestamp,
            signature: vec![],
        };
        c.signature = key
            .sign(Purpose::Checkpoint, &c.message())?
            .as_bytes()
            .to_vec();
        Ok(c)
    }
}

/// Verifica um cofre a partir de um checkpoint: o checkpoint, as entradas
/// anteriores que restaram (com os envelopes) e as posteriores, contínuas.
/// Devolve o verificador posicionado na nova cabeça e as entradas aceitas.
pub fn verify_from_checkpoint(
    checkpoint: &Checkpoint,
    retained: &[(ItemEntry, Vec<u8>)],
    after: &[(ItemEntry, Vec<u8>)],
    members: &MemberLog,
) -> Result<ItemLogVerifier, ItemLogError> {
    let vault_id = &members.current().vault_id;
    if &checkpoint.vault_id != vault_id {
        return Err(ItemLogError::Chain(checkpoint.seq));
    }
    // Assinado por quem podia escrever naquele ponto.
    let state = members.state_for_item(checkpoint.seq);
    let author = state
        .members
        .get(&checkpoint.author)
        .ok_or(ItemLogError::NotAllowed(checkpoint.seq))?;
    if author.permission < Permission::Write {
        return Err(ItemLogError::NotAllowed(checkpoint.seq));
    }
    let sig = CompositeSignature::from_bytes(&checkpoint.signature)
        .map_err(|_| ItemLogError::BadSignature(checkpoint.seq))?;
    author
        .sign_key
        .verify(Purpose::Checkpoint, &checkpoint.message(), &sig)
        .map_err(|_| ItemLogError::BadSignature(checkpoint.seq))?;

    // Cada entrada antiga precisa estar na lista assinada e ter sido válida.
    let listed: HashMap<u64, &CheckpointItem> =
        checkpoint.items.iter().map(|i| (i.seq, i)).collect();
    for (e, envelope) in retained {
        let item = listed.get(&e.seq).ok_or(ItemLogError::Chain(e.seq))?;
        if e.seq > checkpoint.seq
            || item.item_id != e.item_id
            || item.entry_hash != e.hash()
            || &e.vault_id != vault_id
        {
            return Err(ItemLogError::Chain(e.seq));
        }
        if envelope_hash(envelope) != e.envelope_hash {
            return Err(ItemLogError::EnvelopeMismatch(e.seq));
        }
        let st = members.state_for_item(e.seq);
        let a = st
            .members
            .get(&e.author)
            .ok_or(ItemLogError::NotAllowed(e.seq))?;
        if !e.check_signature(&a.sign_key) {
            return Err(ItemLogError::BadSignature(e.seq));
        }
        if a.permission < Permission::Write {
            return Err(ItemLogError::NotAllowed(e.seq));
        }
        if e.epoch != st.epoch {
            return Err(ItemLogError::WrongEpoch(e.seq));
        }
    }
    // Itens vivos do checkpoint precisam ter vindo (os apagados podem ter sido podados).
    for item in checkpoint.items.iter().filter(|i| !i.deleted) {
        if !retained.iter().any(|(e, _)| e.seq == item.seq) {
            return Err(ItemLogError::Chain(item.seq));
        }
    }
    let mut verifier = ItemLogVerifier::resume(vault_id, checkpoint.seq, checkpoint.head_hash);
    verifier.verify(after, members)?;
    Ok(verifier)
}

#[cfg(test)]
mod tests {
    use super::super::itemlog::ItemChange;
    use super::super::members::MemberLog;
    use super::super::members::tests::{Builder, Person, keys};
    use super::*;

    fn entry(
        by: &Person,
        seq: u64,
        prev: [u8; 32],
        item: &str,
        deleted: bool,
    ) -> (ItemEntry, Vec<u8>) {
        let envelope = format!("env-{item}-{seq}").into_bytes();
        let change = ItemChange {
            vault_id: "v".into(),
            item_id: item.into(),
            rev: seq,
            epoch: 0,
            author: by.id.clone(),
            timestamp: seq as i64,
            deleted,
            conflict: false,
            envelope: envelope.clone(),
        };
        (
            ItemEntry::sign(&by.key, &change, seq, prev).unwrap(),
            envelope,
        )
    }

    /// 6 entradas: a(1), b(2), a(3), c(4, apagado), a(5) | checkpoint em 5 | b(6).
    fn setup() -> (Person, MemberLog, Vec<(ItemEntry, Vec<u8>)>) {
        let ana = Person::new("ana");
        let log = MemberLog::verify(&Builder::create(&ana).entries, keys(&[&ana])).unwrap();
        let mut out: Vec<(ItemEntry, Vec<u8>)> = Vec::new();
        for (seq, item, del) in [
            (1, "a", false),
            (2, "b", false),
            (3, "a", false),
            (4, "c", true),
            (5, "a", false),
            (6, "b", false),
        ] {
            let prev = out.last().map(|e| e.0.hash()).unwrap_or([0; 32]);
            out.push(entry(&ana, seq, prev, item, del));
        }
        (ana, log, out)
    }

    #[test]
    fn new_device_verifies_after_pruning() {
        let (ana, log, all) = setup();
        let upto5: Vec<ItemEntry> = all[..5].iter().map(|e| e.0.clone()).collect();
        let cp = Checkpoint::build(&ana.key, "ana", "v", &upto5, 100).unwrap();
        // O servidor podou: sobraram só as versões atuais (a@5, b@2); c@4 apagado foi embora.
        let retained = vec![all[1].clone(), all[4].clone()];
        let v = verify_from_checkpoint(&cp, &retained, &all[5..], &log).unwrap();
        assert_eq!(v.head_seq, 6);
    }

    #[test]
    fn forged_or_incomplete_retained_entries_fail() {
        let (ana, log, all) = setup();
        let upto5: Vec<ItemEntry> = all[..5].iter().map(|e| e.0.clone()).collect();
        let cp = Checkpoint::build(&ana.key, "ana", "v", &upto5, 100).unwrap();
        // O servidor serve uma revisão antiga de "a" no lugar da atual.
        let stale = vec![all[1].clone(), all[0].clone()];
        assert!(verify_from_checkpoint(&cp, &stale, &all[5..], &log).is_err());
        // Ou omite um item vivo.
        assert!(verify_from_checkpoint(&cp, &all[4..5], &all[5..], &log).is_err());
    }

    #[test]
    fn checkpoint_from_a_non_member_or_tampered_fails() {
        let (ana, log, all) = setup();
        let upto5: Vec<ItemEntry> = all[..5].iter().map(|e| e.0.clone()).collect();
        let eve = Person::new("eve");
        let fake = Checkpoint::build(&eve.key, "eve", "v", &upto5, 100).unwrap();
        let retained = vec![all[1].clone(), all[4].clone()];
        assert_eq!(
            verify_from_checkpoint(&fake, &retained, &all[5..], &log).err(),
            Some(ItemLogError::NotAllowed(5))
        );
        let mut tampered = Checkpoint::build(&ana.key, "ana", "v", &upto5, 100).unwrap();
        tampered.items.retain(|i| i.item_id != "b");
        assert_eq!(
            verify_from_checkpoint(&tampered, &retained, &all[5..], &log).err(),
            Some(ItemLogError::BadSignature(5))
        );
    }
}
