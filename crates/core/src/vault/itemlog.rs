//! Log de itens de um cofre: cada alteração de item é uma entrada assinada
//! pelo autor, com a posição dela no log (sequência e hash da anterior) e o
//! hash do texto cifrado. O servidor serializa as escritas; o cliente verifica
//! a cadeia, as assinaturas e as permissões contra o log de membros.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::crypto::sign::{CompositeSignature, SigningPublicKey, SigningSecretKey};
use crate::crypto::{CryptoError, Purpose};

/// Uma entrada do log de itens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemEntry {
    pub vault_id: String,
    pub seq: u64,
    pub prev_hash: [u8; 32],
    pub item_id: String,
    pub rev: u64,
    pub epoch: u32,
    pub author: String,
    pub timestamp: i64,
    pub deleted: bool,
    /// A versão substituída foi preservada por um conflito resolvido.
    pub conflict: bool,
    /// SHA-256 do envelope cifrado do item.
    pub envelope_hash: [u8; 32],
    pub signature: Vec<u8>,
}

#[derive(Serialize)]
struct Unsigned<'a> {
    vault_id: &'a str,
    seq: u64,
    prev_hash: &'a [u8; 32],
    item_id: &'a str,
    rev: u64,
    epoch: u32,
    author: &'a str,
    timestamp: i64,
    deleted: bool,
    conflict: bool,
    envelope_hash: &'a [u8; 32],
}

/// Campos de uma alteração, antes de saber a posição no log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemChange {
    pub vault_id: String,
    pub item_id: String,
    pub rev: u64,
    pub epoch: u32,
    pub author: String,
    pub timestamp: i64,
    pub deleted: bool,
    pub conflict: bool,
    pub envelope: Vec<u8>,
}

impl ItemEntry {
    fn message(&self) -> Vec<u8> {
        serde_json::to_vec(&Unsigned {
            vault_id: &self.vault_id,
            seq: self.seq,
            prev_hash: &self.prev_hash,
            item_id: &self.item_id,
            rev: self.rev,
            epoch: self.epoch,
            author: &self.author,
            timestamp: self.timestamp,
            deleted: self.deleted,
            conflict: self.conflict,
            envelope_hash: &self.envelope_hash,
        })
        .expect("serializa")
    }

    /// Hash da entrada inteira; encadeia a próxima.
    pub fn hash(&self) -> [u8; 32] {
        Sha256::digest(serde_json::to_vec(self).expect("serializa")).into()
    }

    /// Assina a alteração na posição `seq`, depois de `prev_hash`.
    pub fn sign(
        key: &SigningSecretKey,
        change: &ItemChange,
        seq: u64,
        prev_hash: [u8; 32],
    ) -> Result<Self, CryptoError> {
        let mut e = ItemEntry {
            vault_id: change.vault_id.clone(),
            seq,
            prev_hash,
            item_id: change.item_id.clone(),
            rev: change.rev,
            epoch: change.epoch,
            author: change.author.clone(),
            timestamp: change.timestamp,
            deleted: change.deleted,
            conflict: change.conflict,
            envelope_hash: envelope_hash(&change.envelope),
            signature: vec![],
        };
        e.signature = key
            .sign(Purpose::ItemLog, &e.message())?
            .as_bytes()
            .to_vec();
        Ok(e)
    }

    pub fn check_signature(&self, key: &SigningPublicKey) -> bool {
        CompositeSignature::from_bytes(&self.signature)
            .map(|sig| key.verify(Purpose::ItemLog, &self.message(), &sig).is_ok())
            .unwrap_or(false)
    }
}

pub fn envelope_hash(envelope: &[u8]) -> [u8; 32] {
    Sha256::digest(envelope).into()
}

// ---------------------------------------------------------------------------
// Verificação no cliente
// ---------------------------------------------------------------------------

use std::collections::BTreeMap;

use super::members::{MemberLog, Permission};

/// Por que o log de itens foi recusado. Qualquer erro congela o cofre e
/// alerta o usuário: o servidor (ou alguém no caminho) adulterou o log.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ItemLogError {
    #[error("o servidor voltou o cofre para um estado anterior (seq {server} < {known})")]
    Rollback { server: u64, known: u64 },
    #[error("a cabeça do log diverge da já verificada na seq {0}")]
    Diverged(u64),
    #[error("entrada {0} fora de sequência ou sem encadear na anterior")]
    Chain(u64),
    #[error("entrada {0} com assinatura inválida")]
    BadSignature(u64),
    #[error("entrada {0} de quem não podia escrever naquele momento")]
    NotAllowed(u64),
    #[error("entrada {0} cifrada com a chave de uma época encerrada ou futura")]
    WrongEpoch(u64),
    #[error("o envelope da entrada {0} não confere com o hash assinado")]
    EnvelopeMismatch(u64),
    #[error("uma alteração deste dispositivo, confirmada na seq {0}, sumiu do log")]
    OwnEntryMissing(u64),
}

