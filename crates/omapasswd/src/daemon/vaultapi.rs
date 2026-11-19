//! Métodos de cofre do daemon: listar, buscar, ler, criar, editar, apagar,
//! gerar e resolver referências `opw://`.
//!
//! Listagens e buscas nunca trazem segredos; `get` só os revela com
//! `reveal: true`. Segredos novos entram pelos parâmetros do método (que o CLI
//! preenche a partir da entrada padrão, do prompt ou do gerador), nunca pela
//! linha de comando.

use omapasswd_core::vault::formats;
use omapasswd_core::vault::generator::{self, PassphraseOptions, PasswordOptions};
use omapasswd_core::vault::item::{Item, ItemData, Login, LoginUrl, WifiSecurity};
use omapasswd_core::vault::reference::{self, Reference};
use omapasswd_core::vault::search::{self, Filters};
use omapasswd_core::vault::totp::Totp;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::accounts::now_ms;
use super::session::{MethodError, MethodResult, OpenAccount, Session};

fn err(code: i64, msg: impl Into<String>) -> MethodError {
    MethodError::new(code, msg)
}

/// Contas consideradas: todas, ou só a indicada em `account` (e-mail ou id),
/// que o CLI envia depois de `omapasswd account switch`.
fn accounts_for<'a>(s: &'a Session, p: &Value) -> impl Iterator<Item = &'a OpenAccount> {
    let wanted = p.get("account").and_then(Value::as_str).map(str::to_owned);
    s.accounts
        .values()
        .filter(move |a| wanted.as_deref().is_none_or(|w| a.device.email == w || a.device.account_id == w))
}

/// Nome de exibição de um cofre (o Pessoal não tem nome cifrado no servidor).
fn vault_name(acc: &OpenAccount, vault_id: &str) -> String {
    acc.store.vault_name(vault_id).unwrap_or_else(|_| "Pessoal".into())
}

/// Localiza um cofre por nome ou id entre as contas abertas.
pub(crate) fn find_vault<'a>(
    s: &'a Session,
    p: &Value,
    wanted: &str,
) -> Result<(&'a OpenAccount, String), MethodError> {
    let mut hits = Vec::new();
    for acc in accounts_for(s, p) {
        for id in acc.store.vault_ids() {
            if id == wanted || vault_name(acc, &id).eq_ignore_ascii_case(wanted) {
                hits.push((acc, id));
            }
        }
    }
    match hits.len() {
        0 => Err(err(codes::NOT_FOUND, format!("cofre não encontrado: {wanted}"))),
        1 => Ok(hits.remove(0)),
        _ => Err(err(codes::INVALID_PARAMS, format!("mais de um cofre chamado {wanted}; use o id"))),
    }
}

pub(crate) fn find_vault_mut<'a>(
    s: &'a mut Session,
    p: &Value,
    wanted: &str,
) -> Result<(&'a mut OpenAccount, String), MethodError> {
    let (acc_id, vault_id) = {
        let (acc, id) = find_vault(s, p, wanted)?;
        (acc.device.account_id.clone(), id)
    };
    Ok((s.accounts.get_mut(&acc_id).expect("conta existe"), vault_id))
}

/// Membro somente leitura não grava nem localmente: a alteração ficaria na
/// fila para sempre, recusada pelo servidor.
pub(crate) fn require_write(acc: &OpenAccount, vault_id: &str) -> Result<(), MethodError> {
    match super::sharing::vault_info(acc, vault_id).0 {
        Some("read") => Err(err(codes::DENIED, "você só tem permissão de leitura neste cofre")),
        _ => Ok(()),
    }
}

