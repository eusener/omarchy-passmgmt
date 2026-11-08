//! Fluxo "conta comprometida": troca tudo o que a conta tem de secreto.
//!
//! Gera nova Secret Key, novo salt, nova chave de conta e novos pares de
//! chaves, e produz uma declaração de troca de chave pública assinada pela
//! chave de assinatura antiga e pela nova. Os outros clientes (membros de
//! cofres compartilhados, dispositivos da conta) só aceitam as chaves novas se
//! as duas assinaturas conferirem: a antiga prova que é o mesmo dono, a nova
//! prova posse da chave nova. A rotação das chaves de cofre e o encerramento
//! das sessões são feitos pelas camadas de cofre e de servidor.

use secrecy::SecretString;

use super::account::{
    AccountKeyRecord, AccountPrivateKeys, AccountPublicKeys, PASSWORD_METHOD, UnlockedAccount, WrappedAccountKey,
};
use super::envelope::Padding;
use super::kdf::{self, AuthSecret, KdfParams, KdfSalt, SecretKey};
use super::sign::CompositeSignature;
use super::{CryptoError, Envelope, Purpose, Result, SymmetricKey};

/// Declaração de troca das chaves públicas de uma conta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChangeStatement {
    pub account_id: String,
    /// Geração nova (a antiga é `new_generation - 1`).
    pub new_generation: u32,
    pub old_public: Vec<u8>,
    pub new_public: Vec<u8>,
    pub signed_by_old: CompositeSignature,
    pub signed_by_new: CompositeSignature,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StatementWire {
    account_id: String,
    new_generation: u32,
    old_public: Vec<u8>,
    new_public: Vec<u8>,
    signed_by_old: Vec<u8>,
    signed_by_new: Vec<u8>,
}

impl KeyChangeStatement {
    /// Forma serializada, para o servidor guardar e os outros clientes conferirem.
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&StatementWire {
            account_id: self.account_id.clone(),
            new_generation: self.new_generation,
            old_public: self.old_public.clone(),
            new_public: self.new_public.clone(),
            signed_by_old: self.signed_by_old.as_bytes().to_vec(),
            signed_by_new: self.signed_by_new.as_bytes().to_vec(),
        })
        .expect("serializa")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let w: StatementWire = serde_json::from_slice(bytes).map_err(|_| CryptoError::Format("declaração"))?;
        Ok(Self {
            account_id: w.account_id,
            new_generation: w.new_generation,
            old_public: w.old_public,
            new_public: w.new_public,
            signed_by_old: CompositeSignature::from_bytes(&w.signed_by_old)?,
            signed_by_new: CompositeSignature::from_bytes(&w.signed_by_new)?,
        })
    }

    fn message(account_id: &str, generation: u32, old_public: &[u8], new_public: &[u8]) -> Vec<u8> {
        let mut m = Vec::new();
        for part in [account_id.as_bytes(), &generation.to_be_bytes(), old_public, new_public] {
            m.extend_from_slice(&(part.len() as u32).to_be_bytes());
            m.extend_from_slice(part);
        }
        m
    }

    /// Confere a declaração contra as chaves públicas que o cliente já
    /// conhecia (registradas antes). Devolve as chaves novas se ela for válida.
    pub fn verify(&self, known: &AccountPublicKeys) -> Result<AccountPublicKeys> {
        if known.to_bytes() != self.old_public {
            return Err(CryptoError::Signature);
        }
        let new = AccountPublicKeys::from_bytes(&self.new_public)?;
        let m = Self::message(&self.account_id, self.new_generation, &self.old_public, &self.new_public);
        known.sign.verify(Purpose::AccountKeyChange, &m, &self.signed_by_old)?;
        new.sign.verify(Purpose::AccountKeyChange, &m, &self.signed_by_new)?;
        Ok(new)
    }
}

/// Resultado da recuperação: tudo novo.
pub struct RecoveredAccount {
    pub record: AccountKeyRecord,
    /// Nova Secret Key, para o novo Emergency Kit.
    pub secret_key: SecretKey,
    pub auth: AuthSecret,
    pub statement: KeyChangeStatement,
    pub unlocked: UnlockedAccount,
    /// Geração da identidade da conta (incrementa a cada recuperação).
    pub identity_generation: u32,
}

