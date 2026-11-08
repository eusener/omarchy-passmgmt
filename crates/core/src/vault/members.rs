//! Log de membros de um cofre: quem pode ler, escrever e gerenciar, e em que
//! época de chave. Cada entrada é assinada pela conta do autor e encadeada à
//! anterior por hash, desde a criação (assinada pelo criador). O cliente
//! reconstrói membros e permissões **só** a partir deste log verificado; o
//! servidor nunca é a fonte dessa informação.
//!
//! Cada entrada carrega a cabeça do log de itens que o autor via
//! (`item_head_seq`). Uma mudança vale para as entradas de item com sequência
//! maior que essa. É essa ligação assinada que permite rejeitar, sem confiar na
//! ordem que o servidor apresenta, a escrita de um ex-membro ou de um membro
//! somente leitura, e o uso da chave de uma época encerrada.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::crypto::sign::{CompositeSignature, SigningPublicKey, SigningSecretKey};
use crate::crypto::{CryptoError, Purpose};

/// Permissão de um membro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Read,
    Write,
    Manage,
}

/// Uma operação do log de membros.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MemberOp {
    /// Primeira entrada: o criador vira gerente na época 0.
    Create {
        sign_key: Vec<u8>,
        kem_key: Vec<u8>,
    },
    AddMember {
        account_id: String,
        permission: Permission,
        sign_key: Vec<u8>,
        kem_key: Vec<u8>,
    },
    RemoveMember {
        account_id: String,
    },
    SetPermission {
        account_id: String,
        permission: Permission,
    },
    /// Nova época de chave. `chain` é a chave nova cifrando a anterior
    /// (propósito `epoch-chain`), para membros lerem itens antigos.
    RotateEpoch {
        epoch: u32,
        chain: Vec<u8>,
    },
    /// Sem gerente ativo, o membro de escrita mais antigo se promove. Os
    /// gerentes que o servidor reporta como apagados saem do cofre na mesma
    /// entrada (`departed` precisa listar todos); os outros clientes conferem
    /// que eles de fato não existem mais antes de aceitar.
    PromoteOnOrphan {
        #[serde(default)]
        departed: Vec<String>,
    },
    /// O próprio autor troca as chaves (fluxo de conta comprometida). A
    /// entrada é assinada com a chave antiga; as seguintes, com a nova.
    ChangeKeys {
        sign_key: Vec<u8>,
        kem_key: Vec<u8>,
    },
    /// Novo nome do cofre, cifrado com a chave da época indicada (propósito
    /// `vault-name`). O nome fica no log para chegar a todos os membros.
    Rename {
        epoch: u32,
        name: Vec<u8>,
    },
}

/// Uma entrada do log de membros, assinada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberEntry {
    pub vault_id: String,
    pub seq: u64,
    pub prev_hash: [u8; 32],
    pub author: String,
    pub timestamp: i64,
    /// Cabeça do log de itens que o autor via; a mudança vale depois dela.
    pub item_head_seq: u64,
    pub op: MemberOp,
    pub signature: Vec<u8>,
}

#[derive(Serialize)]
struct Unsigned<'a> {
    vault_id: &'a str,
    seq: u64,
    prev_hash: &'a [u8; 32],
    author: &'a str,
    timestamp: i64,
    item_head_seq: u64,
    op: &'a MemberOp,
}

impl MemberEntry {
    fn message(&self) -> Vec<u8> {
        serde_json::to_vec(&Unsigned {
            vault_id: &self.vault_id,
            seq: self.seq,
            prev_hash: &self.prev_hash,
            author: &self.author,
            timestamp: self.timestamp,
            item_head_seq: self.item_head_seq,
            op: &self.op,
        })
        .expect("serializa")
    }

    /// Hash da entrada inteira (inclui a assinatura): é o que encadeia a próxima.
    pub fn hash(&self) -> [u8; 32] {
        Sha256::digest(serde_json::to_vec(self).expect("serializa")).into()
    }

