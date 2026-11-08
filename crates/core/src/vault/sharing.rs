//! Compartilhamento de cofres: chaves de outras contas fixadas (como o
//! `known_hosts` do SSH) e as mudanças de membros já assinadas, prontas para
//! enviar ao servidor.
//!
//! Toda mudança é montada sobre uma cópia do log verificado e conferida por
//! `MemberLog::append` antes de sair daqui, então o que o servidor recebe é
//! exatamente o que os outros clientes vão aceitar.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::grants::{VaultGrant, seal_epoch_chain};
use super::members::{LogError, MemberEntry, MemberLog, MemberOp, Permission};
use crate::crypto::account::AccountPublicKeys;
use crate::crypto::kem::XWingPublicKey;
use crate::crypto::sign::SigningSecretKey;
use crate::crypto::{CryptoError, SymmetricKey};

/// Impressão digital das chaves públicas de uma conta, no mesmo formato da
/// do servidor: `SHA256:` e 8 grupos de 4 dígitos hexadecimais.
pub fn account_fingerprint(keys: &AccountPublicKeys) -> String {
    let fp: [u8; 32] = Sha256::digest(keys.to_bytes()).into();
    let hex: Vec<String> = fp[..16].chunks(2).map(|c| format!("{:02x}{:02x}", c[0], c[1])).collect();
    format!("SHA256:{}", hex.join(" "))
}

/// Uma conta cujas chaves o usuário já conferiu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub account_id: String,
    pub email: String,
    /// `AccountPublicKeys::to_bytes`.
    pub public_keys: Vec<u8>,
    pub verified_at: i64,
    /// Chaves de assinatura anteriores (trocadas com declaração válida):
    /// continuam ancorando os cofres que a conta criou antes da troca.
    #[serde(default)]
    pub previous_sign_keys: Vec<Vec<u8>>,
}

impl Contact {
    pub fn keys(&self) -> Result<AccountPublicKeys, CryptoError> {
        AccountPublicKeys::from_bytes(&self.public_keys)
    }
}

/// O que comparar uma conta apresentada pelo servidor com as fixadas revela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinCheck {
    /// Conta nunca vista: mostrar a impressão digital e pedir conferência.
    New,
    /// As mesmas chaves (e o mesmo e-mail) de antes.
    Known,
    /// O servidor apresentou outra chave para uma conta ou e-mail já
    /// conferido. Pode ser ataque: o compartilhamento para.
    Changed { previous_fingerprint: String },
}

/// As contas fixadas de uma conta, guardadas no cache local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contacts {
    pub by_id: HashMap<String, Contact>,
    /// Chaves de assinatura anteriores da própria conta, pelo mesmo motivo.
    #[serde(default)]
    pub own_previous_sign_keys: Vec<Vec<u8>>,
}

impl Contacts {
    pub fn check(&self, account_id: &str, email: &str, public_keys: &[u8]) -> PinCheck {
        let email = email.trim().to_lowercase();
        let previous = self.by_id.get(account_id).or_else(|| self.by_id.values().find(|c| c.email == email));
        match previous {
            None => PinCheck::New,
            Some(c) if c.account_id == account_id && c.public_keys == public_keys => PinCheck::Known,
            Some(c) => PinCheck::Changed {
                previous_fingerprint: c.keys().map(|k| account_fingerprint(&k)).unwrap_or_default(),
            },
        }
    }

    /// Fixa uma conta depois que o usuário conferiu a impressão digital.
    pub fn pin(&mut self, account_id: &str, email: &str, public_keys: &[u8], now: i64) {
        self.by_id.insert(
            account_id.to_owned(),
            Contact {
                account_id: account_id.to_owned(),
                email: email.trim().to_lowercase(),
                public_keys: public_keys.to_vec(),
                verified_at: now,
                previous_sign_keys: self
                    .by_id
                    .get(account_id)
                    .map(|c| c.previous_sign_keys.clone())
                    .unwrap_or_default(),
            },
        );
    }

