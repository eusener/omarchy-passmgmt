//! O que a extensão do navegador pode pedir, sempre limitado ao frame que fez
//! o pedido: a URL vem do navegador (`sender.url` no background), e cada
//! resposta só traz itens que correspondem a ela. Não há como listar o cofre,
//! exportar nem apagar por aqui (papel `native-host`, lista fechada em `roles`).

use omapasswd_core::vault::item::{Item, ItemData, Login, LoginUrl};
use omapasswd_core::vault::matching::{self, Page};
use omapasswd_core::vault::totp::Totp;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::accounts::now_ms;
use super::session::{MethodError, MethodResult, OpenAccount, Session};

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

fn param<'a>(p: &'a Value, key: &str) -> Result<&'a str, MethodError> {
    p.get(key).and_then(Value::as_str).ok_or_else(|| err(codes::INVALID_PARAMS, format!("informe {key}")))
}

fn locked(s: &Session) -> Result<(), MethodError> {
    if s.locked() { Err(err(codes::LOCKED, "cofre travado")) } else { Ok(()) }
}

/// Que tipo de preenchimento a extensão quer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Login,
    Totp,
    Card,
    Identity,
    /// Só para mostrar no popup: a passkey é usada pelo próprio WebAuthn do
    /// site, e `fill` não devolve nada dela.
    Passkey,
}

fn kind(p: &Value) -> Result<Kind, MethodError> {
    match p.get("kind").and_then(Value::as_str).unwrap_or("login") {
        "login" => Ok(Kind::Login),
        "totp" => Ok(Kind::Totp),
        "card" => Ok(Kind::Card),
        "identity" => Ok(Kind::Identity),
        "passkey" => Ok(Kind::Passkey),
        other => Err(err(codes::INVALID_PARAMS, format!("tipo desconhecido: {other}"))),
    }
}

/// A correspondência de um item com a página, por tipo.
fn matches(item: &Item, kind: Kind, url: &str) -> Option<matching::Match> {
    match (&item.data, kind) {
        (ItemData::Login(l), Kind::Login) => matching::login_matches(&l.urls, url, false),
        (ItemData::Login(l), Kind::Totp) if l.totp.is_some() => matching::login_matches(&l.urls, url, true),
        (ItemData::Card(_), Kind::Card) | (ItemData::Identity(_), Kind::Identity) => {
            matching::secure_page(url).then_some(matching::Match { insecure: false })
        }
        (ItemData::Passkey(k), Kind::Passkey) => {
            super::passkeys::rp_id_ok(&k.rp_id, url).then_some(matching::Match { insecure: false })
        }
        _ => None,
    }
}

fn vault_label(acc: &OpenAccount, vault_id: &str) -> Value {
    let name = acc.store.vault_name(vault_id).unwrap_or_else(|_| "Pessoal".into());
    json!({ "name": name, "shared": super::sharing::vault_info(acc, vault_id).1 })
}

/// `suggest {url, top_url?, kind?}`: o que preencher neste frame, do mais
/// recente para o mais antigo, sem segredos.
pub fn suggest(s: &Session, p: &Value) -> MethodResult {
    locked(s)?;
    let url = param(p, "url")?;
    let kind = kind(p)?;
    let page = Page::parse(url).ok_or_else(|| err(codes::INVALID_PARAMS, "URL não suportada"))?;
    // Formulário num iframe de outro site: a sugestão mostra o domínio dele.
    let frame_domain = p
        .get("top_url")
        .and_then(Value::as_str)
        .and_then(Page::parse)
        .filter(|top| top.site() != page.site())
        .map(|_| page.site());
    let mut out: Vec<(i64, Value)> = Vec::new();
    for acc in s.accounts.values() {
        for vault in acc.store.vault_ids() {
            let items = acc.store.list_items(&vault).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
            for item in items {
                let Some(m) = matches(&item, kind, url) else { continue };
                let mut v = json!({
                    "id": item.id,
                    "vault_id": vault,
                    "title": item.title,
                    "vault": vault_label(acc, &vault),
                    "insecure": m.insecure,
                    "frame_domain": frame_domain,
                });
                match &item.data {
                    ItemData::Login(l) => {
                        v["username"] = json!(l.username);
                        v["has_totp"] = json!(l.totp.is_some());
                    }
                    ItemData::Card(c) => {
                        let digits: String = c.number.chars().filter(char::is_ascii_digit).collect();
                        v["brand"] = json!(c.brand);
                        v["last4"] = json!(digits.get(digits.len().saturating_sub(4)..).unwrap_or(""));
                    }
                    ItemData::Identity(i) => v["username"] = json!(i.full_name),
                    ItemData::Passkey(k) => {
                        v["username"] = json!(k.user_name);
                        v["passkey"] = json!(true);
                    }
                    _ => {}
                }
                out.push((item.updated_at, v));
            }
        }
    }
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Ok(Value::Array(out.into_iter().map(|(_, v)| v).collect()))
}

