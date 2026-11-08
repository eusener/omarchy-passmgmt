//! Exportação, restauração e backup local automático.
//!
//! - `export.backup`: `.opwbackup` cifrado com uma senha escolhida.
//! - `export.json`: JSON em claro, só depois de reconfirmar a senha mestra.
//! - `backup.restore`: restaura um `.opwbackup` (de senha ou do Kit) na conta
//!   destravada, com itens, anexos e histórico.
//! - Backup automático: semanal, com o cofre destravado (ou no próximo
//!   desbloqueio), cifrado para o Emergency Kit de cada conta, guardando as 8
//!   cópias mais recentes. `backups.verify` decifra o mais recente em memória.
//!
//! Todo arquivo é gravado ao lado do destino e renomeado (gravação atômica),
//! com modo 0600.

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use omapasswd_core::backup::{self, AccountDump, Contents, ItemDump, Manifest, RevisionDump, Secret, VaultDump};
use omapasswd_core::crypto::kdf::SecretKey;
use omapasswd_core::vault::item::Item;
use omapasswd_proto::ipc::codes;
use secrecy::SecretString;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::accounts::now_ms;
use super::session::{Daemon, Event, MethodError, MethodResult, OpenAccount, Session, pick_account, pick_account_mut};

/// Cópias mantidas por conta.
pub const KEEP: usize = 8;
const WEEK_MS: i64 = 7 * 24 * 3600 * 1000;
const VERIFY_REMINDER_MS: i64 = 90 * 24 * 3600 * 1000;
const LAST: &str = "backup_last";
const FIRST: &str = "backup_first";
const VERIFIED: &str = "backup_verified";

fn err(code: i64, msg: impl Into<String>) -> MethodError {
    MethodError::new(code, msg)
}

fn internal(e: impl std::fmt::Display) -> MethodError {
    err(codes::INTERNAL, e.to_string())
}

fn str_param<'a>(p: &'a Value, key: &str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// O cofre Pessoal da conta: o único sem nome cifrado.
pub fn personal_vault(acc: &OpenAccount) -> Option<String> {
    acc.store.vault_ids().into_iter().find(|v| acc.store.vault_name(v).is_err())
}

fn meta_time(acc: &OpenAccount, key: &str) -> Option<i64> {
    let b = acc.store.cache().meta(key).ok()??;
    Some(i64::from_le_bytes(b.try_into().ok()?))
}

fn set_meta_time(acc: &OpenAccount, key: &str, t: i64) {
    let _ = acc.store.cache().set_meta(key, &t.to_le_bytes());
}

/// Grava ao lado do destino, sincroniza e renomeia.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)?;
        std::fs::File::open(dir)?.sync_all()
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Todo o conteúdo de uma conta (ou de um cofre dela), em claro na memória.
pub fn dump(acc: &OpenAccount, only_vault: Option<&str>) -> Result<Contents, MethodError> {
    let personal = personal_vault(acc);
    let mut attachments = std::collections::BTreeMap::new();
    let mut vaults = Vec::new();
    for vault_id in acc.store.vault_ids() {
        if only_vault.is_some_and(|v| v != vault_id) {
            continue;
        }
        let mut items = Vec::new();
        for item in acc.store.list_items(&vault_id).map_err(internal)? {
            let mut history: Vec<RevisionDump> = acc
                .store
                .history(&vault_id, &item.id)
                .map_err(internal)?
                .into_iter()
                .map(|r| RevisionDump { rev: r.rev, created_at: r.created_at, item: r.item })
                .collect();
            history.reverse();
            for a in item.attachments.iter().chain(history.iter().flat_map(|r| r.item.attachments.iter())) {
                let path = backup::attachment_path(&vault_id, &a.id);
                if attachments.contains_key(&path) {
                    continue;
                }
                if let Ok(bytes) = acc.store.read_attachment(&vault_id, a) {
                    attachments.insert(path, bytes);
                }
            }
            items.push(ItemDump { item, history });
        }
        vaults.push(VaultDump {
            name: acc.store.vault_name(&vault_id).unwrap_or_else(|_| "Pessoal".into()),
            personal: personal.as_deref() == Some(vault_id.as_str()),
            vault_id,
            items,
        });
    }
    if only_vault.is_some() && vaults.is_empty() {
        return Err(err(codes::NOT_FOUND, "cofre não encontrado"));
    }
    Ok(Contents {
        manifest: Manifest {
            format: 1,
            created_at: now_ms(),
            accounts: vec![AccountDump {
                account_id: acc.device.account_id.clone(),
                email: acc.device.email.clone(),
                server_url: acc.device.server_url.clone(),
                vaults,
            }],
        },
        attachments,
    })
}