    pub fn sign_key(&self, account_id: &str) -> Option<crate::crypto::sign::SigningPublicKey> {
        self.by_id.get(account_id).and_then(|c| c.keys().ok()).map(|k| k.sign)
    }

    /// Todas as chaves de assinatura conhecidas de uma conta, a atual primeiro.
    pub fn sign_keys(&self, account_id: &str) -> Vec<crate::crypto::sign::SigningPublicKey> {
        let Some(c) = self.by_id.get(account_id) else { return vec![] };
        let current = c.keys().ok().map(|k| k.sign);
        current
            .into_iter()
            .chain(
                c.previous_sign_keys.iter().filter_map(|b| crate::crypto::sign::SigningPublicKey::from_bytes(b).ok()),
            )
            .collect()
    }

    /// Chaves anteriores da própria conta.
    pub fn own_previous(&self) -> Vec<crate::crypto::sign::SigningPublicKey> {
        self.own_previous_sign_keys
            .iter()
            .filter_map(|b| crate::crypto::sign::SigningPublicKey::from_bytes(b).ok())
            .collect()
    }

    /// Segue as declarações de troca de chave de uma conta a partir das
    /// chaves fixadas. Se a cadeia confere até `current`, atualiza a fixação
    /// (guardando as chaves antigas) e devolve `true`: a troca foi assinada
    /// pela chave que o usuário conferiu, então a identidade é a mesma.
    pub fn follow_key_changes(&mut self, account_id: &str, statements: &[Vec<u8>], current: &[u8], now: i64) -> bool {
        use crate::crypto::recovery::KeyChangeStatement;
        let Some(contact) = self.by_id.get(account_id).cloned() else { return false };
        let Ok(mut keys) = contact.keys() else { return false };
        let mut parsed: Vec<KeyChangeStatement> =
            statements.iter().filter_map(|b| KeyChangeStatement::from_bytes(b).ok()).collect();
        parsed.sort_by_key(|s| s.new_generation);
        let mut previous = contact.previous_sign_keys.clone();
        for st in parsed.iter().filter(|s| s.account_id == account_id) {
            if st.old_public != keys.to_bytes() {
                continue;
            }
            let Ok(next) = st.verify(&keys) else { return false };
            previous.push(keys.sign.as_bytes().to_vec());
            keys = next;
        }
        if keys.to_bytes() != current {
            return false;
        }
        let entry = self.by_id.get_mut(account_id).expect("existe");
        entry.public_keys = current.to_vec();
        entry.previous_sign_keys = previous;
        entry.verified_at = now;
        true
    }
}

/// Por que uma mudança de membros não pôde ser montada.
#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    #[error("só quem gerencia o cofre pode fazer isso")]
    NotManager,
    #[error("essa conta já é membro do cofre")]
    AlreadyMember,
    #[error("essa conta não é membro do cofre")]
    NotMember,
    #[error("o cofre precisa de pelo menos um gerente")]
    LastManager,
    #[error(transparent)]
    Log(#[from] LogError),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

/// Entradas e entregas assinadas, na ordem em que vão ao servidor.
#[derive(Debug, Default)]
pub struct Signed {
    pub entries: Vec<MemberEntry>,
    pub grants: Vec<VaultGrant>,
    /// Nova chave, se houve rotação de época.
    pub new_key: Option<(u32, SymmetricKey)>,
}

/// Monta mudanças sobre uma cópia do log, uma entrada de cada vez.
pub struct Draft<'a> {
    log: MemberLog,
    me: &'a str,
    sign: &'a SigningSecretKey,
    /// Assina só a próxima entrada (a troca de chaves vai com a chave antiga).
    next_signer: Option<SigningSecretKey>,
    now: i64,
    item_head: u64,
    out: Signed,
}