/// Estado de verificação do log de itens de um cofre neste dispositivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemLogVerifier {
    pub vault_id: String,
    pub head_seq: u64,
    pub head_hash: [u8; 32],
    /// Entradas deste dispositivo confirmadas pelo servidor: seq → hash.
    own: BTreeMap<u64, [u8; 32]>,
}

impl ItemLogVerifier {
    /// Verificador para um cofre ainda sem itens vistos.
    pub fn new(vault_id: &str) -> Self {
        Self {
            vault_id: vault_id.into(),
            head_seq: 0,
            head_hash: [0; 32],
            own: BTreeMap::new(),
        }
    }

    /// Retoma a partir de um cursor guardado no cache.
    pub fn resume(vault_id: &str, head_seq: u64, head_hash: [u8; 32]) -> Self {
        Self {
            vault_id: vault_id.into(),
            head_seq,
            head_hash,
            own: BTreeMap::new(),
        }
    }

    /// Registra uma entrada própria que o servidor aceitou.
    pub fn record_own(&mut self, entry: &ItemEntry) {
        self.own.insert(entry.seq, entry.hash());
    }

    /// Confere a cabeça anunciada pelo servidor contra a já verificada.
    pub fn check_head(
        &self,
        server_seq: u64,
        server_hash: Option<&[u8]>,
    ) -> Result<(), ItemLogError> {
        if server_seq < self.head_seq {
            return Err(ItemLogError::Rollback {
                server: server_seq,
                known: self.head_seq,
            });
        }
        if server_seq == self.head_seq
            && self.head_seq > 0
            && server_hash.is_some_and(|h| h != self.head_hash.as_slice())
        {
            return Err(ItemLogError::Diverged(server_seq));
        }
        Ok(())
    }

