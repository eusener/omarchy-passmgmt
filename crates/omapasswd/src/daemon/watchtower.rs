//! Watchtower no daemon: o relatório (local), a checagem de vazamentos pela
//! rede (só prefixos de 5 caracteres do SHA-1), a checagem de uma senha antes
//! de salvar, o "Ignorar" e a checagem semanal.
//!
//! A rede nunca é usada com a checagem desligada nas configurações, e as
//! consultas acontecem sem segurar o lock da sessão.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use omapasswd_core::breach::hash_parts;
use omapasswd_core::vault::watchtower::ItemRef;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::accounts::now_ms;
use super::session::{Daemon, Event, MethodError, MethodResult, Session, pick_account};

use omapasswd_core::app::watchtower::{self as core_wt, last_check, range_cache};

fn err(code: i64, msg: impl Into<String>) -> MethodError {
    MethodError::new(code, msg)
}

fn client() -> Result<omapasswd_core::breach::RangeClient, MethodError> {
    Ok(core_wt::client()?)
}

pub(crate) use omapasswd_core::app::watchtower::memo_strength;

/// O relatório de todas as contas destravadas, só com o que já está no cache.
pub fn report(s: &Session) -> MethodResult {
    if s.locked() {
        return Err(err(codes::LOCKED, "cofre travado"));
    }
    let enabled = s.settings.breach_check;
    let (mut breached, mut reused, mut weak, mut no_2fa, mut ignored) = (vec![], vec![], vec![], vec![], vec![]);
    let mut unchecked = 0;
    let mut last: Option<i64> = None;
    for acc in s.accounts.values() {
        let (all, r) = core_wt::report(acc, enabled);
        let find = |r: &ItemRef| all.iter().find(|(v, i)| *v == r.vault_id && i.id == r.id).map(|(_, i)| i);
        let summary = |r: &ItemRef| find(r).map(|i| super::vaultapi::summary(acc, &r.vault_id, i));
        breached.extend(r.breached.iter().filter_map(|b| {
            let mut v = summary(&b.item)?;
            v["count"] = json!(b.count);
            Some(v)
        }));
        reused.extend(
            r.reused
                .iter()
                .map(|g| json!({ "total": g.total, "items": g.items.iter().filter_map(summary).collect::<Vec<_>>() })),
        );
        weak.extend(r.weak.iter().filter_map(|w| {
            let mut v = summary(&w.item)?;
            v["strength"] = json!(w.strength);
            Some(v)
        }));
        no_2fa.extend(r.no_2fa.iter().filter_map(summary));
        ignored.extend(r.ignored.iter().filter_map(summary));
        unchecked += if enabled { r.unchecked } else { 0 };
        last = last.max(last_check(acc));
    }
    Ok(json!({
        "breach_check": enabled,
        "last_check": last,
        "unchecked": unchecked,
        "breached": breached,
        "reused": reused,
        "weak": weak,
        "no_2fa": no_2fa,
        "ignored": ignored,
    }))
}

/// Baixa as faixas que faltam ou venceram (todas, com `force`) e devolve o
/// relatório atualizado.
pub async fn check(d: &Daemon, force: bool) -> MethodResult {
    let now = now_ms();
    // 1. Sob o lock: quais prefixos cada conta precisa.
    let wanted: BTreeMap<String, BTreeSet<String>> = {
        let s = d.session.lock().await;
        if s.locked() {
            return Err(err(codes::LOCKED, "cofre travado"));
        }
        if !s.settings.breach_check {
            return Err(err(codes::DENIED, "a checagem de senhas vazadas está desligada nas configurações"));
        }
        s.accounts
            .values()
            .map(|acc| (acc.device.account_id.clone(), core_wt::prefixes_to_fetch(acc, force, now)))
            .collect()
    };
    // 2. Sem o lock: as consultas, uma por prefixo, mesmo que várias contas o tenham.
    let prefixes: BTreeSet<&String> = wanted.values().flatten().collect();
    let http = client()?;
    let mut fetched = BTreeMap::new();
    let mut failure = None;
    for prefix in prefixes {
        match http.range(prefix).await {
            Ok(range) => {
                fetched.insert(prefix.clone(), range);
            }
            Err(e) => {
                failure = Some(e.to_string());
                break;
            }
        }
    }
    // 3. Sob o lock de novo: grava no cache de cada conta que ainda está aberta.
    let s = d.session.lock().await;
    for (account_id, prefixes) in &wanted {
        let Some(acc) = s.accounts.get(account_id) else { continue };
        let ranges: Vec<_> = prefixes.iter().filter_map(|p| fetched.get(p).map(|r| (p, r))).collect();
        core_wt::store_ranges(acc, &ranges, failure.is_none(), now)?;
    }
    let mut out = report(&s)?;
    drop(s);
    let _ = d.events.send(Event { method: "watchtower_changed".into(), params: json!(null) });
    if let Some(e) = failure {
        out["error"] = json!(e);
    }
    Ok(out)
}

