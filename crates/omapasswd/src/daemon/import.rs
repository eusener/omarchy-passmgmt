//! Importação pelo daemon, em dois passos: a prévia lê o arquivo (sem
//! alterá-lo) e guarda o resultado na memória; a confirmação grava no cofre
//! escolhido, com a política de duplicatas escolhida. Cancelar ou travar o
//! cofre descarta a importação pendente sem efeito algum.

use std::collections::HashMap;

use omapasswd_core::import::{self, Format, Import, csv::Column};
use omapasswd_core::vault::item::Item;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::accounts::now_ms;
use super::session::{MethodError, MethodResult, Session};

/// Uma importação lida e ainda não gravada.
pub struct Pending {
    pub file_name: String,
    pub path: String,
    pub format: Format,
    pub import: Import,
}

fn err(code: i64, msg: impl Into<String>) -> MethodError {
    MethodError::new(code, msg)
}

fn str_param<'a>(p: &'a Value, key: &str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Itens do cofre por chave de duplicata.
fn existing(s: &Session, p: &Value, vault: &str) -> Result<HashMap<import::DupKey, Item>, MethodError> {
    let (acc, vault_id) = super::vaultapi::find_vault(s, p, vault)?;
    Ok(acc
        .store
        .list_items(&vault_id)
        .map_err(|e| err(codes::INTERNAL, e.to_string()))?
        .into_iter()
        .map(|i| (import::duplicate_key(&i), i))
        .collect())
}

/// O cofre de destino: o pedido, ou o primeiro em que a conta pode gravar.
fn default_vault(s: &Session, p: &Value) -> Result<String, MethodError> {
    let wanted = str_param(p, "vault");
    if !wanted.is_empty() {
        return Ok(wanted.to_owned());
    }
    let acc = super::session::pick_account(s, p)?;
    super::backups::personal_vault(acc).ok_or_else(|| err(codes::NOT_FOUND, "cofre Pessoal não sincronizado"))
}

