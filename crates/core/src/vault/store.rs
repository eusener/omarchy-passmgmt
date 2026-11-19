//! Operações sobre itens e cofres de uma conta destravada.
//!
//! O `VaultStore` cifra e decifra por cima do cache local: tudo o que vai para
//! o disco (e para o servidor, via outbox) é texto cifrado com a chave do
//! cofre, vinculado a cofre, item e época.

use std::collections::HashMap;

use zeroize::Zeroizing;

use super::cache::{Cache, CacheError, OutboxEntry, StoredItem, StoredVault};
use super::item::{self, AttachmentRef, Item, SchemaError, Timestamp};
use crate::crypto::envelope::Padding;
use crate::crypto::{CryptoError, Envelope, Purpose, SymmetricKey};

/// Revisões mantidas por item, no mínimo.
pub const HISTORY_KEEP: u32 = 50;
/// Revisões perdedoras de conflito ficam pelo menos este tempo.
pub const CONFLICT_KEEP_MS: i64 = 90 * DAY_MS;
/// Tamanho máximo de um anexo.
pub const MAX_ATTACHMENT_BYTES: u64 = 50 * 1024 * 1024;
/// Tempo na lixeira antes da remoção definitiva.
pub const TRASH_MS: i64 = 30 * DAY_MS;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Erros das operações do cofre.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Cache(#[from] CacheError),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error(transparent)]
    Schema(#[from] SchemaError),
    #[error("cofre {0} desconhecido ou sem chave")]
    UnknownVault(String),
    #[error("item {0} não encontrado")]
    NotFound(String),
    #[error("revisão {0} não encontrada")]
    NoSuchRevision(u64),
    #[error("cofre congelado por alerta de integridade")]
    Frozen,
    #[error("anexo de {size} bytes passa do limite de 50 MB")]
    AttachmentTooLarge { size: u64 },
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Uma revisão anterior, decifrada.
#[derive(Debug, Clone)]
pub struct Revision {
    pub rev: u64,
    pub created_at: Timestamp,
    pub conflict: bool,
    pub item: Item,
}

/// Um item na lixeira.
#[derive(Debug, Clone)]
pub struct TrashedItem {
    pub deleted_at: Timestamp,
    pub item: Item,
}

/// Chaves de um cofre, por época.
struct VaultKeys {
    current: u32,
    keys: HashMap<u32, SymmetricKey>,
}

/// Itens e cofres de uma conta destravada.
pub struct VaultStore {
    cache: Cache,
    vaults: HashMap<String, VaultKeys>,
}

impl VaultStore {
    pub fn new(cache: Cache) -> Self {
        Self { cache, vaults: HashMap::new() }
    }

    pub fn cache(&self) -> &Cache {
        &self.cache
    }

    pub fn cache_mut(&mut self) -> &mut Cache {
        &mut self.cache
    }

    /// Registra a chave de um cofre para uma época (cofres novos, entregas
    /// recebidas, épocas antigas desembrulhadas da cadeia).
    pub fn add_vault_key(&mut self, vault_id: &str, epoch: u32, key: SymmetricKey) {
        let entry = self
            .vaults
            .entry(vault_id.to_owned())
            .or_insert_with(|| VaultKeys { current: epoch, keys: HashMap::new() });
        entry.current = entry.current.max(epoch);
        entry.keys.insert(epoch, key);
    }

    /// Cria um cofre com nome cifrado e uma chave já gerada.
    pub fn create_vault(
        &mut self,
        vault_id: &str,
        name: &str,
        key: SymmetricKey,
        wrapped_key: Option<Vec<u8>>,
    ) -> Result<()> {
        let name_envelope =
            Envelope::seal(&key, Purpose::VaultName, &[vault_id.as_bytes()], name.as_bytes(), Padding::Bucket256)?;
        self.cache.put_vault(&StoredVault {
            vault_id: vault_id.to_owned(),
            name_envelope: Some(name_envelope.into_bytes()),
            epoch: 0,
            wrapped_key,
            frozen: false,
        })?;
        self.add_vault_key(vault_id, 0, key);
        Ok(())
    }

    pub fn rename_vault(&mut self, vault_id: &str, name: &str) -> Result<()> {
        let (epoch, key) = self.current_key(vault_id)?;
        let mut v = self.cache.vault(vault_id)?;
        let env = Envelope::seal(key, Purpose::VaultName, &[vault_id.as_bytes()], name.as_bytes(), Padding::Bucket256)?;
        v.name_envelope = Some(env.into_bytes());
        v.epoch = epoch;
        self.cache.put_vault(&v)?;
        Ok(())
    }

    /// Cifra um nome de cofre na época vigente, para a entrada `Rename`.
    pub fn seal_vault_name(&self, vault_id: &str, name: &str) -> Result<(u32, Vec<u8>)> {
        let (epoch, key) = self.current_key(vault_id)?;
        let env = Envelope::seal(key, Purpose::VaultName, &[vault_id.as_bytes()], name.as_bytes(), Padding::Bucket256)?;
        Ok((epoch, env.into_bytes()))
    }

    /// Grava o nome cifrado que veio do log de membros.
    pub fn set_vault_name_envelope(&mut self, vault_id: &str, envelope: &[u8]) -> Result<()> {
        let mut v = self.cache.vault(vault_id)?;
        if v.name_envelope.as_deref() != Some(envelope) {
            v.name_envelope = Some(envelope.to_vec());
            self.cache.put_vault(&v)?;
        }
        Ok(())
    }

    pub fn vault_name(&self, vault_id: &str) -> Result<String> {
        let v = self.cache.vault(vault_id)?;
        let env = v.name_envelope.ok_or_else(|| StoreError::UnknownVault(vault_id.to_owned()))?;
        // O nome é sempre cifrado com a chave da época em que foi gravado; tenta
        // da mais nova para a mais antiga.
        let keys = self.vaults.get(vault_id).ok_or_else(|| StoreError::UnknownVault(vault_id.to_owned()))?;
        let mut epochs: Vec<_> = keys.keys.keys().copied().collect();
        epochs.sort_unstable_by(|a, b| b.cmp(a));
        for e in epochs {
            if let Ok(plain) =
                Envelope::from_bytes(env.clone()).open(&keys.keys[&e], Purpose::VaultName, &[vault_id.as_bytes()])
            {
                return Ok(String::from_utf8_lossy(&plain).into_owned());
            }
        }
        Err(CryptoError::Decrypt.into())
    }

    /// Ids dos cofres com chave disponível.
    pub fn vault_ids(&self) -> Vec<String> {
        let mut ids: Vec<_> = self.vaults.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// Apaga um cofre e tudo o que há nele, localmente.
    pub fn delete_vault(&mut self, vault_id: &str) -> Result<()> {
        self.cache.delete_vault(vault_id)?;
        self.vaults.remove(vault_id);
        Ok(())
    }

    /// A época vigente do cofre e a chave dela.
    pub fn current_key(&self, vault_id: &str) -> Result<(u32, &SymmetricKey)> {
        let keys = self.vaults.get(vault_id).ok_or_else(|| StoreError::UnknownVault(vault_id.to_owned()))?;
        let key = keys.keys.get(&keys.current).ok_or_else(|| StoreError::UnknownVault(vault_id.to_owned()))?;
        Ok((keys.current, key))
    }

    fn key_for(&self, vault_id: &str, epoch: u32) -> Result<&SymmetricKey> {
        self.vaults
            .get(vault_id)
            .and_then(|k| k.keys.get(&epoch))
            .ok_or_else(|| StoreError::UnknownVault(vault_id.to_owned()))
    }

    fn ensure_not_frozen(&self, vault_id: &str) -> Result<()> {
        match self.cache.vault(vault_id) {
            Ok(v) if v.frozen => Err(StoreError::Frozen),
            _ => Ok(()),
        }
    }

    /// Cifra um item para o cofre, vinculado a cofre, item e época.
    pub fn seal_item(&self, vault_id: &str, item: &Item) -> Result<(u32, Vec<u8>)> {
        let (epoch, key) = self.current_key(vault_id)?;
        let plain = Zeroizing::new(item::encode(item));
        let env = with_item_context(vault_id, &item.id, epoch, |ctx| {
            Envelope::seal(key, Purpose::Item, ctx, &plain, Padding::Bucket256)
        })?;
        Ok((epoch, env.into_bytes()))
    }

    /// Decifra um item cifrado na época `epoch`.
    pub fn open_item(&self, vault_id: &str, item_id: &str, epoch: u32, envelope: &[u8]) -> Result<Item> {
        let key = self.key_for(vault_id, epoch)?;
        let env = Envelope::from_bytes(envelope.to_vec());
        let plain = with_item_context(vault_id, item_id, epoch, |ctx| env.open(key, Purpose::Item, ctx))?;
        let item = item::decode(&plain)?;
        if item.id != item_id {
            return Err(CryptoError::Decrypt.into());
        }
        Ok(item)
    }

    /// Cria ou altera um item: grava a nova versão (a anterior vai para o
    /// histórico) e enfileira o envio ao servidor.
    pub fn save_item(&mut self, vault_id: &str, item: &Item, now: Timestamp) -> Result<()> {
        self.ensure_not_frozen(vault_id)?;
        let (epoch, envelope) = self.seal_item(vault_id, item)?;
        let existing = match self.cache.item(vault_id, &item.id) {
            Ok(s) => Some(s),
            Err(CacheError::NotFound) => None,
            Err(e) => return Err(e.into()),
        };
        let base_rev = self.cache.base(vault_id, &item.id)?.map(|(rev, _, _)| rev);
        let rev = existing.as_ref().map(|s| s.rev + 1).unwrap_or(1);
        self.cache.put_item(
            &StoredItem {
                vault_id: vault_id.to_owned(),
                item_id: item.id.clone(),
                rev,
                epoch,
                envelope: envelope.clone(),
                deleted_at: None,
                pending: true,
            },
            now,
            false,
        )?;
        self.cache.enqueue(&OutboxEntry {
            id: 0,
            vault_id: vault_id.to_owned(),
            item_id: item.id.clone(),
            base_rev,
            epoch,
            envelope,
            deleted: false,
            created_at: now,
        })?;
        Ok(())
    }

    pub fn get_item(&self, vault_id: &str, item_id: &str) -> Result<Item> {
        let s = self.stored(vault_id, item_id)?;
        if s.deleted_at.is_some() {
            return Err(StoreError::NotFound(item_id.to_owned()));
        }
        self.open_item(vault_id, item_id, s.epoch, &s.envelope)
    }

    fn stored(&self, vault_id: &str, item_id: &str) -> Result<StoredItem> {
        match self.cache.item(vault_id, item_id) {
            Ok(s) => Ok(s),
            Err(CacheError::NotFound) => Err(StoreError::NotFound(item_id.to_owned())),
            Err(e) => Err(e.into()),
        }
    }

    /// Itens ativos (fora da lixeira) de um cofre.
    pub fn list_items(&self, vault_id: &str) -> Result<Vec<Item>> {
        self.cache
            .items(vault_id)?
            .into_iter()
            .filter(|s| s.deleted_at.is_none())
            .map(|s| self.open_item(vault_id, &s.item_id, s.epoch, &s.envelope))
            .collect()
    }

    /// Quantos itens (fora da lixeira) o cofre tem, sem decifrar nenhum.
    pub fn item_count(&self, vault_id: &str) -> Result<usize> {
        Ok(self.cache.items(vault_id)?.into_iter().filter(|s| s.deleted_at.is_none()).count())
    }

    /// Se o item tem alterações locais ainda não confirmadas pelo servidor.
    pub fn is_pending(&self, vault_id: &str, item_id: &str) -> Result<bool> {
        Ok(self.stored(vault_id, item_id)?.pending)
    }

    /// Manda o item para a lixeira. O conteúdo fica cifrado, restaurável.
    pub fn trash_item(&mut self, vault_id: &str, item_id: &str, now: Timestamp) -> Result<()> {
        self.ensure_not_frozen(vault_id)?;
        let mut s = self.stored(vault_id, item_id)?;
        s.deleted_at = Some(now);
        s.pending = true;
        self.cache.put_item(&s, now, false)?;
        self.cache.enqueue(&OutboxEntry {
            id: 0,
            vault_id: vault_id.to_owned(),
            item_id: item_id.to_owned(),
            base_rev: self.cache.base(vault_id, item_id)?.map(|b| b.0),
            epoch: s.epoch,
            envelope: s.envelope.clone(),
            deleted: true,
            created_at: now,
        })?;
        Ok(())
    }

    pub fn trash(&self, vault_id: &str) -> Result<Vec<TrashedItem>> {
        self.cache
            .items(vault_id)?
            .into_iter()
            .filter_map(|s| s.deleted_at.map(|d| (d, s)))
            .map(|(deleted_at, s)| {
                Ok(TrashedItem { deleted_at, item: self.open_item(vault_id, &s.item_id, s.epoch, &s.envelope)? })
            })
            .collect()
    }

    /// Tira o item da lixeira, com todo o seu histórico.
    pub fn restore_item(&mut self, vault_id: &str, item_id: &str, now: Timestamp) -> Result<()> {
        let s = self.stored(vault_id, item_id)?;
        if s.deleted_at.is_none() {
            return Ok(());
        }
        let mut item = self.open_item(vault_id, item_id, s.epoch, &s.envelope)?;
        item.updated_at = now;
        self.save_item(vault_id, &item, now)
    }

    /// Remove definitivamente os itens que estão na lixeira há mais de 30 dias.
    pub fn purge_expired_trash(&mut self, now: Timestamp) -> Result<usize> {
        let mut purged = 0;
        for vault_id in self.vault_ids() {
            for s in self.cache.items(&vault_id)? {
                if s.deleted_at.is_some_and(|d| now - d > TRASH_MS) {
                    self.cache.purge_item(&vault_id, &s.item_id)?;
                    purged += 1;
                }
            }
        }
        Ok(purged)
    }

    /// Versões anteriores do item, da mais nova para a mais antiga.
    pub fn history(&self, vault_id: &str, item_id: &str) -> Result<Vec<Revision>> {
        self.cache
            .revisions(vault_id, item_id)?
            .into_iter()
            .map(|r| {
                Ok(Revision {
                    rev: r.rev,
                    created_at: r.created_at,
                    conflict: r.conflict,
                    item: self.open_item(vault_id, item_id, r.epoch, &r.envelope)?,
                })
            })
            .collect()
    }

    /// Restaura uma versão anterior como a versão atual (a atual vai para o histórico).
    pub fn restore_revision(&mut self, vault_id: &str, item_id: &str, rev: u64, now: Timestamp) -> Result<()> {
        let mut item = self
            .history(vault_id, item_id)?
            .into_iter()
            .find(|r| r.rev == rev)
            .ok_or(StoreError::NoSuchRevision(rev))?
            .item;
        item.updated_at = now;
        self.save_item(vault_id, &item, now)
    }

    /// Move um item para outro cofre. O item é recifrado com a chave do
    /// destino e chega lá **sem** o histórico, para não expor senhas antigas
    /// aos membros do destino. No cofre de origem fica só a remoção.
    pub fn move_item(&mut self, from: &str, to: &str, item_id: &str, now: Timestamp) -> Result<()> {
        self.ensure_not_frozen(from)?;
        self.ensure_not_frozen(to)?;
        let mut item = self.get_item(from, item_id)?;
        item.updated_at = now;
        self.current_key(to)?;
        self.save_item(to, &item, now)?;
        let s = self.stored(from, item_id)?;
        self.cache.enqueue(&OutboxEntry {
            id: 0,
            vault_id: from.to_owned(),
            item_id: item_id.to_owned(),
            base_rev: self.cache.base(from, item_id)?.map(|b| b.0),
            epoch: s.epoch,
            envelope: s.envelope,
            deleted: true,
            created_at: now,
        })?;
        self.cache.purge_item(from, item_id)?;
        Ok(())
    }

    /// Recusa anexos acima de 50 MB antes de ler o arquivo inteiro.
    pub fn check_attachment_size(size: u64) -> Result<()> {
        if size > MAX_ATTACHMENT_BYTES {
            return Err(StoreError::AttachmentTooLarge { size });
        }
        Ok(())
    }

    /// Cifra e guarda um anexo, e o referencia no item.
    pub fn add_attachment(
        &mut self,
        vault_id: &str,
        item_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: &[u8],
        now: Timestamp,
    ) -> Result<AttachmentRef> {
        let mut item = self.get_item(vault_id, item_id)?;
        let reference = self.store_attachment(vault_id, file_name, mime_type, bytes)?;
        item.attachments.push(reference.clone());
        item.updated_at = now;
        self.save_item(vault_id, &item, now)?;
        Ok(reference)
    }

    /// Cifra e guarda um anexo sem mexer em item nenhum (importação e
    /// restauração, que gravam o item já com as referências, numa revisão só).
    pub fn store_attachment(
        &mut self,
        vault_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: &[u8],
    ) -> Result<AttachmentRef> {
        Self::check_attachment_size(bytes.len() as u64)?;
        self.ensure_not_frozen(vault_id)?;
        let (epoch, key) = self.current_key(vault_id)?;
        let id = crate::crypto::account::new_id()?;
        let env = with_item_context(vault_id, &id, epoch, |ctx| {
            Envelope::seal(key, Purpose::Attachment, ctx, bytes, Padding::Bucket256)
        })?;
        self.cache.put_attachment(&id, vault_id, env.as_bytes())?;
        Ok(AttachmentRef {
            id,
            file_name: file_name.to_owned(),
            mime_type: mime_type.to_owned(),
            size: bytes.len() as u64,
            epoch,
        })
    }

    /// Decifra um anexo.
    pub fn read_attachment(&self, vault_id: &str, reference: &AttachmentRef) -> Result<Zeroizing<Vec<u8>>> {
        let (stored_vault, envelope) = self.cache.attachment(&reference.id)?;
        if stored_vault != vault_id {
            return Err(CryptoError::Decrypt.into());
        }
        let key = self.key_for(vault_id, reference.epoch)?;
        let env = Envelope::from_bytes(envelope);
        Ok(with_item_context(vault_id, &reference.id, reference.epoch, |ctx| env.open(key, Purpose::Attachment, ctx))?)
    }

    /// Remove o anexo do item e apaga o arquivo cifrado.
    pub fn remove_attachment(
        &mut self,
        vault_id: &str,
        item_id: &str,
        attachment_id: &str,
        now: Timestamp,
    ) -> Result<()> {
        let mut item = self.get_item(vault_id, item_id)?;
        item.attachments.retain(|a| a.id != attachment_id);
        item.updated_at = now;
        self.save_item(vault_id, &item, now)?;
        self.cache.delete_attachment(attachment_id)?;
        Ok(())
    }

    /// Aplica a política de histórico: 50 revisões por item, conflitos por 90 dias.
    pub fn prune_history(&self, now: Timestamp) -> Result<usize> {
        Ok(self.cache.prune_revisions(HISTORY_KEEP, now - CONFLICT_KEEP_MS)?)
    }
}

/// Contexto de um item cifrado: cofre, item e época (u32 BE).
pub fn with_item_context<R>(vault_id: &str, item_id: &str, epoch: u32, f: impl FnOnce(&[&[u8]]) -> R) -> R {
    let e = epoch.to_be_bytes();
    f(&[vault_id.as_bytes(), item_id.as_bytes(), &e])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::item::{ItemData, Login};

    const T0: Timestamp = 1_700_000_000_000;

    fn store() -> VaultStore {
        let mut s = VaultStore::new(Cache::in_memory().unwrap());
        s.create_vault("pessoal", "Pessoal", SymmetricKey::generate().unwrap(), None).unwrap();
        s.create_vault("familia", "Família", SymmetricKey::generate().unwrap(), None).unwrap();
        s
    }

    fn login(id: &str, password: &str) -> Item {
        Item::new(
            id.into(),
            format!("Login {id}"),
            ItemData::Login(Login { username: "eu".into(), password: password.into(), ..Default::default() }),
            T0,
        )
    }

    fn password(item: &Item) -> &str {
        match &item.data {
            ItemData::Login(l) => &l.password,
            _ => panic!("não é login"),
        }
    }

    #[test]
    fn crud_and_vault_names() {
        let mut s = store();
        assert_eq!(s.vault_name("familia").unwrap(), "Família");
        s.rename_vault("familia", "Casa").unwrap();
        assert_eq!(s.vault_name("familia").unwrap(), "Casa");

        s.save_item("pessoal", &login("a", "1"), T0).unwrap();
        s.save_item("pessoal", &login("b", "2"), T0).unwrap();
        assert_eq!(s.list_items("pessoal").unwrap().len(), 2);
        assert!(s.is_pending("pessoal", "a").unwrap());
        assert_eq!(password(&s.get_item("pessoal", "a").unwrap()), "1");
        assert_eq!(s.cache().outbox().unwrap().len(), 2);
    }

    #[test]
    fn restore_old_revision() {
        let mut s = store();
        s.save_item("pessoal", &login("a", "antiga"), T0).unwrap();
        s.save_item("pessoal", &login("a", "nova"), T0 + 1).unwrap();
        let hist = s.history("pessoal", "a").unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(password(&hist[0].item), "antiga");
        s.restore_revision("pessoal", "a", hist[0].rev, T0 + 2).unwrap();
        assert_eq!(password(&s.get_item("pessoal", "a").unwrap()), "antiga");
        // A versão "nova" agora está no histórico.
        assert!(s.history("pessoal", "a").unwrap().iter().any(|r| password(&r.item) == "nova"));
    }

    #[test]
    fn trash_restore_and_expiry() {
        let mut s = store();
        s.save_item("pessoal", &login("a", "1"), T0).unwrap();
        s.save_item("pessoal", &login("a", "2"), T0 + 1).unwrap();
        s.trash_item("pessoal", "a", T0 + 10).unwrap();
        assert!(s.list_items("pessoal").unwrap().is_empty());
        assert!(matches!(s.get_item("pessoal", "a"), Err(StoreError::NotFound(_))));
        assert_eq!(s.trash("pessoal").unwrap().len(), 1);

        // Restaurado 10 dias depois: volta com o histórico.
        s.restore_item("pessoal", "a", T0 + 10 * DAY_MS).unwrap();
        assert_eq!(password(&s.get_item("pessoal", "a").unwrap()), "2");
        assert!(s.history("pessoal", "a").unwrap().iter().any(|r| password(&r.item) == "1"));

        // Lixeira com mais de 30 dias é esvaziada; com menos, não.
        s.save_item("pessoal", &login("b", "x"), T0).unwrap();
        s.trash_item("pessoal", "b", T0).unwrap();
        assert_eq!(s.purge_expired_trash(T0 + 29 * DAY_MS).unwrap(), 0);
        assert_eq!(s.purge_expired_trash(T0 + 31 * DAY_MS).unwrap(), 1);
        assert!(s.trash("pessoal").unwrap().is_empty());
    }

    #[test]
    fn move_without_history() {
        let mut s = store();
        s.save_item("pessoal", &login("a", "antiga"), T0).unwrap();
        s.save_item("pessoal", &login("a", "atual"), T0 + 1).unwrap();
        s.move_item("pessoal", "familia", "a", T0 + 2).unwrap();
        assert_eq!(password(&s.get_item("familia", "a").unwrap()), "atual");
        assert!(s.history("familia", "a").unwrap().is_empty(), "histórico não acompanha");
        assert!(matches!(s.get_item("pessoal", "a"), Err(StoreError::NotFound(_))));
        assert!(s.history("pessoal", "a").unwrap().is_empty());
        let outbox = s.cache().outbox().unwrap();
        assert!(outbox.iter().any(|e| e.vault_id == "pessoal" && e.deleted));
        assert!(outbox.iter().any(|e| e.vault_id == "familia" && !e.deleted));
    }

    #[test]
    fn ciphertext_is_bound_to_its_vault_and_item() {
        let mut s = store();
        s.save_item("pessoal", &login("a", "1"), T0).unwrap();
        let stored = s.cache().item("pessoal", "a").unwrap();
        // Copiar o texto cifrado para outro item ou cofre não funciona.
        assert!(s.open_item("pessoal", "b", stored.epoch, &stored.envelope).is_err());
        assert!(s.open_item("familia", "a", stored.epoch, &stored.envelope).is_err());
    }

    #[test]
    fn attachments_round_trip_and_limit() {
        let mut s = store();
        s.save_item("pessoal", &login("a", "1"), T0).unwrap();
        let pdf: Vec<u8> = (0..3 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
        let r = s.add_attachment("pessoal", "a", "rg.pdf", "application/pdf", &pdf, T0 + 1).unwrap();
        assert_eq!(r.size, pdf.len() as u64);
        assert_eq!(s.get_item("pessoal", "a").unwrap().attachments, vec![r.clone()]);
        assert_eq!(s.read_attachment("pessoal", &r).unwrap().as_slice(), pdf.as_slice());
        // Guardado cifrado: o conteúdo não aparece no cache.
        let (_, stored) = s.cache().attachment(&r.id).unwrap();
        assert!(!stored.windows(64).any(|w| w == &pdf[1000..1064]));
        // Outro cofre não lê.
        assert!(s.read_attachment("familia", &r).is_err());

        assert!(matches!(
            VaultStore::check_attachment_size(80 * 1024 * 1024),
            Err(StoreError::AttachmentTooLarge { size }) if size == 80 * 1024 * 1024
        ));
        assert!(VaultStore::check_attachment_size(MAX_ATTACHMENT_BYTES).is_ok());

        s.remove_attachment("pessoal", "a", &r.id, T0 + 2).unwrap();
        assert!(s.get_item("pessoal", "a").unwrap().attachments.is_empty());
        assert!(s.cache().attachment(&r.id).is_err());
    }

    #[test]
    fn frozen_vault_rejects_writes() {
        let mut s = store();
        let mut v = s.cache().vault("pessoal").unwrap();
        v.frozen = true;
        s.cache().put_vault(&v).unwrap();
        assert!(matches!(s.save_item("pessoal", &login("a", "1"), T0), Err(StoreError::Frozen)));
    }
}
