//! Anexos de um item pela GUI: anexar um arquivo, salvar uma cópia
//! decifrada e remover. O anexo é cifrado com a chave do cofre e sobe ao
//! servidor no próximo sync, antes do item que o cita.

use std::path::Path;

use omapasswd_core::vault::store::VaultStore;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::accounts::now_ms;
use super::session::{MethodError, MethodResult, Session};

fn err(code: i64, msg: impl Into<String>) -> MethodError {
    MethodError::new(code, msg)
}

fn str_param<'a>(p: &'a Value, key: &str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Tipo pelo nome do arquivo (só para mostrar e abrir; o conteúdo não é lido).
pub fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "md" => "text/plain",
        "json" => "application/json",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// `attachment.add {vault, item, path}`
pub fn add(s: &mut Session, p: &Value) -> MethodResult {
    let path = Path::new(str_param(p, "path"));
    let size = std::fs::metadata(path).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?.len();
    VaultStore::check_attachment_size(size).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let bytes = zeroize::Zeroizing::new(std::fs::read(path).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "anexo".into());
    let (acc_id, vault, item) = {
        let (acc, vault, item) = super::vaultapi::item_of(s, p)?;
        (acc.device.account_id.clone(), vault, item)
    };
    let acc = s.accounts.get_mut(&acc_id).expect("conta existe");
    super::vaultapi::require_write(acc, &vault)?;
    let r = acc
        .store
        .add_attachment(&vault, &item.id, &name, mime_for(&name), &bytes, now_ms())
        .map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    Ok(json!({ "id": r.id, "file_name": r.file_name, "size": r.size }))
}

/// `attachment.save {vault, item, attachment, path}`: cópia decifrada, 0600.
pub fn save(s: &Session, p: &Value) -> MethodResult {
    let (acc, vault, item) = super::vaultapi::item_of(s, p)?;
    let id = str_param(p, "attachment");
    let reference =
        item.attachments.iter().find(|a| a.id == id).ok_or_else(|| err(codes::NOT_FOUND, "anexo não encontrado"))?;
    let bytes = acc
        .store
        .read_attachment(&vault, reference)
        .map_err(|_| err(codes::NOT_FOUND, "o anexo ainda não foi baixado do servidor; sincronize e tente de novo"))?;
    let path = Path::new(str_param(p, "path"));
    super::backups::write_atomic(path, &bytes).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "path": path, "size": bytes.len() }))
}

/// `attachment.remove {vault, item, attachment}`. A cópia do servidor fica,
/// porque versões anteriores do item no histórico ainda a citam.
pub fn remove(s: &mut Session, p: &Value) -> MethodResult {
    let (acc_id, vault, item) = {
        let (acc, vault, item) = super::vaultapi::item_of(s, p)?;
        (acc.device.account_id.clone(), vault, item)
    };
    let id = str_param(p, "attachment").to_owned();
    if !item.attachments.iter().any(|a| a.id == id) {
        return Err(err(codes::NOT_FOUND, "anexo não encontrado"));
    }
    let acc = s.accounts.get_mut(&acc_id).expect("conta existe");
    super::vaultapi::require_write(acc, &vault)?;
    let mut item = item;
    item.attachments.retain(|a| a.id != id);
    item.updated_at = now_ms();
    acc.store.save_item(&vault, &item, item.updated_at).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "removed": id }))
}