pub(crate) fn summary(acc: &OpenAccount, vault_id: &str, item: &Item) -> Value {
    let (username, urls) = match &item.data {
        ItemData::Login(l) => (Some(l.username.clone()), l.urls.iter().map(|u| u.url.clone()).collect::<Vec<_>>()),
        _ => (None, vec![]),
    };
    json!({
        "vault_id": vault_id,
        "vault": vault_name(acc, vault_id),
        "id": item.id,
        "title": item.title,
        "kind": item.kind(),
        "username": username,
        // Subtítulo da lista, sem segredos (de um cartão, só os 4 últimos dígitos).
        "detail": list_detail(item),
        "urls": urls,
        "tags": item.tags,
        "favorite": item.favorite,
        "has_totp": matches!(&item.data, ItemData::Login(l) if l.totp.is_some()),
        // Alterado aqui e ainda não enviado ao servidor.
        "pending": acc.store.is_pending(vault_id, &item.id).unwrap_or(false),
    })
}

/// O que a lista mostra abaixo do título de cada item.
fn list_detail(item: &Item) -> String {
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

/// Item completo em JSON; segredos substituídos se `reveal` for falso.
fn full(item: &Item, reveal: bool) -> Value {
    let mut v = serde_json::to_value(item).expect("serializa");
    if !reveal {
        for path in [
            &["data", "password"][..],
            &["data", "totp"],
            &["data", "cvv"],
            &["data", "pin"],
            &["data", "private_key"],
            &["data", "number"],
        ] {
            let mut cur = &mut v;
            for (i, key) in path.iter().enumerate() {
                if i + 1 == path.len() {
                    if let Some(x) = cur.get_mut(*key)
                        && !x.is_null()
                    {
                        *x = json!("••••••");
                    }
                } else if let Some(next) = cur.get_mut(*key) {
                    cur = next;
                } else {
                    break;
                }
            }
        }
        // Códigos de recuperação: escondidos, mas a GUI ainda conta os usados.
        if let Some(codes) = v.pointer_mut("/data/recovery_codes").and_then(Value::as_array_mut) {
            for c in codes.iter_mut() {
                c["code"] = json!("••••••");
            }
        }
        if let Some(fields) = v.get_mut("fields").and_then(Value::as_array_mut) {
            for f in fields.iter_mut().filter(|f| f["kind"] == "hidden") {
                f["value"] = json!("••••••");
            }
        }
    }
    v
}

pub fn vaults(s: &Session, p: &Value) -> MethodResult {
    let mut out = Vec::new();
    for acc in accounts_for(s, p) {
        for id in acc.store.vault_ids() {
            let (permission, shared) = super::sharing::vault_info(acc, &id);
            let items = acc.store.item_count(&id).unwrap_or(0);
            out.push(json!({
                "account_id": acc.device.account_id, "email": acc.device.email, "vault_id": id,
                "name": vault_name(acc, &id), "permission": permission, "shared": shared, "items": items,
            }));
        }
    }
    Ok(Value::Array(out))
}

pub fn list(s: &Session, p: &Value) -> MethodResult {
    let only = p.get("vault").and_then(Value::as_str);
    let mut out = Vec::new();
    for acc in accounts_for(s, p) {
        for id in acc.store.vault_ids() {
            if let Some(w) = only
                && w != id
                && !vault_name(acc, &id).eq_ignore_ascii_case(w)
            {
                continue;
            }
            for item in acc.store.list_items(&id).map_err(|e| err(codes::INTERNAL, e.to_string()))? {
                out.push(summary(acc, &id, &item));
            }
        }
    }
    Ok(Value::Array(out))
}

pub fn search_items(s: &Session, p: &Value) -> MethodResult {
    let query = p.get("query").and_then(Value::as_str).unwrap_or_default();
    let mut all: Vec<(&OpenAccount, String, Item)> = Vec::new();
    for acc in accounts_for(s, p) {
        for id in acc.store.vault_ids() {
            for item in acc.store.list_items(&id).map_err(|e| err(codes::INTERNAL, e.to_string()))? {
                all.push((acc, id.clone(), item));
            }
        }
    }
    let hits = search::search(all.iter().map(|(_, v, i)| (v.as_str(), i)), query, &Filters::default());
    Ok(Value::Array(
        hits.iter()
            .filter_map(|h| all.iter().find(|(_, v, i)| *v == h.vault_id && i.id == h.item_id))
            .map(|(acc, v, i)| summary(acc, v, i))
            .collect(),
    ))
}

pub(crate) fn item_of<'a>(s: &'a Session, p: &Value) -> Result<(&'a OpenAccount, String, Item), MethodError> {
    let wanted = p.get("item").and_then(Value::as_str).ok_or_else(|| err(codes::INVALID_PARAMS, "informe o item"))?;
    let candidates: Vec<(&OpenAccount, String)> = match p.get("vault").and_then(Value::as_str) {
        Some(v) => vec![find_vault(s, p, v)?],
        None => accounts_for(s, p).flat_map(|a| a.store.vault_ids().into_iter().map(move |id| (a, id))).collect(),
    };
    let mut found: Vec<(&OpenAccount, String, Item)> = Vec::new();
    for (acc, vault) in candidates {
        let items = acc.store.list_items(&vault).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
        match reference::pick_item(&items, wanted) {
            Ok(i) => found.push((acc, vault.clone(), i.clone())),
            Err(reference::ReferenceError::Ambiguous { candidates, .. }) => {
                return Err(err(
                    codes::INVALID_PARAMS,
                    format!("mais de um item chamado {wanted}; use o id: {}", candidates.join(", ")),
                ));
            }
            Err(_) => {}
        }
    }
    match found.len() {
        0 => Err(err(codes::NOT_FOUND, format!("item não encontrado: {wanted}"))),
        1 => Ok(found.remove(0)),
        _ => Err(err(
            codes::INVALID_PARAMS,
            format!(
                "mais de um item chamado {wanted}; use o id: {}",
                found.iter().map(|f| f.2.id.clone()).collect::<Vec<_>>().join(", ")
            ),
        )),
    }
}