/// `strength`: a força estimada (zxcvbn, 0 a 4) de uma senha que o usuário
/// está digitando, com palavras do item como contexto. Nada sai do dispositivo
/// e nada é guardado.
pub fn estimate(p: &Value) -> MethodResult {
    let password =
        p.get("password").and_then(Value::as_str).ok_or_else(|| err(codes::INVALID_PARAMS, "informe a senha"))?;
    let context: Vec<&str> = p
        .get("context")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let score = omapasswd_core::vault::generator::strength(password, &context) as u8;
    Ok(json!({ "score": score, "length": password.chars().count() }))
}

/// `watchtower.password`: a senha que o usuário vai salvar está em algum
/// vazamento? Usa o cache se a faixa estiver valendo.
pub async fn check_password(d: &Daemon, p: &Value) -> MethodResult {
    let password = zeroize::Zeroizing::new(p.get("password").and_then(Value::as_str).unwrap_or_default().to_owned());
    let (prefix, suffix) = hash_parts(&password);
    let now = now_ms();
    let account_id = {
        let s = d.session.lock().await;
        let acc = pick_account(&s, p)?;
        if !s.settings.breach_check || password.is_empty() {
            return Ok(json!({ "breach_check": s.settings.breach_check, "count": null }));
        }
        if let Some(count) = core_wt::cached_password_count(acc, &password, now) {
            return Ok(json!({ "breach_check": true, "count": count }));
        }
        acc.device.account_id.clone()
    };
    let range = client()?.range(&prefix).await.map_err(|e| err(codes::UNAVAILABLE, e.to_string()))?;
    if let Some(acc) = d.session.lock().await.accounts.get(&account_id) {
        let _ = range_cache(acc).put(&prefix, &range, now);
    }
    Ok(json!({ "breach_check": true, "count": range.get(suffix.as_str()).copied().unwrap_or(0) }))
}

/// `watchtower.ignore`: dispensa (ou volta a mostrar) os alertas de um item
/// até a senha dele mudar.
pub fn ignore(s: &mut Session, p: &Value) -> MethodResult {
    if s.locked() {
        return Err(err(codes::LOCKED, "cofre travado"));
    }
    let vault = p.get("vault").and_then(Value::as_str).unwrap_or_default();
    let item_id = p.get("item").and_then(Value::as_str).unwrap_or_default();
    let on = p.get("ignored").and_then(Value::as_bool).unwrap_or(true);
    let (acc, vault_id) = super::vaultapi::find_vault_mut(s, p, vault)?;
    core_wt::ignore(acc, &vault_id, item_id, on)?;
    Ok(json!({ "ignored": on }))
}

/// A checagem semanal está vencida para alguma conta destravada?
pub async fn weekly_due(d: &Daemon, now: i64) -> bool {
    let s = d.session.lock().await;
    !s.locked() && s.settings.breach_check && s.accounts.values().any(|a| core_wt::weekly_due(a, now))
}

/// Laço da checagem semanal. Com o cofre travado na hora, ela roda na
/// primeira volta depois do desbloqueio.
pub async fn run_weekly(d: Daemon, every: Duration) {
    loop {
        tokio::time::sleep(every).await;
        if !weekly_due(&d, now_ms()).await {
            continue;
        }
        match check(&d, false).await {
            Ok(r) if r.get("error").is_some() => {
                tracing::warn!(error = %r["error"], "checagem semanal de senhas vazadas incompleta")
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e.message, "checagem semanal de senhas vazadas falhou"),
        }
    }
}