fn find<'a>(s: &'a Session, vault_id: &str, item_id: &str) -> Result<(&'a OpenAccount, Item), MethodError> {
    for acc in s.accounts.values() {
        if acc.store.vault_ids().iter().any(|v| v == vault_id)
            && let Ok(item) = acc.store.get_item(vault_id, item_id)
        {
            return Ok((acc, item));
        }
    }
    Err(err(codes::NOT_FOUND, "item não encontrado"))
}

/// `fill {url, vault_id, item_id, kind?}`: os valores, só se o item ainda
/// corresponde ao frame que pede.
pub fn fill(s: &Session, p: &Value) -> MethodResult {
    locked(s)?;
    let url = param(p, "url")?;
    let kind = kind(p)?;
    let (_, mut item) = find(s, param(p, "vault_id")?, param(p, "item_id")?)?;
    super::vaultapi::migrate(&mut item);
    let m = matches(&item, kind, url).ok_or_else(|| err(codes::DENIED, "este item não é deste site"))?;
    let values = match (&item.data, kind) {
        (ItemData::Login(l), Kind::Login) => json!({ "username": l.username, "password": l.password }),
        (ItemData::Login(l), Kind::Totp) => {
            let t =
                Totp::parse(l.totp.as_deref().unwrap_or_default()).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
            let now = (now_ms() / 1000) as u64;
            json!({ "code": t.code_at(now), "remaining": t.remaining(now) })
        }
        (ItemData::Card(c), Kind::Card) => {
            let (month, year) = c.expiry.split_once('/').unwrap_or((&c.expiry, ""));
            json!({ "holder": c.holder, "number": c.number, "exp_month": month, "exp_year": year,
                    "cvv": c.cvv, "brand": c.brand })
        }
        (ItemData::Identity(i), Kind::Identity) => serde_json::to_value(i).expect("serializa"),
        _ => return Err(err(codes::INVALID_PARAMS, "tipo de preenchimento errado para este item")),
    };
    Ok(json!({ "values": values, "insecure": m.insecure }))
}

/// `check_login {url, username, password}`: o envio de um formulário traz
/// credenciais novas, iguais às guardadas ou uma senha alterada? Não devolve
/// segredo nenhum, só o que oferecer.
pub fn check_login(s: &Session, p: &Value) -> MethodResult {
    locked(s)?;
    let url = param(p, "url")?;
    let username = p.get("username").and_then(Value::as_str).unwrap_or_default().trim();
    let password = param(p, "password")?;
    let mut same_user = None;
    for acc in s.accounts.values() {
        for vault in acc.store.vault_ids() {
            for item in acc.store.list_items(&vault).map_err(|e| err(codes::INTERNAL, e.to_string()))? {
                let ItemData::Login(l) = &item.data else { continue };
                if matching::login_matches(&l.urls, url, false).is_none() {
                    continue;
                }
                if l.password == password && (username.is_empty() || l.username.eq_ignore_ascii_case(username)) {
                    return Ok(json!({ "status": "same" }));
                }
                if same_user.is_none() && (l.username.eq_ignore_ascii_case(username) || username.is_empty()) {
                    let writable = super::sharing::vault_info(acc, &vault).0 != Some("read");
                    same_user = Some(json!({ "status": "changed", "vault_id": vault, "item_id": item.id,
                                             "title": item.title, "username": l.username, "writable": writable }));
                }
            }
        }
    }
    Ok(same_user.unwrap_or_else(|| json!({ "status": "new" })))
}