pub fn get(s: &Session, p: &Value) -> MethodResult {
    let (acc, vault, mut item) = item_of(s, p)?;
    // Identidade antiga: o documento único aparece já no campo novo, sem
    // reescrever o item (ele só muda quando for salvo).
    migrate(&mut item);
    let reveal = p.get("reveal").and_then(Value::as_bool).unwrap_or(false);
    let pending = acc.store.is_pending(&vault, &item.id).unwrap_or(false);
    // Anexos citados que ainda não chegaram do servidor (ou que ele perdeu).
    let missing: Vec<&str> = item
        .attachments
        .iter()
        .filter(|a| !acc.store.cache().has_attachment(&a.id).unwrap_or(false))
        .map(|a| a.id.as_str())
        .collect();
    // Força da senha (0 a 4) para o medidor do detalhe, mesmo sem revelar.
    let strength = item_password(&item).map(|pw| super::watchtower::memo_strength(acc, &item, pw) as u8);
    let password_length = item_password(&item).map(|pw| pw.chars().count());
    // Cartão: bandeira, últimos dígitos e vencimento para a prévia, sem
    // revelar o número.
    let card = match &item.data {
        ItemData::Card(c) => {
            let digits: String = c.number.chars().filter(char::is_ascii_digit).collect();
            let brand = if c.brand.trim().is_empty() {
                formats::brand(&digits).to_owned()
            } else {
                c.brand.trim().to_ascii_lowercase()
            };
            json!({ "brand": brand, "last4": digits.get(digits.len().saturating_sub(4)..).unwrap_or(""),
                    "expired": formats::expiry_expired(&c.expiry, &formats::today()) })
        }
        _ => Value::Null,
    };
    Ok(json!({
        "vault_id": vault,
        "card": card,
        "item": full(&item, reveal),
        "pending": pending,
        "missing_attachments": missing,
        "strength": strength,
        "password_length": password_length,
    }))
}

