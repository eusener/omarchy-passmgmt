//! Operações sobre os itens de uma conta destravada: salvar, apagar para a
//! lixeira e desfazer, restaurar revisões, anexos e chaves SSH. Tudo grava no
//! cache local e vai para a fila do sync: funciona offline.

use zeroize::Zeroizing;

use crate::vault::formats;
use crate::vault::item::{AttachmentRef, Item, ItemData, Login, SCHEMA_VERSION, SshKey, WifiSecurity};
use crate::vault::ssh::{self, KeyType, SshError};
use crate::vault::store::VaultStore;
use crate::vault::totp::Totp;

use super::{Error, OpenAccount, now_ms};

fn store_error(e: crate::vault::store::StoreError) -> Error {
    Error::Internal(e.to_string())
}

/// Tipo MIME pelo nome do arquivo, para o app abrir o anexo no visualizador certo.
pub fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("txt" | "md") => "text/plain",
        Some("json") => "application/json",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Converte dados antigos para o formato atual antes de gravar.
pub fn migrate(item: &mut Item) {
    if let ItemData::Identity(i) = &mut item.data {
        i.migrate_document();
    }
}

impl OpenAccount {
    /// Membro somente leitura não grava nem localmente: a alteração ficaria na
    /// fila para sempre, recusada pelo servidor.
    pub fn require_write(&self, vault_id: &str) -> Result<(), Error> {
        match super::sharing::vault_info(self, vault_id).0 {
            Some("read") => Err(Error::ReadOnly("você só tem permissão de leitura neste cofre".into())),
            _ => Ok(()),
        }
    }

    /// Grava o item inteiro (criar ou editar). Um item sem `id` é novo: ganha
    /// id e data de criação. Devolve o item como foi gravado.
    pub fn save_item(&mut self, vault_id: &str, mut item: Item) -> Result<Item, Error> {
        if item.title.trim().is_empty() {
            return Err(Error::Invalid("o título não pode ficar vazio".into()));
        }
        if let ItemData::Login(Login { totp: Some(t), .. }) = &item.data {
            Totp::parse(t).map_err(|e| Error::Invalid(e.to_string()))?;
        }
        self.require_write(vault_id)?;
        let now = now_ms();
        if item.id.trim().is_empty() {
            item.id = crate::crypto::account::new_id().map_err(Error::internal)?;
            item.created_at = now;
        }
        if item.created_at == 0 {
            item.created_at = now;
        }
        item.schema = SCHEMA_VERSION;
        item.updated_at = now;
        migrate(&mut item);
        self.store.save_item(vault_id, &item, now).map_err(store_error)?;
        Ok(item)
    }

    /// Manda o item para a lixeira do cofre.
    pub fn trash_item(&mut self, vault_id: &str, item_id: &str) -> Result<(), Error> {
        self.require_write(vault_id)?;
        self.store.trash_item(vault_id, item_id, now_ms()).map_err(store_error)
    }

    /// Tira o item da lixeira: o "Desfazer" logo depois de apagar e o
    /// "Restaurar" da lixeira.
    pub fn restore_item(&mut self, vault_id: &str, item_id: &str) -> Result<(), Error> {
        self.require_write(vault_id)?;
        self.store.restore_item(vault_id, item_id, now_ms()).map_err(store_error)
    }

    /// Volta o item a uma revisão anterior, numa revisão nova.
    pub fn restore_revision(&mut self, vault_id: &str, item_id: &str, rev: u64) -> Result<(), Error> {
        self.require_write(vault_id)?;
        self.store.restore_revision(vault_id, item_id, rev, now_ms()).map_err(store_error)
    }