/// `save_targets {}`: cofres onde a extensão pode salvar um login novo.
pub fn save_targets(s: &Session) -> MethodResult {
    locked(s)?;
    let mut out = Vec::new();
    for acc in s.accounts.values() {
        for vault in acc.store.vault_ids() {
            let (permission, shared) = super::sharing::vault_info(acc, &vault);
            if permission == Some("read") {
                continue;
            }
            let name = acc.store.vault_name(&vault).unwrap_or_else(|_| "Pessoal".into());
            out.push(json!({ "vault_id": vault, "name": name, "shared": shared, "account": acc.device.email }));
        }
    }
    Ok(Value::Array(out))
}

fn writable_account<'a>(s: &'a mut Session, vault_id: &str) -> Result<&'a mut OpenAccount, MethodError> {
    let acc = s
        .accounts
        .values_mut()
        .find(|a| a.store.vault_ids().iter().any(|v| v == vault_id))
        .ok_or_else(|| err(codes::NOT_FOUND, "cofre não encontrado"))?;
    if super::sharing::vault_info(acc, vault_id).0 == Some("read") {
        return Err(err(codes::DENIED, "você só tem permissão de leitura neste cofre"));
    }
    Ok(acc)
}

/// Origem da página, para guardar no item (sem caminho nem consulta).
fn origin(url: &str) -> Option<String> {
    let u = reqwest::Url::parse(url).ok()?;
    Some(u.origin().ascii_serialization())
}

/// `save_login {url, title?, username, password, vault_id?}`: login novo com a
/// origem do frame.
pub fn save_login(s: &mut Session, p: &Value) -> MethodResult {
    locked(s)?;
    let url = param(p, "url")?;
    let page = Page::parse(url).ok_or_else(|| err(codes::INVALID_PARAMS, "URL não suportada"))?;
    let password = param(p, "password")?.to_owned();
    let username = p.get("username").and_then(Value::as_str).unwrap_or_default().to_owned();
    let title = p
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| page.site());
    let vault_id = match p.get("vault_id").and_then(Value::as_str) {
        Some(v) => v.to_owned(),
        None => save_targets(s)?
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| v["vault_id"].as_str())
            .map(str::to_owned)
            .ok_or_else(|| err(codes::NOT_FOUND, "nenhum cofre para salvar"))?,
    };
    let acc = writable_account(s, &vault_id)?;
    let now = now_ms();
    let id = omapasswd_core::crypto::account::new_id().map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    let login = Login {
        username,
        password,
        urls: vec![LoginUrl {
            url: origin(url).unwrap_or_else(|| url.to_owned()),
            exact_host: false,
            // Salvo numa página sem HTTPS (roteador): o usuário já estava lá.
            allow_http: page.scheme == "http",
        }],
        ..Login::default()
    };
    let item = Item::new(id.clone(), title, ItemData::Login(login), now);
    acc.store.save_item(&vault_id, &item, now).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "vault_id": vault_id, "id": id }))
}

/// `update_login {url, vault_id, item_id, password}`: senha alterada no site.
/// A anterior fica no histórico do item, como em toda edição.
pub fn update_login(s: &mut Session, p: &Value) -> MethodResult {
    locked(s)?;
    let url = param(p, "url")?.to_owned();
    let (vault_id, item_id) = (param(p, "vault_id")?.to_owned(), param(p, "item_id")?.to_owned());
    let password = param(p, "password")?.to_owned();
    let acc = writable_account(s, &vault_id)?;
    let mut item = acc.store.get_item(&vault_id, &item_id).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?;
    let ItemData::Login(l) = &mut item.data else {
        return Err(err(codes::INVALID_PARAMS, "o item não é um login"));
    };
    if matching::login_matches(&l.urls, &url, false).is_none() {
        return Err(err(codes::DENIED, "este item não é deste site"));
    }
    l.password = password;
    let now = now_ms();
    item.updated_at = now;
    acc.store.save_item(&vault_id, &item, now).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "vault_id": vault_id, "id": item_id }))
}