/// Executa o fluxo de conta comprometida a partir da conta destravada.
pub fn recover_compromised(
    unlocked: &UnlockedAccount,
    identity_generation: u32,
    new_password: &SecretString,
    params: KdfParams,
) -> Result<RecoveredAccount> {
    let account_id = unlocked.account_id.clone();
    let secret_key = SecretKey::generate()?;
    let salt = KdfSalt::generate()?;
    let derived = kdf::derive(new_password, &secret_key, &salt, &params, account_id.as_bytes())?;

    let account_key = SymmetricKey::generate()?;
    let private = AccountPrivateKeys::generate()?;
    let public = private.public();
    let new_generation = identity_generation + 1;

    let old_public = unlocked.public.to_bytes();
    let new_public = public.to_bytes();
    let m = KeyChangeStatement::message(&account_id, new_generation, &old_public, &new_public);
    let statement = KeyChangeStatement {
        account_id: account_id.clone(),
        new_generation,
        signed_by_old: unlocked.private.sign.sign(Purpose::AccountKeyChange, &m)?,
        signed_by_new: private.sign.sign(Purpose::AccountKeyChange, &m)?,
        old_public,
        new_public: new_public.clone(),
    };

    let private_keys = Envelope::seal(
        &account_key,
        Purpose::PrivateKeys,
        &[account_id.as_bytes()],
        &[private.kem.expose().as_slice(), private.sign.expose().as_slice()].concat(),
        Padding::None,
    )?
    .into_bytes();
    let wrapped = Envelope::seal(
        &derived.auk,
        Purpose::AccountKey,
        &[account_id.as_bytes(), PASSWORD_METHOD.as_bytes()],
        account_key.expose(),
        Padding::None,
    )?
    .into_bytes();

    let record = AccountKeyRecord {
        account_id: account_id.clone(),
        kdf_salt: salt,
        kdf_params: params,
        public_keys: new_public,
        private_keys,
        wrapped_account_keys: vec![WrappedAccountKey {
            method_id: PASSWORD_METHOD.to_owned(),
            envelope: wrapped,
            fido2: None,
        }],
        account_key_generation: 0,
    };
    Ok(RecoveredAccount {
        record,
        secret_key,
        auth: derived.auth,
        statement,
        unlocked: UnlockedAccount { account_id, account_key, private, public },
        identity_generation: new_generation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::account::{create_account, unlock_with_password};

    const P: KdfParams = KdfParams::FLOOR;

    fn pw(s: &str) -> SecretString {
        SecretString::from(s)
    }

    #[test]
    fn old_secret_key_stops_working() {
        let new = create_account("acct-1", &pw("pw"), P).unwrap();
        let rec = recover_compromised(&new.unlocked, 0, &pw("pw-nova"), P).unwrap();
        assert_ne!(rec.secret_key, new.secret_key);
        assert!(unlock_with_password(&rec.record, &pw("pw-nova"), &new.secret_key).is_err());
        assert!(unlock_with_password(&rec.record, &pw("pw"), &new.secret_key).is_err());
        let (unlocked, auth) = unlock_with_password(&rec.record, &pw("pw-nova"), &rec.secret_key).unwrap();
        assert_eq!(unlocked.public, rec.unlocked.public);
        assert_ne!(unlocked.public, new.unlocked.public);
        assert_ne!(auth, new.auth);
    }

    #[test]
    fn statement_is_accepted_only_with_both_signatures() {
        let new = create_account("acct-1", &pw("pw"), P).unwrap();
        let rec = recover_compromised(&new.unlocked, 0, &pw("pw-nova"), P).unwrap();
        let accepted = rec.statement.verify(&new.unlocked.public).unwrap();
        assert_eq!(accepted, rec.unlocked.public);

        // Um terceiro que conhece só as chaves antigas não consegue forjar.
        let attacker = create_account("acct-x", &pw("pw"), P).unwrap();
        let mut forged = rec.statement.clone();
        forged.new_public = attacker.unlocked.public.to_bytes();
        assert!(forged.verify(&new.unlocked.public).is_err());

        let mut swapped = rec.statement.clone();
        swapped.signed_by_old = rec.statement.signed_by_new.clone();
        assert!(swapped.verify(&new.unlocked.public).is_err());

        // Declaração para outra chave antiga (de outra conta) é recusada.
        assert!(rec.statement.verify(&attacker.unlocked.public).is_err());

        // Ida e volta pela forma serializada.
        let back = KeyChangeStatement::from_bytes(&rec.statement.to_bytes()).unwrap();
        assert_eq!(back, rec.statement);
    }
}