    /// Cifra e anexa um arquivo ao item (até 50 MB). Offline, o anexo fica na
    /// fila e sobe no próximo sync.
    pub fn add_attachment(
        &mut self,
        vault_id: &str,
        item_id: &str,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<AttachmentRef, Error> {
        VaultStore::check_attachment_size(bytes.len() as u64).map_err(|e| Error::Invalid(e.to_string()))?;
        self.require_write(vault_id)?;
        let name = Some(file_name.trim()).filter(|n| !n.is_empty()).unwrap_or("anexo");
        self.store
            .add_attachment(vault_id, item_id, name, mime_for(name), bytes, now_ms())
            .map_err(|e| Error::Invalid(e.to_string()))
    }

    /// Conteúdo decifrado de um anexo já baixado.
    pub fn read_attachment(
        &self,
        vault_id: &str,
        item_id: &str,
        attachment_id: &str,
    ) -> Result<(AttachmentRef, Zeroizing<Vec<u8>>), Error> {
        let item = self.store.get_item(vault_id, item_id).map_err(|e| Error::NotFound(e.to_string()))?;
        let reference = item
            .attachments
            .iter()
            .find(|a| a.id == attachment_id)
            .ok_or_else(|| Error::NotFound("anexo não encontrado".into()))?;
        let bytes = self.store.read_attachment(vault_id, reference).map_err(|_| {
            Error::NotFound("o anexo ainda não foi baixado do servidor; sincronize e tente de novo".into())
        })?;
        Ok((reference.clone(), bytes))
    }

    /// Tira o anexo do item. A cópia do servidor fica, porque versões
    /// anteriores do item no histórico ainda a citam.
    pub fn remove_attachment(&mut self, vault_id: &str, item_id: &str, attachment_id: &str) -> Result<(), Error> {
        let mut item = self.store.get_item(vault_id, item_id).map_err(|e| Error::NotFound(e.to_string()))?;
        if !item.attachments.iter().any(|a| a.id == attachment_id) {
            return Err(Error::NotFound("anexo não encontrado".into()));
        }
        self.require_write(vault_id)?;
        item.attachments.retain(|a| a.id != attachment_id);
        item.updated_at = now_ms();
        self.store.save_item(vault_id, &item, item.updated_at).map_err(store_error)
    }

    /// Guarda uma chave SSH gerada ou importada como item novo. Sem título,
    /// usa o comentário da chave.
    pub fn save_ssh_key(&mut self, vault_id: &str, title: Option<String>, key: SshKey) -> Result<Item, Error> {
        let title = title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| {
            Some(ssh::comment(&key)).filter(|c| !c.is_empty()).unwrap_or_else(|| "Chave SSH".into())
        });
        self.require_write(vault_id)?;
        let now = now_ms();
        let id = crate::crypto::account::new_id().map_err(Error::internal)?;
        let item = Item::new(id, title, ItemData::SshKey(key), now);
        self.store.save_item(vault_id, &item, now).map_err(store_error)?;
        Ok(item)
    }
}

fn ssh_error(e: SshError) -> Error {
    match e {
        SshError::NeedsPassphrase => Error::NeedsPassphrase(e.to_string()),
        SshError::WrongPassphrase => Error::WrongPassphrase(e.to_string()),
        other => Error::Invalid(other.to_string()),
    }
}

/// Gera uma chave SSH. RSA de 4096 bits leva alguns segundos: roda fora do executor.
pub async fn generate_ssh_key(kind: KeyType, comment: String) -> Result<SshKey, Error> {
    tokio::task::spawn_blocking(move || ssh::generate(kind, &comment))
        .await
        .map_err(Error::internal)?
        .map_err(ssh_error)
}

/// Lê uma chave privada OpenSSH, decifrando com a senha da chave se preciso
/// (a derivação bcrypt também demora).
pub async fn import_ssh_key(text: String, passphrase: Option<String>) -> Result<SshKey, Error> {
    tokio::task::spawn_blocking(move || ssh::import(&text, passphrase.as_deref()))
        .await
        .map_err(Error::internal)?
        .map_err(ssh_error)
}

/// Nome de exibição de um cofre (o Pessoal não tem nome cifrado no servidor).
pub fn vault_name(acc: &OpenAccount, vault_id: &str) -> String {
    acc.store.vault_name(vault_id).unwrap_or_else(|_| "Pessoal".into())
}

/// O que a lista mostra abaixo do título de cada item, sem segredos (de um
/// cartão, só os 4 últimos dígitos).
pub fn list_detail(item: &Item) -> String {
    let join = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" · ");
    match &item.data {
        ItemData::Login(l) => l.username.clone(),
        ItemData::Card(c) => {
            let digits: Vec<char> = c.number.chars().filter(char::is_ascii_digit).collect();
            let last = if digits.len() >= 4 {
                format!("•••• {}", digits[digits.len() - 4..].iter().collect::<String>())
            } else {
                String::new()
            };
            let brand = brand_name(&c.brand, &c.number);
            [brand.as_str(), last.as_str()].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ")
        }
        ItemData::WifiNetwork(w) => match w.security {
            WifiSecurity::WpaPsk => "WPA2".into(),
            WifiSecurity::Sae => "WPA3".into(),
            WifiSecurity::Open => String::new(),
        },
        ItemData::SshKey(k) => {
            let algorithm = k.public_key.split_whitespace().next().unwrap_or("").trim_start_matches("ssh-");
            let fingerprint: String = k.fingerprint.chars().take(14).collect();
            let fingerprint =
                if k.fingerprint.chars().count() > 14 { format!("{fingerprint}…") } else { fingerprint };
            join(&[algorithm, &fingerprint])
        }
        ItemData::Identity(i) => {
            if i.full_name.is_empty() {
                i.email.clone()
            } else {
                i.full_name.clone()
            }
        }
        ItemData::Passkey(p) => join(&[&p.user_name, &p.rp_id]),
        _ => String::new(),
    }
}

/// O nome da bandeira para mostrar: a escolhida (id conhecido vira nome, texto
/// livre fica como está) ou, vazia, a detectada pelo número.
pub fn brand_name(brand: &str, number: &str) -> String {
    let id = if brand.trim().is_empty() { formats::brand(number) } else { brand.trim() };
    match id.to_ascii_lowercase().as_str() {
        "visa" => "Visa".into(),
        "mastercard" => "Mastercard".into(),
        "elo" => "Elo".into(),
        "amex" => "Amex".into(),
        "hipercard" => "Hipercard".into(),
        _ => id.to_owned(),
    }
}
