//! Entregas de chave de cofre e cadeia de épocas.
//!
//! Uma entrega embrulha a chave de uma época para a chave X-Wing do
//! destinatário e é assinada pelo concedente. O cliente só aceita a chave se o
//! concedente era gerente num estado **verificado** do log de membros em que
//! aquela época vigorava e o destinatário era membro. Isso vale também para o
//! cofre Pessoal: o servidor não consegue fazer o cliente adotar uma chave que
//! ele mesmo gerou.
//!
//! A chave da época N cifra a da época N-1 (registrada no `RotateEpoch`), então
//! quem tem só a época atual desce a cadeia até a época em que um item antigo
//! foi cifrado.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::members::MemberLog;
use crate::crypto::account::vault_grant_context;
use crate::crypto::envelope::Padding;
use crate::crypto::kem::{XWingPublicKey, XWingSecretKey};
use crate::crypto::sign::{CompositeSignature, SigningSecretKey};
use crate::crypto::{CryptoError, Envelope, Purpose, SymmetricKey, grant};

/// Entrega assinada da chave de uma época a um membro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultGrant {
    pub vault_id: String,
    pub epoch: u32,
    pub recipient: String,
    pub granter: String,
    pub wrapped: Vec<u8>,
    pub signature: Vec<u8>,
}

/// Por que uma entrega foi recusada.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GrantError {
    #[error("entrega para outra conta ou outro cofre")]
    WrongTarget,
    #[error("a época {0} não existe no log de membros verificado")]
    UnknownEpoch(u32),
    #[error(
        "o concedente não era gerente quando a época vigorava, ou o destinatário não era membro"
    )]
    NotAuthorized,
    #[error("assinatura da entrega inválida")]
    BadSignature,
    #[error("não foi possível abrir a chave entregue")]
    Open,
}

fn message(vault_id: &str, epoch: u32, recipient: &str, granter: &str, wrapped: &[u8]) -> Vec<u8> {
    let mut m = Vec::new();
    for p in [
        vault_id.as_bytes(),
        &epoch.to_be_bytes(),
        recipient.as_bytes(),
        granter.as_bytes(),
        &Sha256::digest(wrapped),
    ] {
        m.extend_from_slice(&(p.len() as u32).to_be_bytes());
        m.extend_from_slice(p);
    }
    m
}

impl VaultGrant {
    pub fn issue(
        granter_key: &SigningSecretKey,
        granter: &str,
        recipient: &str,
        recipient_kem: &XWingPublicKey,
        vault_id: &str,
        epoch: u32,
        key: &SymmetricKey,
    ) -> Result<Self, CryptoError> {
        let e = epoch.to_be_bytes();
        let wrapped = grant::seal_for(
            recipient_kem,
            Purpose::VaultKeyGrant,
            &vault_grant_context(vault_id, &e, recipient, granter),
            key,
        )?;
        let signature = granter_key
            .sign(
                Purpose::VaultKeyGrant,
                &message(vault_id, epoch, recipient, granter, &wrapped),
            )?
            .as_bytes()
            .to_vec();
        Ok(Self {
            vault_id: vault_id.into(),
            epoch,
            recipient: recipient.into(),
            granter: granter.into(),
            wrapped,
            signature,
        })
    }

