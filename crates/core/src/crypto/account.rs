//! Chaves de uma conta: criação, desbloqueio, troca de senha e troca da chave
//! de conta.
//!
//! ```text
//! AUK (senha + Secret Key) ─┐
//! KEK FIDO2 ────────────────┼─ embrulham ─▶ chave de conta (aleatória, 256 bits)
//! KEK desbloqueio rápido ───┘                     │ AEAD
//!                                                 ▼
//!                       chaves privadas (X-Wing + Ed25519/ML-DSA-65)
//! ```
//!
//! A chave de conta intermediária é o que torna a revogação de um método
//! real: trocar a chave de conta e recifrar as chaves privadas deixa sem uso
//! qualquer embrulho antigo, mesmo que alguém tenha guardado uma cópia dele e
//! ainda tenha o método revogado (uma chave FIDO2 perdida com o PIN, por
//! exemplo). Os itens não são recifrados: eles dependem das chaves de cofre,
//! que só são alcançadas pelas chaves privadas.

use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::envelope::Padding;
use super::kdf::{self, AuthSecret, KdfParams, KdfSalt, SecretKey};
use super::kem::{self, XWingPublicKey, XWingSecretKey};
use super::sign::{self, SigningPublicKey, SigningSecretKey};
use super::{CryptoError, Envelope, Purpose, Result, SymmetricKey, random_array};
use crate::vault::grants::VaultGrant;
use crate::vault::members::{MemberEntry, MemberOp};

/// Identificador do método "senha mestra + Secret Key".
pub const PASSWORD_METHOD: &str = "password";

/// Chaves privadas da conta.
pub struct AccountPrivateKeys {
    pub kem: XWingSecretKey,
    pub sign: SigningSecretKey,
}

impl AccountPrivateKeys {
    pub fn generate() -> Result<Self> {
        Ok(Self { kem: XWingSecretKey::generate()?, sign: SigningSecretKey::generate()? })
    }

    pub fn public(&self) -> AccountPublicKeys {
        AccountPublicKeys { kem: self.kem.public_key(), sign: self.sign.public_key() }
    }

    fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let mut out = Zeroizing::new(Vec::with_capacity(kem::SECRET_KEY_SIZE + sign::SECRET_KEY_SIZE));
        out.extend_from_slice(self.kem.expose());
        out.extend_from_slice(self.sign.expose());
        out
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != kem::SECRET_KEY_SIZE + sign::SECRET_KEY_SIZE {
            return Err(CryptoError::Format("chaves privadas com tamanho errado"));
        }
        let kem_bytes: [u8; kem::SECRET_KEY_SIZE] =
            bytes[..kem::SECRET_KEY_SIZE].try_into().expect("tamanho conferido");
        let sign_bytes: [u8; sign::SECRET_KEY_SIZE] =
            bytes[kem::SECRET_KEY_SIZE..].try_into().expect("tamanho conferido");
        Ok(Self { kem: XWingSecretKey::from_bytes(kem_bytes), sign: SigningSecretKey::from_bytes(sign_bytes) })
    }
}

/// Chaves públicas da conta, publicadas no servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountPublicKeys {
    pub kem: XWingPublicKey,
    pub sign: SigningPublicKey,
}

impl AccountPublicKeys {
    pub fn to_bytes(&self) -> Vec<u8> {
        [self.kem.as_bytes().as_slice(), self.sign.as_bytes().as_slice()].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != kem::PUBLIC_KEY_SIZE + sign::PUBLIC_KEY_SIZE {
            return Err(CryptoError::Format("chaves públicas com tamanho errado"));
        }
        Ok(Self {
            kem: XWingPublicKey::from_bytes(&bytes[..kem::PUBLIC_KEY_SIZE])?,
            sign: SigningPublicKey::from_bytes(&bytes[kem::PUBLIC_KEY_SIZE..])?,
        })
    }
}

/// A chave de conta embrulhada por um método de desbloqueio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrappedAccountKey {
    pub method_id: String,
    pub envelope: Vec<u8>,
    /// Dados públicos da chave FIDO2, quando o método é uma chave de segurança.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fido2: Option<super::fido::Fido2Method>,
}

