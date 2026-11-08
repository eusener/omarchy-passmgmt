//! Formato `.opwbackup`: um tar (manifesto JSON + anexos) cifrado com
//! XChaCha20-Poly1305 em blocos de 64 KiB (construção STREAM: prefixo de
//! nonce aleatório, contador de 32 bits e marca de último bloco, que impede
//! truncar, reordenar ou emendar blocos sem a decifração falhar).
//!
//! Duas formas de chave, indicadas no cabeçalho:
//!
//! - **Senha escolhida** (exportação manual): Argon2id da senha com salt e
//!   parâmetros no cabeçalho.
//! - **Emergency Kit** (backup automático): o cabeçalho leva o registro de
//!   chaves da conta (o mesmo que o servidor guarda, que nada decifra sem a
//!   senha mestra e a Secret Key). A senha mestra e a Secret Key derivam a
//!   AUK, que desembrulha a chave de conta; a chave do arquivo vem de
//!   `HKDF(chave de conta, salt do arquivo)`. Restaurar não precisa de
//!   servidor nem de outra senha, e o daemon grava o backup destravado por
//!   qualquer método, sem guardar a senha mestra.
//!
//! O cabeçalho inteiro entra nos dados autenticados de todos os blocos.

use std::collections::BTreeMap;
use std::io::Read;

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use crate::crypto::account::{AccountKeyRecord, UnlockedAccount, unlock_with_password};
use crate::crypto::kdf::{KdfParams, SecretKey};
use crate::crypto::{SymmetricKey, random_array};
use crate::vault::item::{Item, Timestamp};

const MAGIC: &[u8; 9] = b"OPWBACKUP";
const VERSION: u8 = 1;
const KIND_PASSWORD: u8 = 1;
const KIND_KIT: u8 = 2;
const CHUNK: usize = 64 * 1024;
const TAG: usize = 16;
const PREFIX: usize = 19;

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("não é um arquivo .opwbackup")]
    NotABackup,
    #[error("backup de uma versão mais nova do omapasswd")]
    TooNew,
    #[error("senha incorreta ou arquivo corrompido")]
    Decrypt,
    #[error("este backup é do Emergency Kit: informe a senha mestra e a Secret Key")]
    NeedsKit,
    #[error("este backup usa a senha escolhida na exportação")]
    NeedsPassword,
    #[error("conteúdo inválido: {0}")]
    Content(String),
    #[error(transparent)]
    Crypto(#[from] crate::crypto::CryptoError),
}

pub type Result<T> = std::result::Result<T, BackupError>;

/// Como o arquivo foi cifrado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Kind {
    Password,
    Kit { account_id: String },
}

/// O que o usuário informa para abrir.
pub enum Secret<'a> {
    Password(&'a SecretString),
    Kit { password: &'a SecretString, secret_key: &'a SecretKey },
}

// ---- conteúdo ----

/// Uma versão anterior de um item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionDump {
    pub rev: u64,
    pub created_at: Timestamp,
    pub item: Item,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDump {
    pub item: Item,
    /// Da mais antiga para a mais nova.
    #[serde(default)]
    pub history: Vec<RevisionDump>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultDump {
    pub vault_id: String,
    pub name: String,
    /// O cofre Pessoal da conta (na restauração, vai para o Pessoal do destino).
    pub personal: bool,
    pub items: Vec<ItemDump>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDump {
    pub account_id: String,
    pub email: String,
    pub server_url: String,
    pub vaults: Vec<VaultDump>,
}

/// O manifesto do backup. Os anexos ficam ao lado, em
/// `attachments/<vault_id>/<attachment_id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub created_at: Timestamp,
    pub accounts: Vec<AccountDump>,
}

/// Manifesto e anexos, em claro (só em memória).
pub struct Contents {
    pub manifest: Manifest,
    pub attachments: BTreeMap<String, Zeroizing<Vec<u8>>>,
}

pub fn attachment_path(vault_id: &str, attachment_id: &str) -> String {
    format!("attachments/{vault_id}/{attachment_id}")
}

/// Empacota num tar.
pub fn pack(contents: &Contents) -> Result<Zeroizing<Vec<u8>>> {
    let mut builder = tar::Builder::new(Vec::new());
    let mut add = |path: &str, data: &[u8]| -> Result<()> {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o600);
        header.set_mtime(0);
        header.set_cksum();
        builder.append_data(&mut header, path, data).map_err(|e| BackupError::Content(e.to_string()))
    };
    let manifest = Zeroizing::new(serde_json::to_vec(&contents.manifest).expect("serializa"));
    add("manifest.json", &manifest)?;
    for (path, data) in &contents.attachments {
        add(path, data)?;
    }
    Ok(Zeroizing::new(builder.into_inner().map_err(|e| BackupError::Content(e.to_string()))?))
}