fn summary(c: &Contents) -> Value {
    let items: usize = c.manifest.accounts.iter().flat_map(|a| &a.vaults).map(|v| v.items.len()).sum();
    json!({ "items": items, "attachments": c.attachments.len() })
}

fn scope<'a>(s: &'a Session, p: &Value) -> Result<(&'a OpenAccount, Option<String>), MethodError> {
    let acc = pick_account(s, p)?;
    let vault = Some(str_param(p, "vault")).filter(|v| !v.is_empty()).map(str::to_owned);
    if let Some(v) = &vault
        && !acc.store.vault_ids().contains(v)
    {
        return Err(err(codes::NOT_FOUND, "cofre não encontrado"));
    }
    Ok((acc, vault))
}

fn target(p: &Value) -> Result<PathBuf, MethodError> {
    let path = str_param(p, "path");
    if path.is_empty() {
        return Err(err(codes::INVALID_PARAMS, "informe onde gravar"));
    }
    Ok(PathBuf::from(path))
}

/// `export.backup {path, password, vault?}`
pub fn export_backup(s: &Session, p: &Value) -> MethodResult {
    let password = SecretString::from(str_param(p, "password").to_owned());
    if str_param(p, "password").chars().count() < 8 {
        return Err(err(codes::INVALID_PARAMS, "use uma senha de pelo menos 8 caracteres"));
    }
    let path = target(p)?;
    let (acc, vault) = scope(s, p)?;
    let contents = dump(acc, vault.as_deref())?;
    let plain = backup::pack(&contents).map_err(internal)?;
    let file =
        backup::seal_with_password(&plain, &password, super::session::kdf_for_new_accounts()).map_err(internal)?;
    write_atomic(&path, &file).map_err(internal)?;
    let mut out = summary(&contents);
    out["path"] = json!(path);
    Ok(out)
}

/// `export.json {path, master_password, vault?}`: JSON em claro.
pub fn export_json(s: &Session, p: &Value) -> MethodResult {
    let path = target(p)?;
    let (acc, vault) = scope(s, p)?;
    acc.device
        .unlock(&SecretString::from(str_param(p, "master_password").to_owned()))
        .map_err(|_| err(codes::UNLOCK_FAILED, "senha mestra incorreta"))?;
    let contents = dump(acc, vault.as_deref())?;
    write_atomic(&path, &plain_json(&contents)).map_err(internal)?;
    let mut out = summary(&contents);
    out["path"] = json!(path);
    Ok(out)
}

/// O JSON em claro: o manifesto, com os anexos em Base64 por caminho.
pub fn plain_json(contents: &Contents) -> Zeroizing<Vec<u8>> {
    let attachments: serde_json::Map<String, Value> = contents
        .attachments
        .iter()
        .map(|(k, v)| (k.clone(), json!(base64::engine::general_purpose::STANDARD.encode(v.as_slice()))))
        .collect();
    let mut doc = serde_json::to_value(&contents.manifest).expect("serializa");
    doc["attachments"] = Value::Object(attachments);
    Zeroizing::new(serde_json::to_vec_pretty(&doc).expect("serializa"))
}

/// `backup.inspect {path}`: de senha ou do Kit (e de qual conta).
pub fn inspect(p: &Value) -> MethodResult {
    let bytes = std::fs::read(str_param(p, "path")).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?;
    let kind = backup::kind(&bytes).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    Ok(serde_json::to_value(kind).expect("serializa"))
}