    /// Monta e assina uma entrada.
    #[allow(clippy::too_many_arguments)]
    pub fn sign(
        key: &SigningSecretKey,
        vault_id: &str,
        seq: u64,
        prev_hash: [u8; 32],
        author: &str,
        timestamp: i64,
        item_head_seq: u64,
        op: MemberOp,
    ) -> Result<Self, CryptoError> {
        let mut e = MemberEntry {
            vault_id: vault_id.into(),
            seq,
            prev_hash,
            author: author.into(),
            timestamp,
            item_head_seq,
            op,
            signature: vec![],
        };
        e.signature = key.sign(Purpose::MemberLog, &e.message())?.as_bytes().to_vec();
        Ok(e)
    }

    fn check_signature(&self, key: &SigningPublicKey) -> Result<(), LogError> {
        let sig = CompositeSignature::from_bytes(&self.signature).map_err(|_| LogError::BadSignature(self.seq))?;
        key.verify(Purpose::MemberLog, &self.message(), &sig).map_err(|_| LogError::BadSignature(self.seq))
    }
}

/// Um membro, como o log o define.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub permission: Permission,
    pub sign_key: SigningPublicKey,
    pub kem_key: Vec<u8>,
    /// Sequência do log em que entrou (define o "mais antigo").
    pub added_seq: u64,
}

/// Estado de membros depois de aplicar o log até uma entrada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberState {
    pub vault_id: String,
    pub creator: String,
    pub members: HashMap<String, Member>,
    pub epoch: u32,
    pub head_seq: u64,
    pub head_hash: [u8; 32],
    /// A partir de que entrada do log de itens este estado vale.
    pub effective_after_item_seq: u64,
    /// Último nome definido: época da chave e nome cifrado.
    pub name: Option<(u32, Vec<u8>)>,
}

impl MemberState {
    pub fn permission(&self, account_id: &str) -> Option<Permission> {
        self.members.get(account_id).map(|m| m.permission)
    }

    pub fn managers(&self) -> impl Iterator<Item = &String> {
        self.members.iter().filter(|(_, m)| m.permission == Permission::Manage).map(|(id, _)| id)
    }

    /// O membro de escrita mais antigo (quem pode se promover se o cofre ficar órfão).
    pub fn oldest_writer(&self) -> Option<&String> {
        self.members
            .iter()
            .filter(|(_, m)| m.permission >= Permission::Write)
            .min_by_key(|(id, m)| (m.added_seq, (*id).clone()))
            .map(|(id, _)| id)
    }
}

/// Por que o log foi recusado. Qualquer erro congela o cofre e alerta o usuário.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LogError {
    #[error("entrada {0} fora de sequência ou sem encadear na anterior")]
    Chain(u64),
    #[error("assinatura inválida na entrada {0}")]
    BadSignature(u64),
    #[error("entrada {0} de quem não tinha permissão")]
    NotAllowed(u64),
    #[error("a criação do cofre não é de uma conta conhecida")]
    UnknownCreator,
    #[error("entrada {0} inválida: {1}")]
    Invalid(u64, &'static str),
}

/// O log de membros verificado: todos os estados intermediários, para que o
/// log de itens possa perguntar "qual era o estado na entrada de item N".
#[derive(Debug, Clone)]
pub struct MemberLog {
    states: Vec<MemberState>,
    entries: Vec<MemberEntry>,
}

impl MemberLog {
    /// Verifica o log desde a criação. `creator_key` é a chave de assinatura
    /// já conhecida (fixada) do criador, a âncora de confiança.
    pub fn verify(
        entries: &[MemberEntry],
        creator_key: impl Fn(&str) -> Option<SigningPublicKey>,
    ) -> Result<Self, LogError> {
        Self::verify_any(entries, |id| creator_key(id).into_iter().collect())
    }

