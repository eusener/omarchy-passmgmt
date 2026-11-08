//! Passkeys para a extensão: criar, listar e assinar, sempre conferindo o RP
//! ID contra a URL do frame (tirada pelo navegador) e a Public Suffix List.
//! O background já faz a mesma conferência; o daemon não confia só nela.

use omapasswd_core::vault::item::{Item, ItemData};
use omapasswd_core::vault::matching::{Page, registrable};
use omapasswd_core::vault::passkey::{self, NewPasskey, UV_WINDOW_MS};
use omapasswd_proto::b64;
use omapasswd_proto::ipc::codes;
use serde::Deserialize;
use serde_json::{Value, json};

use super::accounts::now_ms;
use super::session::{MethodError, MethodResult, OpenAccount, Session};

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

fn parse<T: serde::de::DeserializeOwned>(p: &Value) -> Result<T, MethodError> {
    serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))
}

fn decode(s: &str) -> Result<Vec<u8>, MethodError> {
    b64::decode(s).map_err(|_| err(codes::INVALID_PARAMS, "base64url inválido"))
}

fn hash(s: &str) -> Result<[u8; 32], MethodError> {
    decode(s)?.try_into().map_err(|_| err(codes::INVALID_PARAMS, "hash do clientData com tamanho errado"))
}

/// O RP ID vale para esta página? Ele é o host ou um sufixo registrável dele,
/// nunca um sufixo público (`com.br`), e a página usa HTTPS (ou é `localhost`).
pub fn rp_id_ok(rp_id: &str, url: &str) -> bool {
    let Some(page) = Page::parse(url) else { return false };
    let local = page.host == "localhost" || page.host.ends_with(".localhost");
    if page.scheme != "https" && !local {
        return false;
    }
    let rp = rp_id.trim().to_ascii_lowercase();
    if rp.is_empty() || !(page.host == rp || page.host.ends_with(&format!(".{rp}"))) {
        return false;
    }
    rp == "localhost" || registrable(&rp).is_some()
}

/// Janela da verificação do usuário (os testes de integração a encurtam).
fn uv_window() -> i64 {
    if cfg!(debug_assertions)
        && let Some(ms) = std::env::var("OMAPASSWD_TEST_UV_WINDOW_MS").ok().and_then(|v| v.parse().ok())
    {
        return ms;
    }
    UV_WINDOW_MS
}

fn uv(s: &Session) -> bool {
    let now = now_ms();
    s.full_unlock_at > 0 && now - s.full_unlock_at < uv_window()
}

fn locked(s: &Session) -> Result<(), MethodError> {
    if s.locked() { Err(err(codes::LOCKED, "cofre travado")) } else { Ok(()) }
}

fn all_passkeys(s: &Session) -> Vec<(&OpenAccount, String, Item)> {
    let mut out = Vec::new();
    for acc in s.accounts.values() {
        for vault in acc.store.vault_ids() {
            for item in acc.store.list_items(&vault).unwrap_or_default() {
                if matches!(item.data, ItemData::Passkey(_)) {
                    out.push((acc, vault.clone(), item));
                }
            }
        }
    }
    out
}

#[derive(Deserialize)]
struct User {
    id: String,
    name: String,
    #[serde(default)]
    display_name: String,
}

#[derive(Deserialize)]
struct CreateParams {
    url: String,
    rp_id: String,
    user: User,
    algorithms: Vec<i64>,
    client_data_hash: String,
    #[serde(default)]
    uv_required: bool,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    vault_id: Option<String>,
}

/// `passkey.create`: gera a chave, guarda o item e devolve o que o site recebe.
pub fn create(s: &mut Session, p: &Value) -> MethodResult {
    locked(s)?;
    let p: CreateParams = parse(p)?;
    if !rp_id_ok(&p.rp_id, &p.url) {
        return Err(err(codes::DENIED, "o RP ID não corresponde ao site"));
    }
    let exists = all_passkeys(s).iter().any(|(_, _, i)| match &i.data {
        ItemData::Passkey(k) => k.rp_id == p.rp_id && p.exclude.contains(&k.credential_id),
        _ => false,
    });
    if exists {
        return Err(err(codes::PASSKEY_EXISTS, "esta conta já tem uma passkey neste site"));
    }
    let verified = uv(s);
    if p.uv_required && !verified {
        return Err(err(codes::UV_REQUIRED, "o site exige verificação: confirme sua identidade"));
    }
    let vault_id = match p.vault_id.clone() {
        Some(v) => v,
        None => super::extension::save_targets(s)?
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| v["vault_id"].as_str())
            .map(str::to_owned)
            .ok_or_else(|| err(codes::NOT_FOUND, "nenhum cofre para salvar"))?,
    };
    let user_handle = decode(&p.user.id)?;
    let (item_data, reg) = passkey::create(&NewPasskey {
        rp_id: &p.rp_id,
        user_handle: &user_handle,
        user_name: &p.user.name,
        user_display_name: &p.user.display_name,
        algorithms: &p.algorithms,
        client_data_hash: &hash(&p.client_data_hash)?,
        uv: verified,
    })
    .map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let acc = s
        .accounts
        .values_mut()
        .find(|a| a.store.vault_ids().contains(&vault_id))
        .ok_or_else(|| err(codes::NOT_FOUND, "cofre não encontrado"))?;
    if super::sharing::vault_info(acc, &vault_id).0 == Some("read") {
        return Err(err(codes::DENIED, "você só tem permissão de leitura neste cofre"));
    }
    let now = now_ms();
    let id = omapasswd_core::crypto::account::new_id().map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    let title = if p.user.name.is_empty() { p.rp_id.clone() } else { format!("{} ({})", p.rp_id, p.user.name) };
    let item = Item::new(id.clone(), title, ItemData::Passkey(item_data), now);
    acc.store.save_item(&vault_id, &item, now).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({
        "vault_id": vault_id,
        "id": id,
        "credential_id": b64::encode(&reg.credential_id),
        "auth_data": b64::encode(&reg.auth_data),
        "attestation_object": b64::encode(&reg.attestation_object),
        "public_key": b64::encode(&reg.public_key_der),
        "algorithm": reg.algorithm,
        "user_verified": verified,
    }))
}