impl<'a> Draft<'a> {
    /// `item_head` é a cabeça do log de itens que o cliente já verificou: as
    /// mudanças valem a partir dela.
    pub fn new(log: &MemberLog, me: &'a str, sign: &'a SigningSecretKey, now: i64, item_head: u64) -> Self {
        Self { log: log.clone(), me, sign, next_signer: None, now, item_head, out: Signed::default() }
    }

    fn push(&mut self, op: MemberOp) -> Result<(), ShareError> {
        let signer = self.next_signer.take();
        let cur = self.log.current();
        let e = MemberEntry::sign(
            signer.as_ref().unwrap_or(self.sign),
            &cur.vault_id,
            cur.head_seq + 1,
            cur.head_hash,
            self.me,
            self.now,
            self.item_head,
            op,
        )?;
        self.log.append(e.clone())?;
        self.out.entries.push(e);
        Ok(())
    }

    fn require_manager(&self) -> Result<(), ShareError> {
        if self.log.current().permission(self.me) != Some(Permission::Manage) {
            return Err(ShareError::NotManager);
        }
        Ok(())
    }

    fn vault_id(&self) -> String {
        self.log.current().vault_id.clone()
    }

    /// Adiciona uma conta e entrega a ela a chave da época vigente.
    pub fn add_member(
        &mut self,
        account_id: &str,
        keys: &AccountPublicKeys,
        permission: Permission,
        current_key: &SymmetricKey,
    ) -> Result<&mut Self, ShareError> {
        self.require_manager()?;
        if self.log.current().members.contains_key(account_id) {
            return Err(ShareError::AlreadyMember);
        }
        self.push(MemberOp::AddMember {
            account_id: account_id.to_owned(),
            permission,
            sign_key: keys.sign.as_bytes().to_vec(),
            kem_key: keys.kem.as_bytes().to_vec(),
        })?;
        let epoch = self.log.current().epoch;
        let key = self.out.new_key.as_ref().map(|(_, k)| k).unwrap_or(current_key);
        let grant = VaultGrant::issue(self.sign, self.me, account_id, &keys.kem, &self.vault_id(), epoch, key)?;
        self.out.grants.push(grant);
        Ok(self)
    }

    pub fn set_permission(&mut self, account_id: &str, permission: Permission) -> Result<&mut Self, ShareError> {
        self.require_manager()?;
        let cur = self.log.current();
        let Some(m) = cur.members.get(account_id) else {
            return Err(ShareError::NotMember);
        };
        if m.permission == Permission::Manage && permission != Permission::Manage && cur.managers().count() == 1 {
            return Err(ShareError::LastManager);
        }
        self.push(MemberOp::SetPermission { account_id: account_id.to_owned(), permission })?;
        Ok(self)
    }

    /// Remove um membro e rotaciona a época, para que ele não leia nada novo.
    pub fn remove_member(&mut self, account_id: &str, current_key: &SymmetricKey) -> Result<&mut Self, ShareError> {
        self.require_manager()?;
        let cur = self.log.current();
        let Some(m) = cur.members.get(account_id) else {
            return Err(ShareError::NotMember);
        };
        if m.permission == Permission::Manage && cur.managers().count() == 1 {
            return Err(ShareError::LastManager);
        }
        self.push(MemberOp::RemoveMember { account_id: account_id.to_owned() })?;
        self.rotate(current_key)
    }

    /// Nova época: chave nova que cifra a anterior, entregue a todos os
    /// membros atuais (inclusive a própria conta), pelas chaves do log.
    pub fn rotate(&mut self, current_key: &SymmetricKey) -> Result<&mut Self, ShareError> {
        self.require_manager()?;
        let vault_id = self.vault_id();
        let previous = self.out.new_key.take().map(|(_, k)| k).unwrap_or_else(|| current_key.clone());
        let epoch = self.log.current().epoch + 1;
        let key = SymmetricKey::generate()?;
        let chain = seal_epoch_chain(&vault_id, epoch, &key, &previous)?;
        self.push(MemberOp::RotateEpoch { epoch, chain })?;
        // Entregas antigas da época anterior não servem mais para nada novo.
        self.out.grants.retain(|g| g.epoch == epoch);
        let members: Vec<(String, Vec<u8>)> =
            self.log.current().members.iter().map(|(id, m)| (id.clone(), m.kem_key.clone())).collect();
        for (id, kem) in members {
            let kem = XWingPublicKey::from_bytes(&kem)?;
            self.out.grants.push(VaultGrant::issue(self.sign, self.me, &id, &kem, &vault_id, epoch, &key)?);
        }
        self.out.new_key = Some((epoch, key));
        Ok(self)
    }