/// `import.preview {path, format?, mapping?, vault?}`
pub fn preview(s: &mut Session, p: &Value) -> MethodResult {
    if s.locked() {
        return Err(err(codes::LOCKED, "cofre travado"));
    }
    let path = str_param(p, "path").to_owned();
    let bytes = zeroize::Zeroizing::new(std::fs::read(&path).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?);
    let file_name =
        std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let format = match p.get("format").filter(|f| !f.is_null()) {
        Some(f) => serde_json::from_value(f.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?,
        None => {
            import::detect(&file_name, &bytes).ok_or_else(|| err(codes::INVALID_PARAMS, "formato não reconhecido"))?
        }
    };
    let now = now_ms();
    let bad = |e: import::ImportError| err(codes::INVALID_PARAMS, e.to_string());
    let parsed = match format {
        Format::OnePux => import::onepux::parse(&bytes, now).map_err(bad)?,
        Format::AppleCsv => import::csv::apple(&bytes, now).map_err(bad)?,
        Format::BitwardenJson => import::bitwarden::parse(&bytes, now).map_err(bad)?,
        Format::Csv => {
            let table = import::csv::table(&bytes).map_err(bad)?;
            let suggested = import::csv::suggest(&table.headers);
            let Some(mapping) = p.get("mapping").filter(|m| !m.is_null()) else {
                // Primeiro passo do CSV genérico: cabeçalho, amostra e sugestão.
                let sample: Vec<Vec<String>> = table
                    .rows
                    .iter()
                    .take(3)
                    .map(|r| {
                        r.iter()
                            .zip(&suggested)
                            .map(|(v, c)| if *c == Column::Password { "••••••".into() } else { v.clone() })
                            .collect()
                    })
                    .collect();
                return Ok(json!({
                    "needs_mapping": true, "format": format, "file_name": file_name,
                    "headers": table.headers, "sample": sample, "rows": table.rows.len(), "suggested": suggested,
                }));
            };
            let mapping: Vec<Column> =
                serde_json::from_value(mapping.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
            import::csv::convert(&table, &mapping, now).map_err(bad)?
        }
    };
    let vault = default_vault(s, p)?;
    let have = existing(s, p, &vault)?;
    let duplicates: Vec<&str> = parsed
        .items
        .iter()
        .filter(|i| have.contains_key(&import::duplicate_key(&i.item)))
        .map(|i| i.item.title.as_str())
        .collect();
    let converted: Vec<Value> = parsed
        .items
        .iter()
        .filter_map(|i| i.converted_from.as_ref().map(|from| json!({ "title": i.item.title, "from": from })))
        .collect();
    let out = json!({
        "id": "",
        "format": format,
        "file_name": file_name,
        "vault": vault,
        "counts": parsed.counts(),
        "converted": converted,
        "duplicates": duplicates,
    });
    let id = omapasswd_core::crypto::account::new_id().map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    s.imports.insert(id.clone(), Pending { file_name, path, format, import: parsed });
    let mut out = out;
    out["id"] = json!(id);
    Ok(out)
}

/// `import.commit {id, vault, duplicates: "skip" | "merge" | "import"}`
pub fn commit(s: &mut Session, p: &Value) -> MethodResult {
    let id = str_param(p, "id");
    let policy = match str_param(p, "duplicates") {
        "" | "skip" => "skip",
        "merge" => "merge",
        "import" => "import",
        other => return Err(err(codes::INVALID_PARAMS, format!("política de duplicatas desconhecida: {other}"))),
    };
    let vault = default_vault(s, p)?;
    let mut have = existing(s, p, &vault)?;
    let pending = s
        .imports
        .remove(id)
        .ok_or_else(|| err(codes::NOT_FOUND, "importação não encontrada; abra a prévia de novo"))?;
    let (acc, vault_id) = super::vaultapi::find_vault_mut(s, p, &vault)?;
    super::vaultapi::require_write(acc, &vault_id)?;
    let now = now_ms();
    let internal = |e: omapasswd_core::vault::store::StoreError| err(codes::INTERNAL, e.to_string());
    let (mut created, mut merged, mut skipped, mut attachments) = (0, 0, 0, 0);
    for imported in pending.import.items {
        let key = import::duplicate_key(&imported.item);
        if let Some(current) = have.get(&key).cloned() {
            match policy {
                "skip" => {
                    skipped += 1;
                    continue;
                }
                "merge" => {
                    let mut item = current;
                    import::merge(&mut item, &imported.item);
                    for a in &imported.attachments {
                        if !item
                            .attachments
                            .iter()
                            .any(|x| x.file_name == a.file_name && x.size == a.bytes.len() as u64)
                        {
                            item.attachments.push(
                                acc.store
                                    .store_attachment(&vault_id, &a.file_name, &a.mime_type, &a.bytes)
                                    .map_err(internal)?,
                            );
                            attachments += 1;
                        }
                    }
                    item.updated_at = now;
                    acc.store.save_item(&vault_id, &item, now).map_err(internal)?;
                    have.insert(key, item);
                    merged += 1;
                    continue;
                }
                _ => {}
            }
        }
        let mut item = imported.item.clone();
        for a in &imported.attachments {
            item.attachments
                .push(acc.store.store_attachment(&vault_id, &a.file_name, &a.mime_type, &a.bytes).map_err(internal)?);
            attachments += 1;
        }
        acc.store.save_item(&vault_id, &item, now).map_err(internal)?;
        have.insert(key, item);
        created += 1;
    }
    Ok(json!({
        "created": created, "merged": merged, "skipped": skipped, "attachments": attachments,
        "vault_id": vault_id,
        // O app sugere apagar a exportação em claro; o daemon nunca a apaga.
        "file_name": pending.file_name, "path": pending.path,
    }))
}

/// `import.cancel {id}`
pub fn cancel(s: &mut Session, p: &Value) -> MethodResult {
    Ok(json!({ "cancelled": s.imports.remove(str_param(p, "id")).is_some() }))
}