    /// Confere a entrega contra o log verificado e abre a chave.
    pub fn accept(
        &self,
        log: &MemberLog,
        me: &str,
        my_kem: &XWingSecretKey,
    ) -> Result<SymmetricKey, GrantError> {
        if self.recipient != me || self.vault_id != log.current().vault_id {
            return Err(GrantError::WrongTarget);
        }
        let states: Vec<_> = log
            .states()
            .iter()
            .filter(|s| s.epoch == self.epoch)
            .collect();
        if states.is_empty() {
            return Err(GrantError::UnknownEpoch(self.epoch));
        }
        let state = states
            .iter()
            .find(|s| {
                s.permission(&self.granter) == Some(super::members::Permission::Manage)
                    && s.members.contains_key(&self.recipient)
            })
            .ok_or(GrantError::NotAuthorized)?;
        let granter_key = &state.members[&self.granter].sign_key;
        let sig = CompositeSignature::from_bytes(&self.signature)
            .map_err(|_| GrantError::BadSignature)?;
        granter_key
            .verify(
                Purpose::VaultKeyGrant,
                &message(
                    &self.vault_id,
                    self.epoch,
                    &self.recipient,
                    &self.granter,
                    &self.wrapped,
                ),
                &sig,
            )
            .map_err(|_| GrantError::BadSignature)?;
        let e = self.epoch.to_be_bytes();
        grant::open_with(
            my_kem,
            Purpose::VaultKeyGrant,
            &vault_grant_context(&self.vault_id, &e, &self.recipient, &self.granter),
            &self.wrapped,
        )
        .map_err(|_| GrantError::Open)
    }
}

/// `chain` do `RotateEpoch`: a chave nova cifrando a anterior.
pub fn seal_epoch_chain(
    vault_id: &str,
    new_epoch: u32,
    new_key: &SymmetricKey,
    previous_key: &SymmetricKey,
) -> Result<Vec<u8>, CryptoError> {
    Ok(Envelope::seal(
        new_key,
        Purpose::EpochChain,
        &[vault_id.as_bytes(), &new_epoch.to_be_bytes()],
        previous_key.expose(),
        Padding::None,
    )?
    .into_bytes())
}