    /// Troca as chaves da própria conta neste cofre (conta comprometida). O
    /// rascunho já assina com a chave nova; só esta entrada vai com a antiga,
    /// que é a que o log conhece.
    pub fn change_keys(
        &mut self,
        old_sign: &SigningSecretKey,
        new_public: &AccountPublicKeys,
    ) -> Result<&mut Self, ShareError> {
        self.next_signer = Some(old_sign.clone());
        self.push(MemberOp::ChangeKeys {
            sign_key: new_public.sign.as_bytes().to_vec(),
            kem_key: new_public.kem.as_bytes().to_vec(),
        })?;
        Ok(self)
    }

    /// Promoção em cofre órfão: os gerentes listados não existem mais.
    pub fn promote_on_orphan(&mut self, departed: Vec<String>) -> Result<&mut Self, ShareError> {
        self.push(MemberOp::PromoteOnOrphan { departed })?;
        Ok(self)
    }

    /// Novo nome, já cifrado na época vigente.
    pub fn rename(&mut self, epoch: u32, name_envelope: Vec<u8>) -> Result<&mut Self, ShareError> {
        self.require_manager()?;
        self.push(MemberOp::Rename { epoch, name: name_envelope })?;
        Ok(self)
    }

    pub fn finish(self) -> Signed {
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::super::grants::unwind_epochs;
    use super::*;
    use crate::crypto::envelope::Padding;
    use crate::crypto::kem::XWingSecretKey;
    use crate::crypto::{Envelope, Purpose};

    struct Account {
        id: String,
        sign: SigningSecretKey,
        kem: XWingSecretKey,
    }

    impl Account {
        fn new(id: &str) -> Self {
            Self {
                id: id.into(),
                sign: SigningSecretKey::generate().unwrap(),
                kem: XWingSecretKey::generate().unwrap(),
            }
        }
        fn public(&self) -> AccountPublicKeys {
            AccountPublicKeys { kem: self.kem.public_key(), sign: self.sign.public_key() }
        }
    }

    fn create(owner: &Account) -> (MemberLog, SymmetricKey) {
        let genesis = MemberEntry::sign(
            &owner.sign,
            "familia",
            0,
            [0; 32],
            &owner.id,
            0,
            0,
            MemberOp::Create {
                sign_key: owner.sign.public_key().as_bytes().to_vec(),
                kem_key: owner.kem.public_key().as_bytes().to_vec(),
            },
        )
        .unwrap();
        let log = MemberLog::verify(&[genesis], |_| Some(owner.sign.public_key())).unwrap();
        (log, SymmetricKey::generate().unwrap())
    }

    fn apply(log: &mut MemberLog, signed: &Signed) {
        for e in &signed.entries {
            log.append(e.clone()).unwrap();
        }
    }

    fn seal(key: &SymmetricKey, text: &[u8]) -> Envelope {
        Envelope::seal(key, Purpose::Item, &[b"familia"], text, Padding::None).unwrap()
    }

    #[test]
    fn shared_member_opens_the_vault_key_from_the_signed_grant() {
        let (ana, bia) = (Account::new("ana"), Account::new("bia"));
        let (mut log, key) = create(&ana);
        let mut d = Draft::new(&log, &ana.id, &ana.sign, 1, 0);
        d.add_member(&bia.id, &bia.public(), Permission::Write, &key).unwrap();
        let signed = d.finish();
        apply(&mut log, &signed);
        assert_eq!(signed.grants.len(), 1);
        let got = signed.grants[0].accept(&log, &bia.id, &bia.kem).unwrap();
        assert_eq!(got.expose(), key.expose());
        assert_eq!(log.current().permission("bia"), Some(Permission::Write));
    }

    #[test]
    fn removed_member_cannot_read_items_sealed_after_the_rotation() {
        let (ana, bia, caio) = (Account::new("ana"), Account::new("bia"), Account::new("caio"));
        let (mut log, key0) = create(&ana);
        let mut d = Draft::new(&log, &ana.id, &ana.sign, 1, 0);
        d.add_member(&bia.id, &bia.public(), Permission::Write, &key0).unwrap();
        d.add_member(&caio.id, &caio.public(), Permission::Read, &key0).unwrap();
        apply(&mut log, &d.finish());
        let old_item = seal(&key0, b"antigo");

        let mut d = Draft::new(&log, &ana.id, &ana.sign, 2, 5);
        d.remove_member(&bia.id, &key0).unwrap();
        let signed = d.finish();
        apply(&mut log, &signed);
        let (epoch, key1) = signed.new_key.as_ref().unwrap();
        assert_eq!(*epoch, 1);
        assert_eq!(log.current().epoch, 1);
        assert_eq!(log.current().permission("bia"), None);
        // Só Ana e Caio recebem a época nova.
        let mut recipients: Vec<_> = signed.grants.iter().map(|g| g.recipient.as_str()).collect();
        recipients.sort();
        assert_eq!(recipients, ["ana", "caio"]);

        // A Bia, com a chave antiga, não lê o item novo.
        let new_item = seal(key1, b"novo");
        assert!(new_item.clone().open(&key0, Purpose::Item, &[b"familia"]).is_err());
        // O Caio lê o novo pela entrega e o antigo descendo a cadeia.
        let caio_grant = signed.grants.iter().find(|g| g.recipient == "caio").unwrap();
        let k = caio_grant.accept(&log, &caio.id, &caio.kem).unwrap();
        let keys = unwind_epochs("familia", 1, k, &log.epoch_chains()).unwrap();
        assert_eq!(new_item.open(&keys[&1], Purpose::Item, &[b"familia"]).unwrap().as_slice(), b"novo");
        assert_eq!(old_item.open(&keys[&0], Purpose::Item, &[b"familia"]).unwrap().as_slice(), b"antigo");
        // E uma entrega forjada para a Bia na época nova seria recusada.
        let forged = VaultGrant::issue(&ana.sign, &ana.id, &bia.id, &bia.kem.public_key(), "familia", 1, key1).unwrap();
        assert!(forged.accept(&log, &bia.id, &bia.kem).is_err());
    }

    #[test]
    fn server_swapping_a_verified_key_is_detected() {
        let (bia, eve) = (Account::new("bia"), Account::new("eve"));
        let mut contacts = Contacts::default();
        let real = bia.public().to_bytes();
        assert_eq!(contacts.check("bia", "bia@exemplo.com", &real), PinCheck::New);
        contacts.pin("bia", "Bia@Exemplo.com", &real, 1);
        assert_eq!(contacts.check("bia", "bia@exemplo.com", &real), PinCheck::Known);
        // Mesma conta, chave trocada pelo servidor.
        let fake = eve.public().to_bytes();
        let PinCheck::Changed { previous_fingerprint } = contacts.check("bia", "bia@exemplo.com", &fake) else {
            panic!("a troca precisa ser detectada");
        };
        assert_eq!(previous_fingerprint, account_fingerprint(&bia.public()));
        // Ou o mesmo e-mail apontando para outra conta.
        assert!(matches!(contacts.check("eve", "bia@exemplo.com", &fake), PinCheck::Changed { .. }));
    }

    #[test]
    fn non_managers_and_the_last_manager_are_guarded() {
        let (ana, bia) = (Account::new("ana"), Account::new("bia"));
        let (mut log, key) = create(&ana);
        let mut d = Draft::new(&log, &ana.id, &ana.sign, 1, 0);
        d.add_member(&bia.id, &bia.public(), Permission::Write, &key).unwrap();
        apply(&mut log, &d.finish());
        let mut d = Draft::new(&log, &bia.id, &bia.sign, 1, 0);
        assert!(matches!(d.rotate(&key), Err(ShareError::NotManager)));
        let mut d = Draft::new(&log, &ana.id, &ana.sign, 1, 0);
        assert!(matches!(d.remove_member(&ana.id, &key), Err(ShareError::LastManager)));
        assert!(matches!(d.set_permission(&ana.id, Permission::Read), Err(ShareError::LastManager)));
        assert!(matches!(d.add_member(&bia.id, &bia.public(), Permission::Read, &key), Err(ShareError::AlreadyMember)));
    }

    #[test]
    fn key_change_then_rotation_reaches_the_new_key_only() {
        let (ana, bia) = (Account::new("ana"), Account::new("bia"));
        let (mut log, key0) = create(&ana);
        let mut d = Draft::new(&log, &ana.id, &ana.sign, 1, 0);
        d.add_member(&bia.id, &bia.public(), Permission::Read, &key0).unwrap();
        apply(&mut log, &d.finish());
        // A Ana trocou tudo: o rascunho assina com a chave nova.
        let ana2 = Account::new("ana");
        let mut d = Draft::new(&log, &ana.id, &ana2.sign, 2, 0);
        d.change_keys(&ana.sign, &ana2.public()).unwrap().rotate(&key0).unwrap();
        let signed = d.finish();
        apply(&mut log, &signed);
        let mine = signed.grants.iter().find(|g| g.recipient == "ana").unwrap();
        assert!(mine.accept(&log, "ana", &ana2.kem).is_ok());
        assert!(mine.accept(&log, "ana", &ana.kem).is_err(), "a chave antiga não abre a época nova");
        let theirs = signed.grants.iter().find(|g| g.recipient == "bia").unwrap();
        assert!(theirs.accept(&log, "bia", &bia.kem).is_ok());
    }

    #[test]
    fn contacts_follow_a_signed_key_change() {
        use crate::crypto::account::create_account;
        use crate::crypto::kdf::KdfParams;
        use crate::crypto::recovery::recover_compromised;
        use secrecy::SecretString;
        let ana = create_account("ana", &SecretString::from("pw"), KdfParams::FLOOR).unwrap();
        let rec = recover_compromised(&ana.unlocked, 0, &SecretString::from("pw2"), KdfParams::FLOOR).unwrap();
        let mut c = Contacts::default();
        c.pin("ana", "ana@exemplo.com", &ana.unlocked.public.to_bytes(), 1);
        let new = rec.unlocked.public.to_bytes();
        assert!(matches!(c.check("ana", "ana@exemplo.com", &new), PinCheck::Changed { .. }));
        // Sem declaração, nada muda; com ela, a fixação segue para a chave nova.
        assert!(!c.follow_key_changes("ana", &[], &new, 2));
        assert!(c.follow_key_changes("ana", &[rec.statement.to_bytes()], &new, 2));
        assert_eq!(c.check("ana", "ana@exemplo.com", &new), PinCheck::Known);
        assert_eq!(c.sign_keys("ana"), vec![rec.unlocked.public.sign.clone(), ana.unlocked.public.sign.clone()]);
        // Uma chave qualquer, sem cadeia até ela, continua recusada.
        let eve = create_account("eve", &SecretString::from("pw"), KdfParams::FLOOR).unwrap();
        assert!(!c.follow_key_changes("ana", &[rec.statement.to_bytes()], &eve.unlocked.public.to_bytes(), 3));
    }

    #[test]
    fn fingerprint_has_the_server_format() {
        let fp = account_fingerprint(&Account::new("x").public());
        assert!(fp.starts_with("SHA256:"));
        assert_eq!(fp.split(' ').count(), 8);
    }
}
