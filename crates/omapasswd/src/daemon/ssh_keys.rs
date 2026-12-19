//! Itens Chave SSH: gerar no cofre ou importar um arquivo OpenSSH. A chave
//! privada é criada e decifrada aqui, no daemon; a GUI só recebe o id do item.

use omapasswd_core::vault::ssh::KeyType;
use omapasswd_proto::ipc::codes;
use serde::Deserialize;
use serde_json::{Value, json};

use super::session::{Daemon, MethodError, MethodResult};

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

#[derive(Deserialize)]
struct GenerateParams {
    vault: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    comment: Option<String>,
}

#[derive(Deserialize)]
struct ImportParams {
    vault: String,
    #[serde(default)]
    title: Option<String>,
    /// Caminho do arquivo da chave privada (lido, nunca alterado).
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    passphrase: Option<String>,
}

async fn save(
    d: &Daemon,
    vault: &str,
    title: Option<String>,
    key: omapasswd_core::vault::item::SshKey,
) -> MethodResult {
    let fingerprint = key.fingerprint.clone();
    let public_key = key.public_key.clone();
    let mut s = d.session.lock().await;
    if s.locked() {
        return Err(err(codes::LOCKED, "cofre travado"));
    }
    let acc = s
        .accounts
        .values_mut()
        .find(|a| a.store.vault_ids().iter().any(|v| v == vault))
        .ok_or_else(|| err(codes::NOT_FOUND, "cofre não encontrado"))?;
    let item = acc.save_ssh_key(vault, title, key)?;
    Ok(json!({ "vault_id": vault, "id": item.id, "fingerprint": fingerprint, "public_key": public_key }))
}

/// `ssh.generate {vault, title?, kind: "ed25519"|"rsa4096", comment?}`
pub async fn generate(d: &Daemon, p: &Value) -> MethodResult {
    let p: GenerateParams = serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let kind = match p.kind.as_deref().unwrap_or("ed25519") {
        "ed25519" => KeyType::Ed25519,
        "rsa4096" | "rsa" => KeyType::Rsa4096,
        other => return Err(err(codes::INVALID_PARAMS, format!("tipo de chave desconhecido: {other}"))),
    };
    let comment = p.comment.clone().unwrap_or_else(|| p.title.clone().unwrap_or_default());
    let key = omapasswd_core::app::items::generate_ssh_key(kind, comment).await?;
    save(d, &p.vault, p.title, key).await
}

/// `ssh.import {vault, title?, path | text, passphrase?}`
pub async fn import(d: &Daemon, p: &Value) -> MethodResult {
    let p: ImportParams = serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let text = match (&p.text, &p.path) {
        (Some(t), _) => t.clone(),
        (None, Some(path)) => {
            std::fs::read_to_string(path).map_err(|e| err(codes::NOT_FOUND, format!("{path}: {e}")))?
        }
        _ => return Err(err(codes::INVALID_PARAMS, "informe o arquivo da chave")),
    };
    let key = omapasswd_core::app::items::import_ssh_key(text, p.passphrase.clone()).await?;
    save(d, &p.vault, p.title, key).await
}