/// Desce a cadeia a partir da chave de `epoch` e devolve as chaves de todas as
/// épocas anteriores (inclusive a própria).
pub fn unwind_epochs(
    vault_id: &str,
    epoch: u32,
    key: SymmetricKey,
    chains: &HashMap<u32, Vec<u8>>,
) -> Result<HashMap<u32, SymmetricKey>, CryptoError> {
    let mut out = HashMap::new();
    let mut current = key;
    let mut e = epoch;
    while e > 0 {
        let chain = chains
            .get(&e)
            .ok_or(CryptoError::Format("cadeia de época ausente"))?;
        let prev = Envelope::from_bytes(chain.clone()).open(
            &current,
            Purpose::EpochChain,
            &[vault_id.as_bytes(), &e.to_be_bytes()],
        )?;
        let prev_key = SymmetricKey::from_bytes(
            prev.as_slice()
                .try_into()
                .map_err(|_| CryptoError::Format("chave de época"))?,
        );
        out.insert(e, current);
        current = prev_key;
        e -= 1;
    }
    out.insert(0, current);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::members::tests::{Builder, Person, keys};
    use super::super::members::{MemberLog, MemberOp, Permission};
    use super::*;

    struct Account {
        p: Person,
        kem: XWingSecretKey,
    }

    impl Account {
        fn new(id: &str) -> Self {
            Self {
                p: Person::new(id),
                kem: XWingSecretKey::generate().unwrap(),
            }
        }
        fn add_op(&self, perm: Permission) -> MemberOp {
            MemberOp::AddMember {
                account_id: self.p.id.clone(),
                permission: perm,
                sign_key: self.p.pk(),
                kem_key: self.kem.public_key().as_bytes().to_vec(),
            }
        }
    }

    #[test]
    fn personal_vault_grant_from_self_is_accepted() {
        let ana = Account::new("ana");
        let b = Builder::create(&ana.p);
        let log = MemberLog::verify(&b.entries, keys(&[&ana.p])).unwrap();
        let key = SymmetricKey::generate().unwrap();
        let g = VaultGrant::issue(
            &ana.p.key,
            "ana",
            "ana",
            &ana.kem.public_key(),
            "v",
            0,
            &key,
        )
        .unwrap();
        assert_eq!(g.accept(&log, "ana", &ana.kem).unwrap(), key);
    }

    #[test]
    fn server_injected_epoch_or_grant_is_refused() {
        let ana = Account::new("ana");
        let b = Builder::create(&ana.p);
        let log = MemberLog::verify(&b.entries, keys(&[&ana.p])).unwrap();
        // O servidor encapsula uma chave que ele conhece para a Ana, época 1 inexistente.
        let server = Person::new("ana");
        let injected = VaultGrant::issue(
            &server.key,
            "ana",
            "ana",
            &ana.kem.public_key(),
            "v",
            1,
            &SymmetricKey::generate().unwrap(),
        )
        .unwrap();
        assert_eq!(
            injected.accept(&log, "ana", &ana.kem).err(),
            Some(GrantError::UnknownEpoch(1))
        );
        // Mesmo na época 0, sem a assinatura da Ana a entrega é recusada.
        let injected0 = VaultGrant::issue(
            &server.key,
            "ana",
            "ana",
            &ana.kem.public_key(),
            "v",
            0,
            &SymmetricKey::generate().unwrap(),
        )
        .unwrap();
        assert_eq!(
            injected0.accept(&log, "ana", &ana.kem).err(),
            Some(GrantError::BadSignature)
        );
    }

    #[test]
    fn grant_from_a_non_manager_is_refused() {
        let (ana, bia, caio) = (
            Account::new("ana"),
            Account::new("bia"),
            Account::new("caio"),
        );
        let mut b = Builder::create(&ana.p);
        b.push(&ana.p, bia.add_op(Permission::Write));
        b.push(&ana.p, caio.add_op(Permission::Read));
        let log = MemberLog::verify(&b.entries, keys(&[&ana.p])).unwrap();
        let g = VaultGrant::issue(
            &bia.p.key,
            "bia",
            "caio",
            &caio.kem.public_key(),
            "v",
            0,
            &SymmetricKey::generate().unwrap(),
        )
        .unwrap();
        assert_eq!(
            g.accept(&log, "caio", &caio.kem).err(),
            Some(GrantError::NotAuthorized)
        );
        // E entrega para outra pessoa não serve.
        let g = VaultGrant::issue(
            &ana.p.key,
            "ana",
            "bia",
            &bia.kem.public_key(),
            "v",
            0,
            &SymmetricKey::generate().unwrap(),
        )
        .unwrap();
        assert_eq!(
            g.accept(&log, "caio", &caio.kem).err(),
            Some(GrantError::WrongTarget)
        );
    }

    #[test]
    fn new_member_reads_epoch_1_items_with_only_the_epoch_4_key() {
        let (ana, bia) = (Account::new("ana"), Account::new("bia"));
        let mut b = Builder::create(&ana.p);
        let mut keys_by_epoch = vec![SymmetricKey::generate().unwrap()];
        for epoch in 1..=4u32 {
            let k = SymmetricKey::generate().unwrap();
            let chain =
                seal_epoch_chain("v", epoch, &k, &keys_by_epoch[epoch as usize - 1]).unwrap();
            b.push(&ana.p, MemberOp::RotateEpoch { epoch, chain });
            keys_by_epoch.push(k);
        }
        b.push(&ana.p, bia.add_op(Permission::Read));
        let log = MemberLog::verify(&b.entries, keys(&[&ana.p])).unwrap();
        let g = VaultGrant::issue(
            &ana.p.key,
            "ana",
            "bia",
            &bia.kem.public_key(),
            "v",
            4,
            &keys_by_epoch[4],
        )
        .unwrap();
        let k4 = g.accept(&log, "bia", &bia.kem).unwrap();
        let all = unwind_epochs("v", 4, k4, &log.epoch_chains()).unwrap();
        assert_eq!(all.len(), 5);
        assert_eq!(all[&1], keys_by_epoch[1]);
        assert_eq!(all[&0], keys_by_epoch[0]);
    }
}