    /// Como `verify`, aceitando qualquer uma das chaves conhecidas do criador:
    /// depois de uma troca de chaves, cofres antigos continuam ancorados na
    /// chave que a conta tinha quando os criou.
    pub fn verify_any(
        entries: &[MemberEntry],
        creator_keys: impl Fn(&str) -> Vec<SigningPublicKey>,
    ) -> Result<Self, LogError> {
        let first = entries.first().ok_or(LogError::Invalid(0, "log vazio"))?;
        let MemberOp::Create { sign_key, kem_key } = &first.op else {
            return Err(LogError::Invalid(0, "a primeira entrada precisa ser a criação"));
        };
        if first.seq != 0 || first.prev_hash != [0; 32] {
            return Err(LogError::Chain(0));
        }
        let declared = SigningPublicKey::from_bytes(sign_key).map_err(|_| LogError::Invalid(0, "chave"))?;
        let known = creator_keys(&first.author).into_iter().find(|k| *k == declared).ok_or(LogError::UnknownCreator)?;
        first.check_signature(&known)?;
        let mut members = HashMap::new();
        members.insert(
            first.author.clone(),
            Member { permission: Permission::Manage, sign_key: known, kem_key: kem_key.clone(), added_seq: 0 },
        );
        let mut log = MemberLog {
            states: vec![MemberState {
                vault_id: first.vault_id.clone(),
                creator: first.author.clone(),
                members,
                epoch: 0,
                head_seq: 0,
                head_hash: first.hash(),
                effective_after_item_seq: first.item_head_seq,
                name: None,
            }],
            entries: vec![first.clone()],
        };
        for e in &entries[1..] {
            log.append(e.clone())?;
        }
        Ok(log)
    }

    /// Verifica e acrescenta uma entrada nova ao final.
    pub fn append(&mut self, e: MemberEntry) -> Result<(), LogError> {
        let prev = self.current().clone();
        if e.vault_id != prev.vault_id || e.seq != prev.head_seq + 1 || e.prev_hash != prev.head_hash {
            return Err(LogError::Chain(e.seq));
        }
        if e.item_head_seq < prev.effective_after_item_seq {
            return Err(LogError::Invalid(e.seq, "cabeça do log de itens voltou"));
        }
        let author = prev.members.get(&e.author).ok_or(LogError::NotAllowed(e.seq))?;
        e.check_signature(&author.sign_key)?;
        let mut next = prev.clone();
        let is_manager = author.permission == Permission::Manage;
        match &e.op {
            MemberOp::Create { .. } => return Err(LogError::Invalid(e.seq, "criação repetida")),
            MemberOp::AddMember { account_id, permission, sign_key, kem_key } => {
                if !is_manager {
                    return Err(LogError::NotAllowed(e.seq));
                }
                if next.members.contains_key(account_id) {
                    return Err(LogError::Invalid(e.seq, "membro já existe"));
                }
                let sign_key = SigningPublicKey::from_bytes(sign_key).map_err(|_| LogError::Invalid(e.seq, "chave"))?;
                next.members.insert(
                    account_id.clone(),
                    Member { permission: *permission, sign_key, kem_key: kem_key.clone(), added_seq: e.seq },
                );
            }
            MemberOp::RemoveMember { account_id } => {
                if !is_manager {
                    return Err(LogError::NotAllowed(e.seq));
                }
                if next.members.remove(account_id).is_none() {
                    return Err(LogError::Invalid(e.seq, "membro inexistente"));
                }
            }
            MemberOp::SetPermission { account_id, permission } => {
                if !is_manager {
                    return Err(LogError::NotAllowed(e.seq));
                }
                next.members.get_mut(account_id).ok_or(LogError::Invalid(e.seq, "membro inexistente"))?.permission =
                    *permission;
            }
            MemberOp::RotateEpoch { epoch, .. } => {
                if !is_manager {
                    return Err(LogError::NotAllowed(e.seq));
                }
                if *epoch != prev.epoch + 1 {
                    return Err(LogError::Invalid(e.seq, "época fora de ordem"));
                }
                next.epoch = *epoch;
            }
            MemberOp::PromoteOnOrphan { departed } => {
                let mut managers: Vec<&String> = prev.managers().collect();
                managers.sort();
                let mut listed: Vec<&String> = departed.iter().collect();
                listed.sort();
                listed.dedup();
                if managers != listed || departed.contains(&e.author) {
                    return Err(LogError::NotAllowed(e.seq));
                }
                for id in departed {
                    next.members.remove(id);
                }
                if next.oldest_writer() != Some(&e.author) {
                    return Err(LogError::NotAllowed(e.seq));
                }
                next.members.get_mut(&e.author).expect("autor é membro").permission = Permission::Manage;
            }
            MemberOp::ChangeKeys { sign_key, kem_key } => {
                let sign_key = SigningPublicKey::from_bytes(sign_key).map_err(|_| LogError::Invalid(e.seq, "chave"))?;
                let m = next.members.get_mut(&e.author).expect("autor é membro");
                m.sign_key = sign_key;
                m.kem_key = kem_key.clone();
            }
            MemberOp::Rename { epoch, name } => {
                if !is_manager {
                    return Err(LogError::NotAllowed(e.seq));
                }
                if *epoch != prev.epoch {
                    return Err(LogError::Invalid(e.seq, "nome cifrado com época que não é a vigente"));
                }
                next.name = Some((*epoch, name.clone()));
            }
        }
        next.head_seq = e.seq;
        next.head_hash = e.hash();
        next.effective_after_item_seq = e.item_head_seq;
        self.states.push(next);
        self.entries.push(e);
        Ok(())
    }

