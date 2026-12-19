//! Anexos de um item pela GUI: anexar um arquivo, salvar uma cópia
//! decifrada e remover. O anexo é cifrado com a chave do cofre e sobe ao
//! servidor no próximo sync, antes do item que o cita.

use std::path::Path;

use omapasswd_core::vault::store::VaultStore;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::session::{MethodError, MethodResult, Session};

fn err(code: i64, msg: impl Into<String>) -> MethodError {
    MethodError::new(code, msg)
}

fn str_param<'a>(p: &'a Value, key: &str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Tipo pelo nome do arquivo (só para mostrar e abrir; o conteúdo não é lido).
pub use omapasswd_core::app::items::mime_for;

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
    let r = acc.add_attachment(&vault, &item.id, &name, &bytes)?;
    Ok(json!({ "id": r.id, "file_name": r.file_name, "size": r.size }))
}

/// `attachment.save {vault, item, attachment, path}`: cópia decifrada, 0600.
pub fn save(s: &Session, p: &Value) -> MethodResult {
    let (acc, vault, item) = super::vaultapi::item_of(s, p)?;
    let (_, bytes) = acc.read_attachment(&vault, &item.id, str_param(p, "attachment"))?;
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
    let acc = s.accounts.get_mut(&acc_id).expect("conta existe");
    acc.remove_attachment(&vault, &item.id, &id)?;
    Ok(json!({ "removed": id }))
}