/// Grava um item restaurado (histórico primeiro, do mais antigo ao atual),
/// com os anexos cifrados de novo para o cofre de destino.
fn restore_item(
    acc: &mut OpenAccount,
    from_vault: &str,
    to_vault: &str,
    dump: &ItemDump,
    files: &std::collections::BTreeMap<String, Zeroizing<Vec<u8>>>,
    taken: &std::collections::HashSet<String>,
) -> Result<usize, MethodError> {
    let id = if taken.contains(&dump.item.id) {
        omapasswd_core::crypto::account::new_id().map_err(internal)?
    } else {
        dump.item.id.clone()
    };
    let mut refs = HashMap::new();
    for a in dump.item.attachments.iter().chain(dump.history.iter().flat_map(|r| r.item.attachments.iter())) {
        if refs.contains_key(&a.id) {
            continue;
        }
        if let Some(bytes) = files.get(&backup::attachment_path(from_vault, &a.id)) {
            let r = acc.store.store_attachment(to_vault, &a.file_name, &a.mime_type, bytes).map_err(internal)?;
            refs.insert(a.id.clone(), r);
        }
    }
    let fix = |item: &Item| {
        let mut item = item.clone();
        item.id = id.clone();
        item.attachments = item.attachments.iter().filter_map(|a| refs.get(&a.id).cloned()).collect();
        item
    };
    for rev in &dump.history {
        acc.store.save_item(to_vault, &fix(&rev.item), rev.created_at).map_err(internal)?;
    }
    acc.store.save_item(to_vault, &fix(&dump.item), now_ms()).map_err(internal)?;
    Ok(refs.len())
}

/// `backup.restore {path, password? | master_password + secret_key}`
pub async fn restore(d: &Daemon, p: &Value) -> MethodResult {
    let bytes = std::fs::read(str_param(p, "path")).map_err(|e| err(codes::NOT_FOUND, e.to_string()))?;
    let kind = backup::kind(&bytes).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let password = SecretString::from(str_param(p, "password").to_owned());
    let master = SecretString::from(str_param(p, "master_password").to_owned());
    let secret_key = match kind {
        backup::Kind::Kit { .. } => Some(
            SecretKey::parse(str_param(p, "secret_key"))
                .map_err(|e| err(codes::INVALID_PARAMS, format!("Secret Key: {e}")))?,
        ),
        backup::Kind::Password => None,
    };
    // O Argon2id leva um tempo: fora do lock da sessão.
    let plain = tokio::task::spawn_blocking(move || {
        let secret = match &secret_key {
            Some(sk) => Secret::Kit { password: &master, secret_key: sk },
            None => Secret::Password(&password),
        };
        backup::open(&bytes, secret)
    })
    .await
    .map_err(internal)?
    .map_err(|e| err(codes::UNLOCK_FAILED, e.to_string()))?;
    let contents = backup::unpack(&plain).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;

    let mut s = d.session.lock().await;
    let acc = pick_account_mut(&mut s, p)?;
    let personal = personal_vault(acc).ok_or_else(|| err(codes::NOT_FOUND, "cofre Pessoal não sincronizado"))?;
    let (mut items, mut attachments, mut vaults) = (0, 0, Vec::new());
    for account in &contents.manifest.accounts {
        for vault in &account.vaults {
            let to = if vault.personal {
                personal.clone()
            } else {
                let (mut syncer, _, _) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
                syncer
                    .create_vault(&mut acc.store, &vault.name, now_ms())
                    .await
                    .map_err(|e| err(codes::SYNC, e.to_string()))?
            };
            let taken = acc.store.list_items(&to).map_err(internal)?.into_iter().map(|i| i.id.clone()).collect();
            for item in &vault.items {
                attachments += restore_item(acc, &vault.vault_id, &to, item, &contents.attachments, &taken)?;
                items += 1;
            }
            vaults.push(json!({ "name": vault.name, "vault_id": to }));
        }
    }
    drop(s);
    let _ = d.events.send(Event { method: "vaults_changed".into(), params: json!(null) });
    Ok(json!({ "items": items, "attachments": attachments, "vaults": vaults }))
}