#[derive(Deserialize)]
struct ListParams {
    url: String,
    rp_id: String,
    #[serde(default)]
    allow: Vec<String>,
}

/// `passkey.list`: passkeys do RP ID (filtradas por `allowCredentials`), sem chaves.
pub fn list(s: &Session, p: &Value) -> MethodResult {
    locked(s)?;
    let p: ListParams = parse(p)?;
    if !rp_id_ok(&p.rp_id, &p.url) {
        return Err(err(codes::DENIED, "o RP ID não corresponde ao site"));
    }
    let mut out = Vec::new();
    for (acc, vault, item) in all_passkeys(s) {
        let ItemData::Passkey(k) = &item.data else { continue };
        if k.rp_id != p.rp_id || (!p.allow.is_empty() && !p.allow.contains(&k.credential_id)) {
            continue;
        }
        let name = acc.store.vault_name(&vault).unwrap_or_else(|_| "Pessoal".into());
        out.push(json!({
            "vault_id": vault,
            "id": item.id,
            "title": item.title,
            "user_name": k.user_name,
            "user_display_name": k.user_display_name,
            "credential_id": k.credential_id,
            "vault": { "name": name, "shared": super::sharing::vault_info(acc, &vault).1 },
        }));
    }
    Ok(Value::Array(out))
}

#[derive(Deserialize)]
struct GetParams {
    url: String,
    rp_id: String,
    vault_id: String,
    item_id: String,
    client_data_hash: String,
    #[serde(default)]
    uv_required: bool,
}

/// `passkey.get`: assina o desafio com a passkey escolhida.
pub fn get(s: &Session, p: &Value) -> MethodResult {
    locked(s)?;
    let p: GetParams = parse(p)?;
    if !rp_id_ok(&p.rp_id, &p.url) {
        return Err(err(codes::DENIED, "o RP ID não corresponde ao site"));
    }
    let item = s
        .accounts
        .values()
        .filter(|a| a.store.vault_ids().contains(&p.vault_id))
        .find_map(|a| a.store.get_item(&p.vault_id, &p.item_id).ok())
        .ok_or_else(|| err(codes::NOT_FOUND, "passkey não encontrada"))?;
    let ItemData::Passkey(k) = &item.data else {
        return Err(err(codes::INVALID_PARAMS, "o item não é uma passkey"));
    };
    if k.rp_id != p.rp_id {
        return Err(err(codes::DENIED, "esta passkey é de outro site"));
    }
    let verified = uv(s);
    if p.uv_required && !verified {
        return Err(err(codes::UV_REQUIRED, "o site exige verificação: confirme sua identidade"));
    }
    let a =
        passkey::assert(k, &hash(&p.client_data_hash)?, verified).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({
        "credential_id": b64::encode(&a.credential_id),
        "auth_data": b64::encode(&a.auth_data),
        "signature": b64::encode(&a.signature),
        "user_handle": b64::encode(&a.user_handle),
        "user_verified": verified,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rp_id_must_belong_to_the_page_and_not_be_a_public_suffix() {
        assert!(rp_id_ok("exemplo.com", "https://exemplo.com/login"));
        assert!(rp_id_ok("exemplo.com", "https://app.exemplo.com/"));
        assert!(rp_id_ok("app.exemplo.com", "https://app.exemplo.com/"));
        assert!(!rp_id_ok("exemplo.com", "https://exemplo.com.evil.example/"), "outro domínio");
        assert!(!rp_id_ok("exemplo.com", "https://outroexemplo.com/"), "sem limite de rótulo");
        assert!(!rp_id_ok("com.br", "https://app.exemplo.com.br/"), "sufixo público");
        assert!(!rp_id_ok("github.io", "https://ana.github.io/"), "sufixo público privado da PSL");
        assert!(!rp_id_ok("exemplo.com", "http://exemplo.com/"), "sem HTTPS");
        assert!(rp_id_ok("localhost", "http://localhost:8080/"));
    }
}