/// O nome da bandeira para mostrar: a escolhida (id conhecido vira nome, texto
/// livre fica como está) ou, vazia, a detectada pelo número.
pub(crate) fn brand_name(brand: &str, number: &str) -> String {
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

/// Migrações de leitura dos dados do item (hoje, o documento da identidade).
pub(crate) fn migrate(item: &mut Item) {
    if let ItemData::Identity(i) = &mut item.data {
        i.migrate_document();
    }
}

/// A senha que o item guarda (login ou rede Wi-Fi), se não estiver vazia.
fn item_password(item: &Item) -> Option<&str> {
    match &item.data {
        ItemData::Login(l) if !l.password.is_empty() => Some(&l.password),
        ItemData::WifiNetwork(w) if !w.password.is_empty() => Some(&w.password),
        _ => None,
    }
}

/// `read`/`resolve`: o valor de uma referência `opw://`.
pub fn read(s: &Session, p: &Value) -> MethodResult {
    let text =
        p.get("reference").and_then(Value::as_str).ok_or_else(|| err(codes::INVALID_PARAMS, "informe a referência"))?;
    let r = Reference::parse(text).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let (acc, vault) = find_vault(s, p, &r.vault)?;
    let items = acc.store.list_items(&vault).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    let item = reference::pick_item(&items, &r.item).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?;
    let value = if matches!(r.field.to_lowercase().as_str(), "totp" | "otp") {
        current_totp(item)?
    } else {
        reference::field_value(item, &r.field).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?
    };
    Ok(json!(value))
}

pub fn current_totp(item: &Item) -> Result<String, MethodError> {
    let ItemData::Login(Login { totp: Some(t), .. }) = &item.data else {
        return Err(err(codes::NOT_FOUND, "o item não tem código 2FA"));
    };
    let totp = Totp::parse(t).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(totp.code_at((now_ms() / 1000) as u64))
}

pub fn totp(s: &Session, p: &Value) -> MethodResult {
    let (_, _, item) = item_of(s, p)?;
    let code = current_totp(&item)?;
    let ItemData::Login(Login { totp: Some(t), .. }) = &item.data else { unreachable!() };
    let totp = Totp::parse(t).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    let remaining = totp.remaining((now_ms() / 1000) as u64);
    Ok(json!({ "code": code, "remaining": remaining, "period": totp.period }))
}

/// `recovery_code.mark`: `{vault, item, index, used}` marca (ou desmarca) um
/// código de recuperação do 2FA como usado, numa revisão nova do item.
pub fn mark_recovery_code(s: &mut Session, p: &Value) -> MethodResult {
    let index = p.get("index").and_then(Value::as_u64).ok_or_else(|| err(codes::INVALID_PARAMS, "informe o índice"))?;
    let used = p.get("used").and_then(Value::as_bool).unwrap_or(true);
    let (acc_id, vault, mut item) = {
        let (acc, vault, item) = item_of(s, p)?;
        (acc.device.account_id.clone(), vault, item)
    };
    let acc = s.accounts.get_mut(&acc_id).expect("conta existe");
    require_write(acc, &vault)?;
    let ItemData::Login(login) = &mut item.data else {
        return Err(err(codes::INVALID_PARAMS, "só logins têm códigos de recuperação"));
    };
    if !login.mark_recovery_code(index as usize, used) {
        return Err(err(codes::NOT_FOUND, "código de recuperação inexistente"));
    }
    let remaining = omapasswd_core::vault::item::RecoveryCode::remaining(&login.recovery_codes);
    let now = now_ms();
    item.updated_at = now;
    acc.store.save_item(&vault, &item, now).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "remaining": remaining }))
}

/// O que a GUI mostra de um TOTP lido ou colado, sem o segredo.
pub fn describe_totp(text: &str) -> MethodResult {
    let t = Totp::parse(text).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    Ok(json!({
        "issuer": t.issuer,
        "account": t.account,
        "digits": t.digits,
        "period": t.period,
    }))
}