/// Desempacota o tar.
pub fn unpack(tar_bytes: &[u8]) -> Result<Contents> {
    let bad = |e: &dyn std::fmt::Display| BackupError::Content(e.to_string());
    let mut archive = tar::Archive::new(tar_bytes);
    let mut manifest = None;
    let mut attachments = BTreeMap::new();
    for entry in archive.entries().map_err(|e| bad(&e))? {
        let mut entry = entry.map_err(|e| bad(&e))?;
        let path = entry.path().map_err(|e| bad(&e))?.to_string_lossy().into_owned();
        let mut data = Zeroizing::new(Vec::new());
        entry.read_to_end(&mut data).map_err(|e| bad(&e))?;
        if path == "manifest.json" {
            manifest = Some(serde_json::from_slice::<Manifest>(&data).map_err(|e| bad(&e))?);
        } else if path.starts_with("attachments/") {
            attachments.insert(path, data);
        }
    }
    let manifest = manifest.ok_or_else(|| BackupError::Content("sem manifest.json".into()))?;
    if manifest.format > 1 {
        return Err(BackupError::TooNew);
    }
    Ok(Contents { manifest, attachments })
}

// ---- cifra ----

fn argon(password: &SecretString, salt: &[u8; 16], p: &KdfParams) -> Result<Zeroizing<[u8; 32]>> {
    p.check()?;
    let params = Params::new(p.memory_kib, p.iterations, p.parallelism, Some(32))
        .map_err(|_| crate::crypto::CryptoError::Input("parâmetros de derivação inválidos"))?;
    let normalized = Zeroizing::new(password.expose_secret().nfkd().collect::<String>());
    if normalized.is_empty() {
        return Err(crate::crypto::CryptoError::Input("senha vazia").into());
    }
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(normalized.as_bytes(), salt, out.as_mut())
        .map_err(|_| crate::crypto::CryptoError::Input("falha no Argon2id"))?;
    Ok(out)
}

fn expand(ikm: &[u8], salt: &[u8], info: &str) -> SymmetricKey {
    let mut out = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(salt), ikm).expand(info.as_bytes(), out.as_mut()).expect("tamanho fixo");
    SymmetricKey::from_bytes(*out)
}

fn kit_key(account_key: &SymmetricKey, salt: &[u8; 16]) -> SymmetricKey {
    expand(account_key.expose(), salt, "omapasswd/v1/backup/kit")
}

fn stream(key: &SymmetricKey, header: &[u8], prefix: &[u8; PREFIX], plain: &[u8]) -> Result<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(&(*key.expose()).into());
    let chunks: Vec<&[u8]> = if plain.is_empty() { vec![&[][..]] } else { plain.chunks(CHUNK).collect() };
    let mut out = Vec::with_capacity(plain.len() + chunks.len() * TAG);
    for (i, chunk) in chunks.iter().enumerate() {
        let nonce = nonce(prefix, i as u32, i + 1 == chunks.len());
        let ct = cipher
            .encrypt(&XNonce::from(nonce), Payload { msg: chunk, aad: header })
            .map_err(|_| crate::crypto::CryptoError::Decrypt)?;
        out.extend_from_slice(&ct);
    }
    Ok(out)
}

fn nonce(prefix: &[u8; PREFIX], counter: u32, last: bool) -> [u8; 24] {
    let mut n = [0u8; 24];
    n[..PREFIX].copy_from_slice(prefix);
    n[PREFIX..PREFIX + 4].copy_from_slice(&counter.to_be_bytes());
    n[23] = u8::from(last);
    n
}

fn unstream(key: &SymmetricKey, header: &[u8], prefix: &[u8], body: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let prefix: &[u8; PREFIX] = prefix.try_into().map_err(|_| BackupError::NotABackup)?;
    let cipher = XChaCha20Poly1305::new(&(*key.expose()).into());
    let mut out = Zeroizing::new(Vec::with_capacity(body.len()));
    let mut offset = 0;
    let mut counter = 0u32;
    loop {
        let end = (offset + CHUNK + TAG).min(body.len());
        let last = end == body.len();
        if end - offset < TAG {
            return Err(BackupError::Decrypt);
        }
        let plain = cipher
            .decrypt(&XNonce::from(nonce(prefix, counter, last)), Payload { msg: &body[offset..end], aad: header })
            .map_err(|_| BackupError::Decrypt)?;
        out.extend_from_slice(&plain);
        if last {
            return Ok(out);
        }
        offset = end;
        counter = counter.checked_add(1).ok_or(BackupError::Decrypt)?;
    }
}