    pub fn current(&self) -> &MemberState {
        self.states.last().expect("pelo menos a criação")
    }

    pub fn entries(&self) -> &[MemberEntry] {
        &self.entries
    }

    pub fn states(&self) -> &[MemberState] {
        &self.states
    }

    /// O estado que vale para a entrada de item de sequência `item_seq`: o
    /// último cujo `effective_after_item_seq` é menor que ela.
    pub fn state_for_item(&self, item_seq: u64) -> &MemberState {
        self.states.iter().rev().find(|s| s.effective_after_item_seq < item_seq).unwrap_or(&self.states[0])
    }

    /// A sequência de item a partir da qual a época `epoch` passou a valer.
    pub fn epoch_started_after(&self, epoch: u32) -> Option<u64> {
        self.states.iter().find(|s| s.epoch == epoch).map(|s| s.effective_after_item_seq)
    }

    /// Cadeias de época (`RotateEpoch.chain`) por número de época.
    pub fn epoch_chains(&self) -> HashMap<u32, Vec<u8>> {
        self.entries
            .iter()
            .filter_map(|e| match &e.op {
                MemberOp::RotateEpoch { epoch, chain } => Some((*epoch, chain.clone())),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub struct Person {
        pub id: String,
        pub key: SigningSecretKey,
    }

    impl Person {
        pub fn new(id: &str) -> Self {
            Self { id: id.into(), key: SigningSecretKey::generate().unwrap() }
        }

        pub fn pk(&self) -> Vec<u8> {
            self.key.public_key().as_bytes().to_vec()
        }
    }

    /// Ajuda a montar logs em testes.
    pub struct Builder {
        pub entries: Vec<MemberEntry>,
        pub item_head: u64,
    }

    impl Builder {
        pub fn create(owner: &Person) -> Self {
            let e = MemberEntry::sign(
                &owner.key,
                "v",
                0,
                [0; 32],
                &owner.id,
                0,
                0,
                MemberOp::Create { sign_key: owner.pk(), kem_key: vec![1] },
            )
            .unwrap();
            Self { entries: vec![e], item_head: 0 }
        }

        pub fn push(&mut self, by: &Person, op: MemberOp) -> &MemberEntry {
            let last = self.entries.last().unwrap();
            let e = MemberEntry::sign(&by.key, "v", last.seq + 1, last.hash(), &by.id, 0, self.item_head, op).unwrap();
            self.entries.push(e);
            self.entries.last().unwrap()
        }
    }

    pub fn keys<'a>(people: &'a [&'a Person]) -> impl Fn(&str) -> Option<SigningPublicKey> + 'a {
        move |id| people.iter().find(|p| p.id == id).map(|p| p.key.public_key())
    }

    fn add(p: &Person, perm: Permission) -> MemberOp {
        MemberOp::AddMember { account_id: p.id.clone(), permission: perm, sign_key: p.pk(), kem_key: vec![2] }
    }

    #[test]
    fn each_operation_updates_the_state() {
        let (ana, bia, caio) = (Person::new("ana"), Person::new("bia"), Person::new("caio"));
        let mut b = Builder::create(&ana);
        b.push(&ana, add(&bia, Permission::Write));
        b.push(&ana, add(&caio, Permission::Read));
        b.push(&ana, MemberOp::SetPermission { account_id: "caio".into(), permission: Permission::Write });
        b.push(&ana, MemberOp::RemoveMember { account_id: "bia".into() });
        b.push(&ana, MemberOp::RotateEpoch { epoch: 1, chain: vec![] });
        let log = MemberLog::verify(&b.entries, keys(&[&ana])).unwrap();
        let s = log.current();
        assert_eq!(s.permission("ana"), Some(Permission::Manage));
        assert_eq!(s.permission("bia"), None);
        assert_eq!(s.permission("caio"), Some(Permission::Write));
        assert_eq!(s.epoch, 1);
        assert_eq!(s.head_seq, 5);
    }

    #[test]
    fn entry_by_a_non_manager_is_rejected() {
        let (ana, bia) = (Person::new("ana"), Person::new("bia"));
        let mut b = Builder::create(&ana);
        b.push(&ana, add(&bia, Permission::Write));
        let eve = Person::new("eve");
        b.push(&bia, add(&eve, Permission::Manage));
        assert_eq!(MemberLog::verify(&b.entries, keys(&[&ana])).err(), Some(LogError::NotAllowed(2)));
    }

    #[test]
    fn server_inserted_member_without_signature_is_rejected() {
        let (ana, eve) = (Person::new("ana"), Person::new("eve"));
        let mut b = Builder::create(&ana);
        // O servidor assina com uma chave qualquer, fingindo ser a Ana.
        let fake = Person { id: "ana".into(), key: SigningSecretKey::generate().unwrap() };
        b.push(&fake, add(&eve, Permission::Write));
        assert_eq!(MemberLog::verify(&b.entries, keys(&[&ana])).err(), Some(LogError::BadSignature(1)));
        // E uma conta que não é membro não assina nada.
        let mut b = Builder::create(&ana);
        b.push(&eve, add(&eve, Permission::Manage));
        assert_eq!(MemberLog::verify(&b.entries, keys(&[&ana])).err(), Some(LogError::NotAllowed(1)));
    }

    #[test]
    fn broken_chain_and_unknown_creator_are_rejected() {
        let (ana, bia) = (Person::new("ana"), Person::new("bia"));
        let mut b = Builder::create(&ana);
        b.push(&ana, add(&bia, Permission::Write));
        b.push(&ana, MemberOp::SetPermission { account_id: "bia".into(), permission: Permission::Read });
        let mut skipped = b.entries.clone();
        skipped.remove(1);
        assert!(matches!(MemberLog::verify(&skipped, keys(&[&ana])), Err(LogError::Chain(_))));
        let mut tampered = b.entries.clone();
        tampered[1].timestamp = 99;
        assert!(MemberLog::verify(&tampered, keys(&[&ana])).is_err());
        // Cofre "criado" por uma chave que o cliente não conhece.
        assert_eq!(MemberLog::verify(&b.entries, keys(&[&bia])).err(), Some(LogError::UnknownCreator));
    }

    #[test]
    fn orphan_promotion_only_for_the_oldest_writer_without_managers() {
        let (ana, bia, caio) = (Person::new("ana"), Person::new("bia"), Person::new("caio"));
        let mut b = Builder::create(&ana);
        b.push(&ana, add(&bia, Permission::Write));
        b.push(&ana, add(&caio, Permission::Write));
        // Com a Ana ainda gerente, ninguém se promove.
        let mut early = Builder { entries: b.entries.clone(), item_head: 0 };
        early.push(&bia, MemberOp::PromoteOnOrphan { departed: vec![] });
        assert_eq!(MemberLog::verify(&early.entries, keys(&[&ana])).err(), Some(LogError::NotAllowed(3)));

        // A Ana sai (o gerente se remove); só a Bia, a mais antiga, pode se promover.
        b.push(&ana, MemberOp::RemoveMember { account_id: "ana".into() });
        let mut wrong = Builder { entries: b.entries.clone(), item_head: 0 };
        wrong.push(&caio, MemberOp::PromoteOnOrphan { departed: vec![] });
        assert_eq!(MemberLog::verify(&wrong.entries, keys(&[&ana])).err(), Some(LogError::NotAllowed(4)));
        b.push(&bia, MemberOp::PromoteOnOrphan { departed: vec![] });
        let log = MemberLog::verify(&b.entries, keys(&[&ana])).unwrap();
        assert_eq!(log.current().permission("bia"), Some(Permission::Manage));
    }

    #[test]
    fn orphan_promotion_must_list_every_departed_manager() {
        let (ana, bia, caio) = (Person::new("ana"), Person::new("bia"), Person::new("caio"));
        let mut b = Builder::create(&ana);
        b.push(&ana, add(&bia, Permission::Write));
        b.push(&ana, add(&caio, Permission::Write));
        // A conta da Ana foi apagada: sem a lista dela, a promoção não vale.
        let mut wrong = Builder { entries: b.entries.clone(), item_head: 0 };
        wrong.push(&bia, MemberOp::PromoteOnOrphan { departed: vec![] });
        assert_eq!(MemberLog::verify(&wrong.entries, keys(&[&ana])).err(), Some(LogError::NotAllowed(3)));
        // O Caio não é o mais antigo nem depois da saída da Ana.
        let mut wrong = Builder { entries: b.entries.clone(), item_head: 0 };
        wrong.push(&caio, MemberOp::PromoteOnOrphan { departed: vec!["ana".into()] });
        assert_eq!(MemberLog::verify(&wrong.entries, keys(&[&ana])).err(), Some(LogError::NotAllowed(3)));
        b.push(&bia, MemberOp::PromoteOnOrphan { departed: vec!["ana".into()] });
        let log = MemberLog::verify(&b.entries, keys(&[&ana])).unwrap();
        assert_eq!(log.current().permission("ana"), None);
        assert_eq!(log.current().permission("bia"), Some(Permission::Manage));
    }

    #[test]
    fn key_change_moves_the_member_to_the_new_key() {
        let (ana, bia) = (Person::new("ana"), Person::new("bia"));
        let mut b = Builder::create(&ana);
        b.push(&ana, add(&bia, Permission::Write));
        let ana2 = Person { id: "ana".into(), key: SigningSecretKey::generate().unwrap() };
        b.push(&ana, MemberOp::ChangeKeys { sign_key: ana2.pk(), kem_key: vec![9] });
        // Depois da troca, só a chave nova assina pela Ana.
        let mut old = Builder { entries: b.entries.clone(), item_head: 0 };
        old.push(&ana, MemberOp::SetPermission { account_id: "bia".into(), permission: Permission::Read });
        assert_eq!(MemberLog::verify(&old.entries, keys(&[&ana])).err(), Some(LogError::BadSignature(3)));
        b.push(&ana2, MemberOp::SetPermission { account_id: "bia".into(), permission: Permission::Read });
        // A âncora da criação continua sendo a chave antiga, entre as conhecidas.
        let log = MemberLog::verify_any(&b.entries, |_| vec![ana2.key.public_key(), ana.key.public_key()]).unwrap();
        assert_eq!(log.current().members["ana"].kem_key, vec![9]);
        assert_eq!(log.current().permission("bia"), Some(Permission::Read));
        // E ninguém troca as chaves de outro membro: a entrada vale sempre para o autor.
        assert_eq!(log.current().members["bia"].sign_key, bia.key.public_key());
    }

    #[test]
    fn state_for_item_follows_the_signed_item_heads() {
        let (ana, bia) = (Person::new("ana"), Person::new("bia"));
        let mut b = Builder::create(&ana);
        b.item_head = 3;
        b.push(&ana, add(&bia, Permission::Write)); // vale para itens > 3
        b.item_head = 10;
        b.push(&ana, MemberOp::RemoveMember { account_id: "bia".into() }); // vale para itens > 10
        let log = MemberLog::verify(&b.entries, keys(&[&ana])).unwrap();
        assert_eq!(log.state_for_item(2).permission("bia"), None);
        assert_eq!(log.state_for_item(4).permission("bia"), Some(Permission::Write));
        assert_eq!(log.state_for_item(10).permission("bia"), Some(Permission::Write));
        assert_eq!(log.state_for_item(11).permission("bia"), None);
        // A cabeça do log de itens não pode voltar.
        b.item_head = 5;
        b.push(&ana, MemberOp::RotateEpoch { epoch: 1, chain: vec![] });
        assert!(matches!(MemberLog::verify(&b.entries, keys(&[&ana])), Err(LogError::Invalid(3, _))));
    }
}