/// `create`: `{vault, kind: "login"|"note", title, username?, password?, url?, notes?, totp?}`.
pub fn create(s: &mut Session, p: &Value) -> MethodResult {
    let vault_name = p.get("vault").and_then(Value::as_str).unwrap_or("Pessoal");
    let title = p
        .get("title")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| err(codes::INVALID_PARAMS, "informe o título"))?;
    let (acc, vault) = find_vault_mut(s, p, vault_name)?;
    require_write(acc, &vault)?;
    let now = now_ms();
    let id = omapasswd_core::crypto::account::new_id().map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let data = match p.get("kind").and_then(Value::as_str).unwrap_or("login") {
        "login" => ItemData::Login(Login {
            username: text("username"),
            password: text("password"),
            urls: p
                .get("url")
                .and_then(Value::as_str)
                .map(|u| vec![LoginUrl { url: u.into(), exact_host: false, allow_http: false }])
                .unwrap_or_default(),
            totp: p.get("totp").and_then(Value::as_str).map(str::to_owned),
            recovery_codes: vec![],
        }),
        "note" => ItemData::SecureNote,
        other => return Err(err(codes::INVALID_PARAMS, format!("tipo não suportado pelo terminal: {other}"))),
    };
    let mut item = Item::new(id.clone(), title.into(), data, now);
    item.notes = text("notes");
    acc.store.save_item(&vault, &item, now).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "vault_id": vault, "id": id }))
}

/// `edit`: campos opcionais `title`, `username`, `password`, `url`, `notes`, `totp`.
pub fn edit(s: &mut Session, p: &Value) -> MethodResult {
    let (acc_id, vault, mut item) = {
        let (acc, vault, item) = item_of(s, p)?;
        (acc.device.account_id.clone(), vault, item)
    };
    let get = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_owned);
    if let Some(t) = get("title") {
        item.title = t;
    }
    if let Some(n) = get("notes") {
        item.notes = n;
    }
    if let ItemData::Login(l) = &mut item.data {
        if let Some(u) = get("username") {
            l.username = u;
        }
        if let Some(pw) = get("password") {
            l.password = pw;
        }
        if let Some(url) = get("url") {
            l.urls = vec![LoginUrl { url, exact_host: false, allow_http: false }];
        }
        if let Some(t) = get("totp") {
            Totp::parse(&t).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
            l.totp = Some(t);
        }
    }
    let now = now_ms();
    item.updated_at = now;
    let acc = s.accounts.get_mut(&acc_id).expect("conta existe");
    require_write(acc, &vault)?;
    acc.store.save_item(&vault, &item, now).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "vault_id": vault, "id": item.id }))
}

pub fn delete(s: &mut Session, p: &Value) -> MethodResult {
    let (acc_id, vault, item) = {
        let (acc, vault, item) = item_of(s, p)?;
        (acc.device.account_id.clone(), vault, item)
    };
    let acc = s.accounts.get_mut(&acc_id).expect("conta existe");
    require_write(acc, &vault)?;
    acc.store.trash_item(&vault, &item.id, now_ms()).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "vault_id": vault, "id": item.id, "trashed": true }))
}

/// `generate`: `{kind: "password"|"passphrase"|"pin", length?, words?, symbols?, separator?}`.
pub fn generate(p: &Value) -> MethodResult {
    let n = |k: &str| p.get(k).and_then(Value::as_u64).map(|v| v as usize);
    let value = match p.get("kind").and_then(Value::as_str).unwrap_or("password") {
        "passphrase" => generator::passphrase(&PassphraseOptions {
            words: n("words").unwrap_or(5),
            separator: p.get("separator").and_then(Value::as_str).unwrap_or("-").into(),
            ..Default::default()
        }),
        "pin" => generator::pin(n("length").unwrap_or(6)),
        _ => generator::password(&PasswordOptions {
            length: n("length").unwrap_or(20),
            symbols: p.get("symbols").and_then(Value::as_bool).unwrap_or(true),
            ..Default::default()
        }),
    }
    .map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    Ok(json!(value.as_str()))
}