/// Cifra com uma senha escolhida pelo usuário.
pub fn seal_with_password(plain: &[u8], password: &SecretString, params: KdfParams) -> Result<Vec<u8>> {
    let salt: [u8; 16] = random_array()?;
    let prefix: [u8; PREFIX] = random_array()?;
    let mut header = Vec::new();
    header.extend_from_slice(MAGIC);
    header.extend_from_slice(&[VERSION, KIND_PASSWORD]);
    for n in [params.memory_kib, params.iterations, params.parallelism] {
        header.extend_from_slice(&n.to_be_bytes());
    }
    header.extend_from_slice(&salt);
    header.extend_from_slice(&prefix);
    let k = argon(password, &salt, &params)?;
    let key = expand(k.as_ref(), &salt, "omapasswd/v1/backup/password");
    let body = stream(&key, &header, &prefix, plain)?;
    Ok([header, body].concat())
}

/// Cifra para o Emergency Kit da conta destravada.
pub fn seal_with_account(plain: &[u8], unlocked: &UnlockedAccount, record: &AccountKeyRecord) -> Result<Vec<u8>> {
    let salt: [u8; 16] = random_array()?;
    let prefix: [u8; PREFIX] = random_array()?;
    let record_bytes = serde_json::to_vec(record).expect("serializa");
    let mut header = Vec::new();
    header.extend_from_slice(MAGIC);
    header.extend_from_slice(&[VERSION, KIND_KIT]);
    header.extend_from_slice(&(record_bytes.len() as u32).to_be_bytes());
    header.extend_from_slice(&record_bytes);
    header.extend_from_slice(&salt);
    header.extend_from_slice(&prefix);
    let body = stream(&kit_key(&unlocked.account_key, &salt), &header, &prefix, plain)?;
    Ok([header, body].concat())
}

struct Header<'a> {
    bytes: &'a [u8],
    kind: u8,
    params: Option<KdfParams>,
    record: Option<AccountKeyRecord>,
    salt: [u8; 16],
    prefix: &'a [u8],
    body: &'a [u8],
}

fn header(file: &[u8]) -> Result<Header<'_>> {
    if file.len() < MAGIC.len() + 2 || &file[..MAGIC.len()] != MAGIC {
        return Err(BackupError::NotABackup);
    }
    if file[MAGIC.len()] != VERSION {
        return Err(BackupError::TooNew);
    }
    let kind = file[MAGIC.len() + 1];
    let mut pos = MAGIC.len() + 2;
    let take = |pos: &mut usize, n: usize| -> Result<&[u8]> {
        let s = file.get(*pos..*pos + n).ok_or(BackupError::NotABackup)?;
        *pos += n;
        Ok(s)
    };
    let u32_at = |b: &[u8]| u32::from_be_bytes(b.try_into().expect("4 bytes"));
    let (params, record) = match kind {
        KIND_PASSWORD => {
            let p = KdfParams {
                memory_kib: u32_at(take(&mut pos, 4)?),
                iterations: u32_at(take(&mut pos, 4)?),
                parallelism: u32_at(take(&mut pos, 4)?),
            };
            (Some(p), None)
        }
        KIND_KIT => {
            let len = u32_at(take(&mut pos, 4)?) as usize;
            let record: AccountKeyRecord =
                serde_json::from_slice(take(&mut pos, len)?).map_err(|_| BackupError::NotABackup)?;
            (None, Some(record))
        }
        _ => return Err(BackupError::TooNew),
    };
    let salt: [u8; 16] = take(&mut pos, 16)?.try_into().expect("16 bytes");
    let prefix_start = pos;
    take(&mut pos, PREFIX)?;
    Ok(Header { bytes: &file[..pos], kind, params, record, salt, prefix: &file[prefix_start..pos], body: &file[pos..] })
}

/// Lê só o cabeçalho: senha escolhida ou Emergency Kit (de qual conta).
pub fn kind(file: &[u8]) -> Result<Kind> {
    let h = header(file)?;
    Ok(match h.record {
        Some(r) => Kind::Kit { account_id: r.account_id },
        None => Kind::Password,
    })
}