/// O que o servidor guarda sobre as chaves de uma conta. Nada aqui decifra
/// coisa alguma sem a senha mestra e a Secret Key (ou outro método).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountKeyRecord {
    pub account_id: String,
    pub kdf_salt: KdfSalt,
    pub kdf_params: KdfParams,
    /// Chaves públicas (`AccountPublicKeys::to_bytes`).
    pub public_keys: Vec<u8>,
    /// Chaves privadas cifradas com a chave de conta.
    pub private_keys: Vec<u8>,
    /// A chave de conta embrulhada por cada método de desbloqueio.
    pub wrapped_account_keys: Vec<WrappedAccountKey>,
    /// Incrementa a cada troca da chave de conta.
    pub account_key_generation: u32,
}

/// Uma conta destravada, só em memória.
pub struct UnlockedAccount {
    pub account_id: String,
    pub account_key: SymmetricKey,
    pub private: AccountPrivateKeys,
    pub public: AccountPublicKeys,
}

/// Cofre Pessoal criado junto com a conta: um cofre de um membro só, com o
/// mesmo log assinado e a mesma entrega assinada dos cofres compartilhados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalVault {
    pub vault_id: String,
    /// Entrada de criação do log de membros, assinada pela conta.
    pub genesis: MemberEntry,
    /// A chave do cofre (época 0) entregue à própria conta, assinada.
    pub grant: VaultGrant,
}

/// Resultado do cadastro: o que vai ao servidor e o que fica com o usuário.
pub struct NewAccount {
    pub record: AccountKeyRecord,
    /// Vai para o Emergency Kit e para o dispositivo, nunca para o servidor.
    pub secret_key: SecretKey,
    /// O servidor guarda só um verificador deste segredo.
    pub auth: AuthSecret,
    pub personal_vault: PersonalVault,
    pub unlocked: UnlockedAccount,
}

/// Contexto do embrulho de chave de cofre: cofre, época, destinatário, concedente.
pub fn vault_grant_context<'a>(
    vault_id: &'a str,
    epoch: &'a [u8; 4],
    recipient: &'a str,
    granter: &'a str,
) -> [&'a [u8]; 4] {
    [vault_id.as_bytes(), epoch.as_slice(), recipient.as_bytes(), granter.as_bytes()]
}

/// Cria uma conta nova: Secret Key, chaves híbridas, chave de conta e cofre Pessoal.
pub fn create_account(account_id: &str, password: &SecretString, params: KdfParams) -> Result<NewAccount> {
    let secret_key = SecretKey::generate()?;
    let salt = KdfSalt::generate()?;
    let derived = kdf::derive(password, &secret_key, &salt, &params, account_id.as_bytes())?;

    let account_key = SymmetricKey::generate()?;
    let private = AccountPrivateKeys::generate()?;
    let public = private.public();

    let record = AccountKeyRecord {
        account_id: account_id.to_owned(),
        kdf_salt: salt,
        kdf_params: params,
        public_keys: public.to_bytes(),
        private_keys: encrypt_private_keys(&account_key, account_id, &private)?,
        wrapped_account_keys: vec![WrappedAccountKey {
            fido2: None,
            method_id: PASSWORD_METHOD.to_owned(),
            envelope: wrap_account_key(&derived.auk, account_id, PASSWORD_METHOD, &account_key)?,
        }],
        account_key_generation: 0,
    };

    let vault_id = new_id()?;
    let vault_key = SymmetricKey::generate()?;
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let genesis = MemberEntry::sign(
        &private.sign,
        &vault_id,
        0,
        [0; 32],
        account_id,
        now,
        0,
        MemberOp::Create { sign_key: public.sign.as_bytes().to_vec(), kem_key: public.kem.as_bytes().to_vec() },
    )?;
    let grant = VaultGrant::issue(&private.sign, account_id, account_id, &public.kem, &vault_id, 0, &vault_key)?;

    Ok(NewAccount {
        record,
        secret_key,
        auth: derived.auth,
        personal_vault: PersonalVault { vault_id, genesis, grant },
        unlocked: UnlockedAccount { account_id: account_id.to_owned(), account_key, private, public },
    })
}

/// Destrava com senha mestra e Secret Key. Devolve também o `auth_secret`, para
/// o login no servidor feito em seguida.
pub fn unlock_with_password(
    record: &AccountKeyRecord,
    password: &SecretString,
    secret_key: &SecretKey,
) -> Result<(UnlockedAccount, AuthSecret)> {
    let derived =
        kdf::derive(password, secret_key, &record.kdf_salt, &record.kdf_params, record.account_id.as_bytes())?;
    let unlocked = unlock_with_method(record, PASSWORD_METHOD, &derived.auk)?;
    Ok((unlocked, derived.auth))
}