    /// Verifica, em ordem, entradas novas (com os envelopes) contra o log de
    /// membros. Só avança o cursor se todas passarem.
    pub fn verify(
        &mut self,
        entries: &[(ItemEntry, Vec<u8>)],
        members: &MemberLog,
    ) -> Result<(), ItemLogError> {
        let mut seq = self.head_seq;
        let mut hash = self.head_hash;
        for (e, envelope) in entries {
            if e.vault_id != self.vault_id || e.seq != seq + 1 || e.prev_hash != hash {
                return Err(ItemLogError::Chain(e.seq));
            }
            if envelope_hash(envelope) != e.envelope_hash {
                return Err(ItemLogError::EnvelopeMismatch(e.seq));
            }
            let state = members.state_for_item(e.seq);
            let author = state
                .members
                .get(&e.author)
                .ok_or(ItemLogError::NotAllowed(e.seq))?;
            if !e.check_signature(&author.sign_key) {
                return Err(ItemLogError::BadSignature(e.seq));
            }
            if author.permission < Permission::Write {
                return Err(ItemLogError::NotAllowed(e.seq));
            }
            if e.epoch != state.epoch {
                return Err(ItemLogError::WrongEpoch(e.seq));
            }
            if let Some(own) = self.own.get(&e.seq)
                && *own != e.hash()
            {
                return Err(ItemLogError::OwnEntryMissing(e.seq));
            }
            seq = e.seq;
            hash = e.hash();
        }
        // Entradas próprias confirmadas até a nova cabeça precisam ter aparecido.
        if let Some((&missing, _)) = self.own.range(..=seq).find(|(s, h)| {
            **s > self.head_seq && !entries.iter().any(|(e, _)| e.seq == **s && e.hash() == **h)
        }) {
            return Err(ItemLogError::OwnEntryMissing(missing));
        }
        self.head_seq = seq;
        self.head_hash = hash;
        self.own.retain(|s, _| *s > seq);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::members::tests::{Builder, Person, keys};
    use super::super::members::{MemberLog, MemberOp, Permission};
    use super::*;

    struct World {
        ana: Person,
        bia: Person,
        caio: Person,
    }

    fn world() -> World {
        World {
            ana: Person::new("ana"),
            bia: Person::new("bia"),
            caio: Person::new("caio"),
        }
    }

    fn add(p: &Person, perm: Permission) -> MemberOp {
        MemberOp::AddMember {
            account_id: p.id.clone(),
            permission: perm,
            sign_key: p.pk(),
            kem_key: vec![],
        }
    }

    fn entry(
        by: &Person,
        seq: u64,
        prev: [u8; 32],
        item: &str,
        epoch: u32,
    ) -> (ItemEntry, Vec<u8>) {
        let envelope = format!("env-{item}-{seq}").into_bytes();
        let change = ItemChange {
            vault_id: "v".into(),
            item_id: item.into(),
            rev: 1,
            epoch,
            author: by.id.clone(),
            timestamp: seq as i64,
            deleted: false,
            conflict: false,
            envelope: envelope.clone(),
        };
        (
            ItemEntry::sign(&by.key, &change, seq, prev).unwrap(),
            envelope,
        )
    }

    /// Log: Ana cria; Bia (escrita) entra; Caio (leitura) entra; depois da
    /// entrada de item 3 a Bia sai e a época vira 1.
    fn members(w: &World) -> MemberLog {
        let mut b = Builder::create(&w.ana);
        b.push(&w.ana, add(&w.bia, Permission::Write));
        b.push(&w.ana, add(&w.caio, Permission::Read));
        b.item_head = 3;
        b.push(
            &w.ana,
            MemberOp::RemoveMember {
                account_id: "bia".into(),
            },
        );
        b.push(
            &w.ana,
            MemberOp::RotateEpoch {
                epoch: 1,
                chain: vec![],
            },
        );
        MemberLog::verify(&b.entries, keys(&[&w.ana])).unwrap()
    }

    fn chain(w: &World) -> Vec<(ItemEntry, Vec<u8>)> {
        let e1 = entry(&w.ana, 1, [0; 32], "a", 0);
        let e2 = entry(&w.bia, 2, e1.0.hash(), "b", 0);
        let e3 = entry(&w.ana, 3, e2.0.hash(), "c", 0);
        let e4 = entry(&w.ana, 4, e3.0.hash(), "d", 1);
        vec![e1, e2, e3, e4]
    }

    #[test]
    fn honest_log_verifies_and_advances() {
        let w = world();
        let m = members(&w);
        let mut v = ItemLogVerifier::new("v");
        v.verify(&chain(&w), &m).unwrap();
        assert_eq!(v.head_seq, 4);
    }

    #[test]
    fn rollback_and_divergent_head_are_detected() {
        let w = world();
        let m = members(&w);
        let mut v = ItemLogVerifier::new("v");
        v.verify(&chain(&w), &m).unwrap();
        assert_eq!(
            v.check_head(2, None),
            Err(ItemLogError::Rollback {
                server: 2,
                known: 4
            })
        );
        assert_eq!(
            v.check_head(4, Some(&[9; 32])),
            Err(ItemLogError::Diverged(4))
        );
        assert!(v.check_head(4, Some(&v.head_hash.clone())).is_ok());
    }

    #[test]
    fn reordering_or_omitting_inside_the_chain_fails() {
        let w = world();
        let m = members(&w);
        let mut c = chain(&w);
        c.swap(1, 2);
        assert!(matches!(
            ItemLogVerifier::new("v").verify(&c, &m),
            Err(ItemLogError::Chain(_))
        ));
        let mut c = chain(&w);
        c.remove(1);
        assert!(matches!(
            ItemLogVerifier::new("v").verify(&c, &m),
            Err(ItemLogError::Chain(_))
        ));
    }

    #[test]
    fn removed_member_and_read_only_member_writes_are_rejected() {
        let w = world();
        let m = members(&w);
        let mut c = chain(&w);
        // A Bia, já removida (vale para itens > 3), escreve na entrada 5.
        let last = c.last().unwrap().0.hash();
        c.push(entry(&w.bia, 5, last, "x", 1));
        assert_eq!(
            ItemLogVerifier::new("v").verify(&c, &m),
            Err(ItemLogError::NotAllowed(5))
        );

        // O Caio, só leitura, escreve.
        let mut c = chain(&w);
        let last = c.last().unwrap().0.hash();
        c.push(entry(&w.caio, 5, last, "x", 1));
        assert_eq!(
            ItemLogVerifier::new("v").verify(&c, &m),
            Err(ItemLogError::NotAllowed(5))
        );
    }

    #[test]
    fn old_epoch_after_rotation_is_rejected() {
        let w = world();
        let m = members(&w);
        let mut c = chain(&w);
        let last = c.last().unwrap().0.hash();
        c.push(entry(&w.ana, 5, last, "x", 0));
        assert_eq!(
            ItemLogVerifier::new("v").verify(&c, &m),
            Err(ItemLogError::WrongEpoch(5))
        );
    }

    #[test]
    fn own_confirmed_entry_dropped_by_the_server_is_detected() {
        let w = world();
        let m = members(&w);
        let honest = chain(&w);
        let mut v = ItemLogVerifier::new("v");
        // O dispositivo enviou a entrada 2 e o servidor confirmou.
        let mine = entry(&w.ana, 2, honest[0].0.hash(), "meu", 0);
        v.record_own(&mine.0);
        // O servidor serve uma cadeia em que a seq 2 é outra coisa.
        assert_eq!(
            v.clone().verify(&honest[..2], &m),
            Err(ItemLogError::OwnEntryMissing(2))
        );
        // Com a própria entrada no lugar, passa.
        assert!(v.verify(&[honest[0].clone(), mine], &m).is_ok());
    }

    #[test]
    fn tampered_envelope_or_signature_fails() {
        let w = world();
        let m = members(&w);
        let mut c = chain(&w);
        c[0].1 = b"outro envelope".to_vec();
        assert_eq!(
            ItemLogVerifier::new("v").verify(&c, &m),
            Err(ItemLogError::EnvelopeMismatch(1))
        );
        let mut c = chain(&w);
        c[0].0.timestamp = 999;
        assert_eq!(
            ItemLogVerifier::new("v").verify(&c[..1], &m),
            Err(ItemLogError::BadSignature(1))
        );
    }
}