// ---- backup automático ----

/// Pasta dos backups: a escolhida nas configurações ou `<dados>/backups`.
pub fn backup_dir(s: &Session) -> PathBuf {
    if s.settings.backup_dir.trim().is_empty() {
        s.data_dir.join("backups")
    } else {
        PathBuf::from(s.settings.backup_dir.trim())
    }
}

fn account_dir(s: &Session, acc: &OpenAccount) -> PathBuf {
    backup_dir(s).join(&acc.device.account_id)
}

/// Os backups de uma conta, do mais antigo ao mais novo.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            name.starts_with("omapasswd-") && name.ends_with(".opwbackup")
        })
        .collect();
    list.sort();
    list
}

/// `AAAA-MM-DDTHHMMSS.mmmZ`, que ordena como texto.
fn stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}{:02}{:02}.{:03}Z", rem / 3600, rem % 3600 / 60, rem % 60, ms.rem_euclid(1000))
}

/// Apaga os mais antigos, deixando `KEEP`.
pub fn rotate(dir: &Path) -> std::io::Result<usize> {
    let list = files(dir);
    let extra = list.len().saturating_sub(KEEP);
    for old in &list[..extra] {
        std::fs::remove_file(old)?;
    }
    Ok(extra)
}

/// Faz o backup de uma conta agora.
fn backup_account(s: &Session, acc: &OpenAccount, now: i64) -> Result<PathBuf, MethodError> {
    let dir = account_dir(s, acc);
    let contents = dump(acc, None)?;
    let plain = backup::pack(&contents).map_err(internal)?;
    let file = backup::seal_with_account(&plain, &acc.unlocked, &acc.device.key_record).map_err(internal)?;
    // Dois backups no mesmo milissegundo: o segundo vai para o milissegundo seguinte.
    let mut at = now;
    let mut path = dir.join(format!("omapasswd-{}.opwbackup", stamp(at)));
    while path.exists() {
        at += 1;
        path = dir.join(format!("omapasswd-{}.opwbackup", stamp(at)));
    }
    write_atomic(&path, &file).map_err(internal)?;
    rotate(&dir).map_err(internal)?;
    set_meta_time(acc, LAST, now);
    if meta_time(acc, FIRST).is_none() {
        set_meta_time(acc, FIRST, now);
    }
    Ok(path)
}

/// `backups.run`: backup de todas as contas destravadas, agora.
pub fn run_now(s: &Session) -> MethodResult {
    if s.locked() {
        return Err(err(codes::LOCKED, "cofre travado"));
    }
    let now = now_ms();
    let mut out = Vec::new();
    for acc in s.accounts.values() {
        let path = backup_account(s, acc, now)?;
        out.push(json!({ "account_id": acc.device.account_id, "path": path }));
    }
    Ok(Value::Array(out))
}

fn due(s: &Session, now: i64) -> bool {
    !s.locked()
        && s.settings.backups
        && s.accounts.values().any(|a| meta_time(a, LAST).is_none_or(|t| now - t >= WEEK_MS || t > now))
}

/// Roda o backup semanal se estiver vencido (também chamado ao destravar).
pub async fn run_if_due(d: &Daemon, now: i64) -> bool {
    let s = d.session.lock().await;
    if !due(&s, now) {
        return false;
    }
    let mut ran = false;
    for acc in s.accounts.values() {
        if meta_time(acc, LAST).is_some_and(|t| now - t < WEEK_MS && t <= now) {
            continue;
        }
        match backup_account(&s, acc, now) {
            Ok(path) => {
                tracing::info!(path = %path.display(), "backup automático gravado");
                ran = true;
            }
            Err(e) => tracing::warn!(error = %e.message, "backup automático falhou"),
        }
    }
    drop(s);
    if ran {
        let _ = d.events.send(Event { method: "backups_changed".into(), params: json!(null) });
    }
    ran
}

pub async fn run_weekly(d: Daemon, every: Duration) {
    loop {
        tokio::time::sleep(every).await;
        run_if_due(&d, now_ms()).await;
    }
}