/// Destrava com a KEK de um método (AUK, FIDO2 ou desbloqueio rápido).
pub fn unlock_with_method(record: &AccountKeyRecord, method_id: &str, kek: &SymmetricKey) -> Result<UnlockedAccount> {
    let wrapped = record.wrapped_account_keys.iter().find(|w| w.method_id == method_id).ok_or(CryptoError::Decrypt)?;
    let account_key = unwrap_account_key(kek, &record.account_id, method_id, &wrapped.envelope)?;
    unlock_with_account_key(record, account_key)
}

/// Destrava a partir da chave de conta já em mãos (desbloqueio rápido, que a
/// guarda embrulhada só na memória do daemon).
pub fn unlock_with_account_key(record: &AccountKeyRecord, account_key: SymmetricKey) -> Result<UnlockedAccount> {
    let private = decrypt_private_keys(&account_key, &record.account_id, &record.private_keys)?;
    let public = AccountPublicKeys::from_bytes(&record.public_keys)?;
    if private.public() != public {
        return Err(CryptoError::Format("chaves privadas não correspondem às públicas"));
    }
    Ok(UnlockedAccount { account_id: record.account_id.clone(), account_key, private, public })
}

/// Troca a senha mestra: novo salt e nova AUK reembrulham a mesma chave de
/// conta. Itens, chaves de cofre e chaves privadas não mudam.
pub fn change_password(
    record: &AccountKeyRecord,
    unlocked: &UnlockedAccount,
    secret_key: &SecretKey,
    new_password: &SecretString,
    params: KdfParams,
) -> Result<(AccountKeyRecord, AuthSecret)> {
    let salt = KdfSalt::generate()?;
    let derived = kdf::derive(new_password, secret_key, &salt, &params, record.account_id.as_bytes())?;
    let mut next = record.clone();
    next.kdf_salt = salt;
    next.kdf_params = params;
    let envelope = wrap_account_key(&derived.auk, &record.account_id, PASSWORD_METHOD, &unlocked.account_key)?;
    next.wrapped_account_keys.retain(|w| w.method_id != PASSWORD_METHOD);
    next.wrapped_account_keys.push(WrappedAccountKey { method_id: PASSWORD_METHOD.to_owned(), envelope, fido2: None });
    Ok((next, derived.auth))
}

/// Acrescenta (ou substitui) um método de desbloqueio com a sua KEK.
pub fn add_unlock_method(
    record: &AccountKeyRecord,
    unlocked: &UnlockedAccount,
    method_id: &str,
    kek: &SymmetricKey,
) -> Result<AccountKeyRecord> {
    let mut next = record.clone();
    let envelope = wrap_account_key(kek, &record.account_id, method_id, &unlocked.account_key)?;
    next.wrapped_account_keys.retain(|w| w.method_id != method_id);
    next.wrapped_account_keys.push(WrappedAccountKey { method_id: method_id.to_owned(), envelope, fido2: None });
    Ok(next)
}

/// Acrescenta uma chave de segurança FIDO2: a KEK vem do `hmac-secret` dela.
pub fn add_fido2_method(
    record: &AccountKeyRecord,
    unlocked: &UnlockedAccount,
    method: super::fido::Fido2Method,
    kek: &SymmetricKey,
) -> Result<AccountKeyRecord> {
    let method_id = method.method_id();
    let mut next = add_unlock_method(record, unlocked, &method_id, kek)?;
    if let Some(w) = next.wrapped_account_keys.iter_mut().find(|w| w.method_id == method_id) {
        w.fido2 = Some(method);
    }
    Ok(next)
}

/// Assina os bytes de um `AccountKeyRecord` alterado por um dispositivo da
/// conta (método novo ou removido). Os outros dispositivos só aceitam do
/// servidor um registro assinado pela própria conta: o servidor não consegue
/// devolver um método removido nem trocar o registro por outro.
pub fn sign_key_record(record_bytes: &[u8], sign: &SigningSecretKey) -> Result<Vec<u8>> {
    Ok(sign.sign(Purpose::UnlockMethod, record_bytes)?.as_bytes().to_vec())
}

pub fn verify_key_record(record_bytes: &[u8], signature: &[u8], public: &sign::SigningPublicKey) -> Result<()> {
    let sig = sign::CompositeSignature::from_bytes(signature)?;
    public.verify(Purpose::UnlockMethod, record_bytes, &sig)
}

