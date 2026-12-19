//! Watchtower de uma conta: o relatório (local), o cache cifrado das faixas de
//! vazamento (só prefixos de 5 caracteres do SHA-1 saem do aparelho), a
//! conferência de uma senha antes de salvar, o "Ignorar" e a regra dos 7 dias
//! da checagem periódica.
//!
//! Quem chama decide se a checagem pela rede está ligada; a rede nunca é usada
//! com ela desligada.

use std::collections::{BTreeSet, HashMap};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::breach::{CACHE_TTL_MS, RangeCache, RangeClient, hash_parts};
use crate::vault::generator::Strength;
use crate::vault::item::{Item, ItemData};
use crate::vault::watchtower::{self, Report, ignore_token, password_of};

use super::{Error, OpenAccount, now_ms};

const LAST_CHECK: &str = "breach_last_check";

/// Endereço da API de senhas vazadas. Nos builds de depuração,
/// `OMAPASSWD_HIBP_URL` aponta para um servidor falso dos testes.
pub fn base_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("OMAPASSWD_HIBP_URL") {
        return url;
    }
    crate::breach::DEFAULT_BASE.to_owned()
}

pub fn client() -> Result<RangeClient, Error> {
    RangeClient::new(&base_url()).map_err(Error::internal)
}

/// O cache das faixas, cifrado com chaves locais da conta.
pub fn range_cache(acc: &OpenAccount) -> RangeCache<'_> {
    RangeCache::new(
        acc.store.cache(),
        &acc.device.account_id,
        acc.unlocked.local_key("breach-cache"),
        acc.unlocked.local_key("breach-cache-tag"),
    )
}

/// Os itens de todos os cofres da conta.
pub fn items(acc: &OpenAccount) -> Vec<(String, Item)> {
    acc.store
        .vault_ids()
        .into_iter()
        .flat_map(|v| acc.store.list_items(&v).unwrap_or_default().into_iter().map(move |i| (v.clone(), i)))
        .collect()
}

/// Quando a última checagem completa terminou.
pub fn last_check(acc: &OpenAccount) -> Option<i64> {
    let bytes = acc.store.cache().meta(LAST_CHECK).ok()??;
    Some(i64::from_le_bytes(bytes.try_into().ok()?))
}

/// A checagem periódica venceu (7 dias, ou relógio voltou para trás)?
pub fn weekly_due(acc: &OpenAccount, now: i64) -> bool {
    last_check(acc).is_none_or(|t| now - t >= CACHE_TTL_MS || t > now)
}

/// A força da senha, guardada na memória da conta destravada. A chave da
/// memória é um HMAC do item (título, usuário) e da senha, nunca a senha.
pub fn memo_strength(acc: &OpenAccount, item: &Item, password: &str) -> Strength {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(acc.unlocked.local_key("watchtower-memo").expose())
        .expect("HMAC aceita qualquer chave");
    let user = match &item.data {
        ItemData::Login(l) => l.username.as_str(),
        _ => "",
    };
    for part in [item.title.as_str(), user, password] {
        mac.update(&(part.len() as u64).to_le_bytes());
        mac.update(part.as_bytes());
    }
    let key: [u8; 32] = mac.finalize().into_bytes().into();
    let mut memo = acc.strength_memo.lock().expect("mutex");
    *memo.entry(key).or_insert_with(|| watchtower::item_strength(item, password))
}

/// O relatório da conta, só com o que já está no cache. Com a checagem
/// desligada, nenhum item aparece como vazado.
pub fn report(acc: &OpenAccount, breach_check: bool) -> (Vec<(String, Item)>, Report) {
    let all = items(acc);
    let cache = range_cache(acc);
    let r = watchtower::analyze_with(
        &all,
        |pw| if breach_check { cache.count(pw) } else { None },
        |item, pw| memo_strength(acc, item, pw),
    );
    (all, r)
}

/// Os prefixos que a checagem precisa baixar (todos com `force`).
pub fn prefixes_to_fetch(acc: &OpenAccount, force: bool, now: i64) -> BTreeSet<String> {
    let cache = range_cache(acc);
    items(acc)
        .iter()
        .filter_map(|(_, i)| password_of(i).map(|pw| hash_parts(pw).0))
        .filter(|p| force || !cache.fresh(p, now))
        .collect()
}

/// Grava as faixas baixadas e, se a checagem foi completa, a hora dela.
pub fn store_ranges(
    acc: &OpenAccount,
    ranges: &[(&String, &HashMap<String, u64>)],
    complete: bool,
    now: i64,
) -> Result<(), Error> {
    let cache = range_cache(acc);
    for (prefix, range) in ranges {
        cache.put(prefix, range, now).map_err(Error::internal)?;
    }
    if complete {
        let _ = acc.store.cache().set_meta(LAST_CHECK, &now.to_le_bytes());
    }
    Ok(())
}

/// Checagem completa de uma conta: baixa o que falta e grava. Devolve o erro
/// de rede, se a checagem parou no meio (o que já veio fica gravado).
pub async fn check(acc: &OpenAccount, force: bool) -> Result<Option<String>, Error> {
    let now = now_ms();
    let wanted = prefixes_to_fetch(acc, force, now);
    let http = client()?;
    let mut fetched = Vec::new();
    let mut failure = None;
    for prefix in &wanted {
        match http.range(prefix).await {
            Ok(range) => fetched.push((prefix, range)),
            Err(e) => {
                failure = Some(e.to_string());
                break;
            }
        }
    }
    let refs: Vec<_> = fetched.iter().map(|(p, r)| (*p, r)).collect();
    store_ranges(acc, &refs, failure.is_none(), now)?;
    Ok(failure)
}

/// Quantos vazamentos a senha tem, se a faixa dela está no cache e valendo.
pub fn cached_password_count(acc: &OpenAccount, password: &str, now: i64) -> Option<u64> {
    let (prefix, _) = hash_parts(password);
    let cache = range_cache(acc);
    cache.fresh(&prefix, now).then(|| cache.count(password).unwrap_or(0))
}

/// A senha que o usuário vai salvar está em algum vazamento? Usa o cache se a
/// faixa estiver valendo; senão consulta (só o prefixo) e guarda a faixa.
pub async fn check_password(acc: &OpenAccount, password: &str) -> Result<u64, Error> {
    let now = now_ms();
    if let Some(n) = cached_password_count(acc, password, now) {
        return Ok(n);
    }
    let (prefix, suffix) = hash_parts(password);
    let range = client()?.range(&prefix).await.map_err(|e| Error::Unavailable(e.to_string()))?;
    let _ = range_cache(acc).put(&prefix, &range, now);
    Ok(range.get(suffix.as_str()).copied().unwrap_or(0))
}

/// Dispensa (ou volta a mostrar) os alertas de um item até a senha dele mudar.
pub fn ignore(acc: &mut OpenAccount, vault_id: &str, item_id: &str, on: bool) -> Result<(), Error> {
    acc.require_write(vault_id)?;
    let mut item = acc.store.get_item(vault_id, item_id).map_err(|_| Error::NotFound("item não encontrado".into()))?;
    let token = match password_of(&item) {
        Some(pw) if on => Some(ignore_token(&item.id, pw)),
        Some(_) => None,
        None => return Err(Error::Invalid("o item não tem senha".into())),
    };
    item.watchtower_ignore = token;
    acc.store.save_item(vault_id, &item, now_ms()).map_err(Error::internal)
}