/// `backups.status`
pub fn status(s: &Session) -> MethodResult {
    if s.locked() {
        return Err(err(codes::LOCKED, "cofre travado"));
    }
    let now = now_ms();
    let mut reminder = false;
    let accounts: Vec<Value> = s
        .accounts
        .values()
        .map(|acc| {
            let list = files(&account_dir(s, acc));
            let verified = meta_time(acc, VERIFIED);
            let base = verified.or(meta_time(acc, FIRST));
            if !list.is_empty() && base.is_some_and(|b| now - b >= VERIFY_REMINDER_MS) {
                reminder = true;
            }
            json!({
                "account_id": acc.device.account_id,
                "email": acc.device.email,
                "last_backup": meta_time(acc, LAST),
                "last_verified": verified,
                "copies": list.len(),
                "latest": list.last(),
            })
        })
        .collect();
    Ok(json!({
        "enabled": s.settings.backups,
        "dir": backup_dir(s),
        "keep": KEEP,
        "verify_reminder": reminder,
        "accounts": accounts,
    }))
}

/// `backups.verify`: decifra em memória o backup mais recente de cada conta
/// e confere o conteúdo (manifesto legível, conta certa, anexos presentes).
pub fn verify(s: &Session) -> MethodResult {
    if s.locked() {
        return Err(err(codes::LOCKED, "cofre travado"));
    }
    let now = now_ms();
    let mut out = Vec::new();
    for acc in s.accounts.values() {
        let Some(latest) = files(&account_dir(s, acc)).pop() else {
            out.push(json!({ "account_id": acc.device.account_id, "ok": false, "error": "nenhum backup ainda" }));
            continue;
        };
        let checked = (|| -> Result<Value, String> {
            let bytes = std::fs::read(&latest).map_err(|e| e.to_string())?;
            let plain = backup::open_with_account(&bytes, &acc.unlocked).map_err(|e| e.to_string())?;
            let c = backup::unpack(&plain).map_err(|e| e.to_string())?;
            if c.manifest.accounts.iter().any(|a| a.account_id != acc.device.account_id) {
                return Err("o backup é de outra conta".into());
            }
            for a in &c.manifest.accounts {
                for v in &a.vaults {
                    for i in &v.items {
                        for att in &i.item.attachments {
                            if !c.attachments.contains_key(&backup::attachment_path(&v.vault_id, &att.id)) {
                                return Err(format!("anexo ausente: {}", att.file_name));
                            }
                        }
                    }
                }
            }
            Ok(summary(&c))
        })();
        match checked {
            Ok(mut v) => {
                set_meta_time(acc, VERIFIED, now);
                v["account_id"] = json!(acc.device.account_id);
                v["ok"] = json!(true);
                v["path"] = json!(latest);
                out.push(v);
            }
            Err(e) => out.push(json!({ "account_id": acc.device.account_id, "ok": false, "path": latest, "error": e })),
        }
    }
    Ok(Value::Array(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_sort_as_text() {
        assert_eq!(stamp(0), "1970-01-01T000000.000Z");
        assert_eq!(stamp(1_762_641_015_042), "2025-11-08T223015.042Z");
    }

    #[test]
    fn rotation_keeps_the_newest_eight() {
        let dir = tempfile::tempdir().unwrap();
        for day in 1..=11 {
            std::fs::write(dir.path().join(format!("omapasswd-2026-01-{day:02}T000000Z.opwbackup")), b"x").unwrap();
        }
        std::fs::write(dir.path().join("outro-arquivo.txt"), b"fica").unwrap();
        assert_eq!(rotate(dir.path()).unwrap(), 3);
        let left: Vec<String> =
            files(dir.path()).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), 8);
        assert_eq!(left[0], "omapasswd-2026-01-04T000000Z.opwbackup");
        assert!(dir.path().join("outro-arquivo.txt").exists());
    }

    #[test]
    fn atomic_write_replaces_without_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.opwbackup");
        write_atomic(&path, b"um").unwrap();
        write_atomic(&path, b"dois").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"dois");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