impl UnlockedAccount {
    /// Chave local derivada das chaves privadas, que não mudam quando a chave
    /// de conta é trocada (remoção de método). Sela o que fica só neste
    /// dispositivo e precisa sobreviver a uma troca feita em outro.
    pub fn local_key(&self, label: &str) -> SymmetricKey {
        let ikm = self.private.to_bytes();
        let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(self.account_id.as_bytes()), &ikm);
        let mut out = Zeroizing::new([0u8; 32]);
        hk.expand(format!("omapasswd/v1/local/{label}").as_bytes(), out.as_mut()).expect("tamanho fixo");
        SymmetricKey::from_bytes(*out)
    }
}

/// Troca a chave de conta (revogação de método): gera uma chave nova, recifra
/// as chaves privadas e embrulha a nova chave só para os métodos em
/// `remaining`, cujas KEKs o usuário acabou de apresentar (senha digitada de
/// novo, toque nas chaves FIDO2 que ficam). Métodos não listados deixam de
/// existir, e embrulhos antigos passam a abrir só a chave de conta antiga.
pub fn rotate_account_key(
    record: &AccountKeyRecord,
    unlocked: &UnlockedAccount,
    remaining: &[(&str, &SymmetricKey)],
) -> Result<(AccountKeyRecord, UnlockedAccount)> {
    if remaining.is_empty() {
        return Err(CryptoError::Input("é preciso manter pelo menos um método de desbloqueio"));
    }
    let account_key = SymmetricKey::generate()?;
    let mut next = record.clone();
    next.private_keys = encrypt_private_keys(&account_key, &record.account_id, &unlocked.private)?;
    next.wrapped_account_keys = remaining
        .iter()
        .map(|(id, kek)| {
            Ok(WrappedAccountKey {
                method_id: (*id).to_owned(),
                envelope: wrap_account_key(kek, &record.account_id, id, &account_key)?,
                // Os dados públicos de uma chave FIDO2 que fica seguem com ela.
                fido2: record.wrapped_account_keys.iter().find(|w| w.method_id == *id).and_then(|w| w.fido2.clone()),
            })
        })
        .collect::<Result<_>>()?;
    next.account_key_generation = record.account_key_generation + 1;
    let private = AccountPrivateKeys::from_bytes(&unlocked.private.to_bytes())?;
    let rotated = UnlockedAccount {
        account_id: record.account_id.clone(),
        account_key,
        private,
        public: unlocked.public.clone(),
    };
    Ok((next, rotated))
}

fn wrap_account_key(
    kek: &SymmetricKey,
    account_id: &str,
    method_id: &str,
    account_key: &SymmetricKey,
) -> Result<Vec<u8>> {
    Ok(Envelope::seal(
        kek,
        Purpose::AccountKey,
        &[account_id.as_bytes(), method_id.as_bytes()],
        account_key.expose(),
        Padding::None,
    )?
    .into_bytes())
}

fn unwrap_account_key(kek: &SymmetricKey, account_id: &str, method_id: &str, envelope: &[u8]) -> Result<SymmetricKey> {
    let bytes = Envelope::from_bytes(envelope.to_vec()).open(
        kek,
        Purpose::AccountKey,
        &[account_id.as_bytes(), method_id.as_bytes()],
    )?;
    let arr: [u8; 32] =
        bytes.as_slice().try_into().map_err(|_| CryptoError::Format("chave de conta com tamanho errado"))?;
    Ok(SymmetricKey::from_bytes(arr))
}

fn encrypt_private_keys(account_key: &SymmetricKey, account_id: &str, private: &AccountPrivateKeys) -> Result<Vec<u8>> {
    Ok(Envelope::seal(account_key, Purpose::PrivateKeys, &[account_id.as_bytes()], &private.to_bytes(), Padding::None)?
        .into_bytes())
}

fn decrypt_private_keys(account_key: &SymmetricKey, account_id: &str, bytes: &[u8]) -> Result<AccountPrivateKeys> {
    let plain =
        Envelope::from_bytes(bytes.to_vec()).open(account_key, Purpose::PrivateKeys, &[account_id.as_bytes()])?;
    AccountPrivateKeys::from_bytes(&plain)
}