/// `item.save`: grava o item inteiro (o editor da GUI). Cria se `id` vier vazio.
pub fn save_item(s: &mut Session, p: &Value) -> MethodResult {
    let vault = p.get("vault").and_then(Value::as_str).ok_or_else(|| err(codes::INVALID_PARAMS, "informe o cofre"))?;
    let mut raw = p.get("item").cloned().ok_or_else(|| err(codes::INVALID_PARAMS, "informe o item"))?;
    let now = now_ms();
    if raw.get("id").and_then(Value::as_str).is_none_or(str::is_empty) {
        raw["id"] = json!(omapasswd_core::crypto::account::new_id().map_err(|e| err(codes::INTERNAL, e.to_string()))?);
        raw["created_at"] = json!(now);
    }
    raw["schema"] = json!(omapasswd_core::vault::item::SCHEMA_VERSION);
    raw["updated_at"] = json!(now);
    if raw.get("created_at").is_none() {
        raw["created_at"] = json!(now);
    }
    let item: Item =
        serde_json::from_value(raw).map_err(|e| err(codes::INVALID_PARAMS, format!("item inválido: {e}")))?;
    if item.title.trim().is_empty() {
        return Err(err(codes::INVALID_PARAMS, "o título não pode ficar vazio"));
    }
    let mut item = item;
    migrate(&mut item);
    if let ItemData::Login(Login { totp: Some(t), .. }) = &item.data {
        Totp::parse(t).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    }
    let (acc, vault_id) = find_vault_mut(s, p, vault)?;
    require_write(acc, &vault_id)?;
    acc.store.save_item(&vault_id, &item, now).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "vault_id": vault_id, "id": item.id }))
}

/// `history`: versões anteriores (com segredos, só para a GUI).
pub fn history(s: &Session, p: &Value) -> MethodResult {
    let (acc, vault, item) = item_of(s, p)?;
    let revs = acc.store.history(&vault, &item.id).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(Value::Array(revs.into_iter().map(|r| json!({ "rev": r.rev, "created_at": r.created_at, "conflict": r.conflict, "item": full(&r.item, true) })).collect()))
}

pub fn history_restore(s: &mut Session, p: &Value) -> MethodResult {
    let rev = p.get("rev").and_then(Value::as_u64).ok_or_else(|| err(codes::INVALID_PARAMS, "informe a revisão"))?;
    let (acc_id, vault, item) = {
        let (acc, vault, item) = item_of(s, p)?;
        (acc.device.account_id.clone(), vault, item)
    };
    let acc = s.accounts.get_mut(&acc_id).expect("conta existe");
    require_write(acc, &vault)?;
    acc.store.restore_revision(&vault, &item.id, rev, now_ms()).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "restored": rev }))
}

/// `trash`: itens na lixeira de todos os cofres.
pub fn trash(s: &Session, p: &Value) -> MethodResult {
    let mut out = Vec::new();
    for acc in accounts_for(s, p) {
        for vault in acc.store.vault_ids() {
            for t in acc.store.trash(&vault).map_err(|e| err(codes::INTERNAL, e.to_string()))? {
                let mut v = summary(acc, &vault, &t.item);
                v["deleted_at"] = json!(t.deleted_at);
                out.push(v);
            }
        }
    }
    Ok(Value::Array(out))
}

pub fn trash_restore(s: &mut Session, p: &Value) -> MethodResult {
    let vault = p.get("vault").and_then(Value::as_str).ok_or_else(|| err(codes::INVALID_PARAMS, "informe o cofre"))?;
    let id =
        p.get("item").and_then(Value::as_str).ok_or_else(|| err(codes::INVALID_PARAMS, "informe o item"))?.to_owned();
    let (acc, vault_id) = find_vault_mut(s, p, vault)?;
    require_write(acc, &vault_id)?;
    acc.store.restore_item(&vault_id, &id, now_ms()).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "restored": id }))
}