/// Decifra com o que o usuário informou.
pub fn open(file: &[u8], secret: Secret<'_>) -> Result<Zeroizing<Vec<u8>>> {
    let h = header(file)?;
    let key = match (h.kind, secret) {
        (KIND_PASSWORD, Secret::Password(pw)) => {
            let k = argon(pw, &h.salt, h.params.as_ref().expect("lido"))?;
            expand(k.as_ref(), &h.salt, "omapasswd/v1/backup/password")
        }
        (KIND_KIT, Secret::Kit { password, secret_key }) => {
            let record = h.record.as_ref().expect("lido");
            let (unlocked, _) = unlock_with_password(record, password, secret_key).map_err(|_| BackupError::Decrypt)?;
            kit_key(&unlocked.account_key, &h.salt)
        }
        (KIND_PASSWORD, _) => return Err(BackupError::NeedsPassword),
        _ => return Err(BackupError::NeedsKit),
    };
    unstream(&key, h.bytes, h.prefix, h.body)
}

/// Decifra um backup do Kit com a chave de conta já destravada (verificação
/// de backup pelo daemon, sem pedir a senha de novo).
pub fn open_with_account(file: &[u8], unlocked: &UnlockedAccount) -> Result<Zeroizing<Vec<u8>>> {
    let h = header(file)?;
    if h.kind != KIND_KIT {
        return Err(BackupError::NeedsPassword);
    }
    unstream(&kit_key(&unlocked.account_key, &h.salt), h.bytes, h.prefix, h.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::account::create_account;
    use crate::vault::item::ItemData;

    fn contents() -> Contents {
        let item = Item::new("i1".into(), "Nota".into(), ItemData::SecureNote, 5);
        let mut old = item.clone();
        old.title = "Nota antiga".into();
        Contents {
            manifest: Manifest {
                format: 1,
                created_at: 1,
                accounts: vec![AccountDump {
                    account_id: "a".into(),
                    email: "ana@exemplo.com".into(),
                    server_url: "https://exemplo".into(),
                    vaults: vec![VaultDump {
                        vault_id: "v".into(),
                        name: "Pessoal".into(),
                        personal: true,
                        items: vec![ItemDump {
                            item,
                            history: vec![RevisionDump { rev: 1, created_at: 2, item: old }],
                        }],
                    }],
                }],
            },
            // Maior que um bloco, para passar por vários.
            attachments: BTreeMap::from([(attachment_path("v", "x"), Zeroizing::new(vec![7u8; 3 * CHUNK + 5]))]),
        }
    }

    #[test]
    fn password_backup_round_trip_and_tampering() {
        let pw = SecretString::from("senha do backup");
        let plain = pack(&contents()).unwrap();
        let file = seal_with_password(&plain, &pw, KdfParams::FLOOR).unwrap();
        assert_eq!(kind(&file).unwrap(), Kind::Password);
        let back = unpack(&open(&file, Secret::Password(&pw)).unwrap()).unwrap();
        assert_eq!(back.manifest, contents().manifest);
        assert_eq!(back.attachments, contents().attachments);

        assert!(matches!(open(&file, Secret::Password(&SecretString::from("outra"))), Err(BackupError::Decrypt)));
        // Truncar no limite de um bloco, trocar um byte ou mexer no cabeçalho: falha.
        let header_len = file.len() - (plain.len() + plain.len().div_ceil(CHUNK) * TAG);
        let cut = &file[..header_len + CHUNK + TAG];
        assert!(open(cut, Secret::Password(&pw)).is_err());
        let mut flipped = file.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert!(open(&flipped, Secret::Password(&pw)).is_err());
        let mut weaker = file.clone();
        weaker[MAGIC.len() + 5] ^= 1;
        assert!(open(&weaker, Secret::Password(&pw)).is_err());
        assert!(matches!(open(b"PK\x03\x04", Secret::Password(&pw)), Err(BackupError::NotABackup)));
    }

    #[test]
    fn kit_backup_opens_with_master_password_and_secret_key_only() {
        let pw = SecretString::from("senha mestra");
        let account = create_account("conta-1", &pw, KdfParams::FLOOR).unwrap();
        let plain = pack(&contents()).unwrap();
        let file = seal_with_account(&plain, &account.unlocked, &account.record).unwrap();
        assert_eq!(kind(&file).unwrap(), Kind::Kit { account_id: "conta-1".into() });
        // Sem servidor: só o arquivo, a senha mestra e a Secret Key.
        let back = open(&file, Secret::Kit { password: &pw, secret_key: &account.secret_key }).unwrap();
        assert_eq!(unpack(&back).unwrap().manifest, contents().manifest);
        assert_eq!(open_with_account(&file, &account.unlocked).unwrap(), plain);

        let wrong_sk = SecretKey::generate().unwrap();
        assert!(open(&file, Secret::Kit { password: &pw, secret_key: &wrong_sk }).is_err());
        assert!(matches!(open(&file, Secret::Password(&pw)), Err(BackupError::NeedsKit)));
    }
}