/// Identificador aleatório de 128 bits em hexadecimal.
pub fn new_id() -> Result<String> {
    let bytes: [u8; 16] = random_array()?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::envelope::Padding;
    use crate::vault::members::MemberLog;

    const P: KdfParams = KdfParams::FLOOR;

    fn pw(s: &str) -> SecretString {
        SecretString::from(s)
    }

    fn open_personal_vault(acct: &UnlockedAccount, vault: &PersonalVault) -> Result<SymmetricKey> {
        let known = acct.public.sign.clone();
        let log = MemberLog::verify(std::slice::from_ref(&vault.genesis), |id| {
            (id == acct.account_id).then(|| known.clone())
        })
        .map_err(|_| CryptoError::Signature)?;
        vault.grant.accept(&log, &acct.account_id, &acct.private.kem).map_err(|_| CryptoError::Decrypt)
    }

    #[test]
    fn create_then_unlock_with_password() {
        let new = create_account("acct-1", &pw("senha forte"), P).unwrap();
        let (unlocked, auth) = unlock_with_password(&new.record, &pw("senha forte"), &new.secret_key).unwrap();
        assert_eq!(unlocked.account_key, new.unlocked.account_key);
        assert_eq!(unlocked.public, new.unlocked.public);
        assert_eq!(auth, new.auth);
        assert!(open_personal_vault(&unlocked, &new.personal_vault).is_ok());
    }

    #[test]
    fn wrong_password_or_secret_key_fails_the_same_way() {
        let new = create_account("acct-1", &pw("senha forte"), P).unwrap();
        let wrong_pw = unlock_with_password(&new.record, &pw("senha fraca"), &new.secret_key).err();
        let wrong_sk = unlock_with_password(&new.record, &pw("senha forte"), &SecretKey::generate().unwrap()).err();
        assert_eq!(wrong_pw, Some(CryptoError::Decrypt));
        assert_eq!(wrong_sk, Some(CryptoError::Decrypt));
    }

    #[test]
    fn change_password_keeps_items_readable() {
        let new = create_account("acct-1", &pw("antiga"), P).unwrap();
        let vault_key = open_personal_vault(&new.unlocked, &new.personal_vault).unwrap();
        let item = Envelope::seal(&vault_key, Purpose::Item, &[b"v", b"i"], b"segredo", Padding::Bucket256).unwrap();

        let (record, auth) = change_password(&new.record, &new.unlocked, &new.secret_key, &pw("nova"), P).unwrap();
        assert_ne!(auth, new.auth);
        assert_ne!(record.kdf_salt, new.record.kdf_salt);
        assert!(
            unlock_with_password(&record, &pw("antiga"), &new.secret_key).is_err(),
            "senha antiga deixa de destravar"
        );

        let (unlocked, _) = unlock_with_password(&record, &pw("nova"), &new.secret_key).unwrap();
        let vault_key = open_personal_vault(&unlocked, &new.personal_vault).unwrap();
        assert_eq!(item.open(&vault_key, Purpose::Item, &[b"v", b"i"]).unwrap().as_slice(), b"segredo");
        // A chave de conta e as chaves privadas não mudaram.
        assert_eq!(record.private_keys, new.record.private_keys);
    }

    #[test]
    fn other_method_unlocks_too() {
        let new = create_account("acct-1", &pw("pw"), P).unwrap();
        let fido = SymmetricKey::generate().unwrap();
        let record = add_unlock_method(&new.record, &new.unlocked, "fido2:abc", &fido).unwrap();
        let unlocked = unlock_with_method(&record, "fido2:abc", &fido).unwrap();
        assert_eq!(unlocked.account_key, new.unlocked.account_key);
        // Um embrulho de um método não serve para o id de outro.
        let mut swapped = record.clone();
        let fido_env =
            swapped.wrapped_account_keys.iter().find(|w| w.method_id == "fido2:abc").unwrap().envelope.clone();
        swapped.wrapped_account_keys.push(WrappedAccountKey {
            method_id: "fido2:xyz".into(),
            envelope: fido_env,
            fido2: None,
        });
        assert!(unlock_with_method(&swapped, "fido2:xyz", &fido).is_err());
    }

    #[test]
    fn rotation_makes_old_wraps_useless() {
        let new = create_account("acct-1", &pw("pw"), P).unwrap();
        let lost = SymmetricKey::generate().unwrap();
        let record = add_unlock_method(&new.record, &new.unlocked, "fido2:perdida", &lost).unwrap();
        // O atacante guardou o embrulho antigo e tem a chave FIDO2 perdida (KEK).
        let stolen = record.wrapped_account_keys.iter().find(|w| w.method_id == "fido2:perdida").unwrap().clone();

        let auk = kdf::derive(&pw("pw"), &new.secret_key, &record.kdf_salt, &record.kdf_params, b"acct-1").unwrap().auk;
        let (rotated, unlocked) = rotate_account_key(&record, &new.unlocked, &[(PASSWORD_METHOD, &auk)]).unwrap();
        assert_eq!(rotated.account_key_generation, 1);
        assert!(rotated.wrapped_account_keys.iter().all(|w| w.method_id != "fido2:perdida"));

        // O embrulho roubado ainda abre a chave de conta ANTIGA...
        let old_key = unwrap_account_key(&lost, "acct-1", "fido2:perdida", &stolen.envelope).unwrap();
        assert_eq!(old_key, new.unlocked.account_key);
        // ...mas ela não decifra as chaves privadas atuais.
        assert_eq!(decrypt_private_keys(&old_key, "acct-1", &rotated.private_keys).err(), Some(CryptoError::Decrypt));
        // E reinserir o embrulho roubado no registro também não destrava.
        let mut forged = rotated.clone();
        forged.wrapped_account_keys.push(stolen);
        assert!(unlock_with_method(&forged, "fido2:perdida", &lost).is_err());

        // A senha continua destravando, com as mesmas chaves privadas e cofres.
        let (again, _) = unlock_with_password(&rotated, &pw("pw"), &new.secret_key).unwrap();
        assert_eq!(again.account_key, unlocked.account_key);
        assert!(open_personal_vault(&again, &new.personal_vault).is_ok());
    }

    #[test]
    fn rotation_requires_a_remaining_method() {
        let new = create_account("acct-1", &pw("pw"), P).unwrap();
        assert!(rotate_account_key(&new.record, &new.unlocked, &[]).is_err());
    }

    #[test]
    fn record_round_trips_through_json() {
        let new = create_account("acct-1", &pw("pw"), P).unwrap();
        let json = serde_json::to_string(&new.record).unwrap();
        let back: AccountKeyRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back, new.record);
        assert!(!json.contains(&*new.secret_key.to_display()));
    }

    #[test]
    fn fido2_method_survives_rotation_and_the_record_is_signed() {
        use super::super::fido::{Fido2Method, kek};
        let new = create_account("acct-1", &pw("senha forte"), P).unwrap();
        let method = |id: &[u8]| Fido2Method {
            credential_id: id.to_vec(),
            rp_id: "senhas.exemplo.com".into(),
            name: "YubiKey".into(),
            created_at: 1,
        };
        let (a, b) = (method(b"chave-a"), method(b"chave-b"));
        let (kek_a, kek_b) = (kek(&[1; 32], "acct-1", &a.method_id()), kek(&[2; 32], "acct-1", &b.method_id()));
        let rec = add_fido2_method(&new.record, &new.unlocked, a.clone(), &kek_a).unwrap();
        let rec = add_fido2_method(&rec, &new.unlocked, b.clone(), &kek_b).unwrap();
        assert!(unlock_with_method(&rec, &a.method_id(), &kek_a).is_ok());
        let local_before = new.unlocked.local_key("sessao");

        // Remove a chave A: a senha e a chave B ficam, com os dados públicos de B.
        let derived =
            kdf::derive(&pw("senha forte"), &new.secret_key, &rec.kdf_salt, &rec.kdf_params, b"acct-1").unwrap();
        let (rotated, unlocked) =
            rotate_account_key(&rec, &new.unlocked, &[(PASSWORD_METHOD, &derived.auk), (&b.method_id(), &kek_b)])
                .unwrap();
        assert!(unlock_with_method(&rotated, &a.method_id(), &kek_a).is_err());
        assert!(unlock_with_method(&rotated, &b.method_id(), &kek_b).is_ok());
        let kept = rotated.wrapped_account_keys.iter().find(|w| w.method_id == b.method_id()).unwrap();
        assert_eq!(kept.fido2.as_ref(), Some(&b));
        // A chave local não muda com a troca da chave de conta.
        assert_eq!(unlocked.local_key("sessao").expose(), local_before.expose());
        assert_ne!(unlocked.local_key("outra").expose(), local_before.expose());

        // Só um registro assinado pela conta é aceito.
        let bytes = serde_json::to_vec(&rotated).unwrap();
        let sig = sign_key_record(&bytes, &unlocked.private.sign).unwrap();
        assert!(verify_key_record(&bytes, &sig, &unlocked.public.sign).is_ok());
        let old = serde_json::to_vec(&rec).unwrap();
        assert!(verify_key_record(&old, &sig, &unlocked.public.sign).is_err());
    }
}
