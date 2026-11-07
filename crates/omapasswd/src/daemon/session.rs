//! Estado da sessão do daemon e o despacho dos métodos.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use omapasswd_core::crypto::account::UnlockedAccount;
use omapasswd_core::vault::cache::Cache;
use omapasswd_core::vault::store::VaultStore;
use omapasswd_proto::ipc::{Role, codes};
use secrecy::SecretString;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Mutex, broadcast};

use super::accounts::{self, AccountError, DeviceFile, FirstAccess};

/// Erro de um método, já com o código JSON-RPC.
#[derive(Debug, Clone, PartialEq)]
pub struct MethodError {
    pub code: i64,
    pub message: String,
}

impl MethodError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

pub type MethodResult = Result<Value, MethodError>;

/// Uma conta destravada neste dispositivo.
pub struct OpenAccount {
    pub device: DeviceFile,
    pub unlocked: UnlockedAccount,
    pub store: VaultStore,
}

impl OpenAccount {
    /// Abre a conta e restaura, sem rede, as chaves dos cofres já sincronizados.
    pub fn open(device: DeviceFile, unlocked: UnlockedAccount, cache: Cache) -> Self {
        let mut store = VaultStore::new(cache);
        if let Err(e) = omapasswd_core::sync::restore_keys(
            &mut store,
            &unlocked.account_id,
            &unlocked.public.sign,
            &unlocked.private.kem,
            &Default::default(),
        ) {
            tracing::error!(%e, "falha ao restaurar as chaves dos cofres");
        }
        Self { device, unlocked, store }
    }

    /// Sincroniza com o servidor, conferindo a identidade fixada.
    pub async fn sync(&mut self) -> Result<omapasswd_core::sync::SyncReport, String> {
        let key = self.device.server_key().map_err(|e| e.to_string())?;
        let (client, verified) =
            omapasswd_core::net::SecureClient::connect(&self.device.server_url, &key, accounts::now_ms())
                .await
                .map_err(|e| e.to_string())?;
        let token = self.device.session_token(&self.unlocked).map_err(|e| e.to_string())?;
        let api = omapasswd_core::sync::Api::new(client.http().clone(), &self.device.server_url, &token);
        let mut syncer = omapasswd_core::sync::Syncer::new(
            api,
            &self.unlocked.account_id,
            self.unlocked.private.sign.clone(),
            self.unlocked.private.kem.clone(),
        );
        syncer.pin_server_key(verified.current);
        let report = syncer.sync(&mut self.store, accounts::now_ms()).await.map_err(|e| e.to_string())?;
        // Revogações de dispositivos e quantos dispositivos a conta tem (para a
        // comparação na rede local e o aviso de dispositivo único).
        if let Ok(r) = client.http().get(client.url("/v1/devices/revocations")).bearer_auth(&token).send().await
            && let Ok(list) = r.json::<omapasswd_proto::api::RevocationList>().await
        {
            let _ =
                self.store.cache().set_meta("revocations", &serde_json::to_vec(&list.revocations).expect("serializa"));
        }
        if let Ok(r) = client.http().get(client.url("/v1/devices")).bearer_auth(&token).send().await
            && let Ok(list) = r.json::<Vec<omapasswd_proto::api::DeviceSummary>>().await
        {
            let _ = self.store.cache().set_meta("device_count", &(list.len() as u64).to_be_bytes());
        }
        Ok(report)
    }

    /// Valor de um campo de item, para copiar.
    pub fn field(&self, vault_id: &str, item_id: &str, field: &str) -> Result<String, MethodError> {
        use omapasswd_core::vault::item::ItemData;
        let item =
            self.store.get_item(vault_id, item_id).map_err(|e| MethodError::new(codes::NOT_FOUND, e.to_string()))?;
        let value = match (field, &item.data) {
            ("password", ItemData::Login(l)) => Some(l.password.clone()),
            ("username", ItemData::Login(l)) => Some(l.username.clone()),
            ("password", ItemData::WifiNetwork(w)) => Some(w.password.clone()),
            ("number", ItemData::Card(c)) => Some(c.number.clone()),
            ("cvv", ItemData::Card(c)) => Some(c.cvv.clone()),
            _ => item
                .fields
                .iter()
                .find(|f| f.label.eq_ignore_ascii_case(field) || f.id == field)
                .map(|f| f.value.clone()),
        };
        value.ok_or_else(|| MethodError::new(codes::NOT_FOUND, format!("o item não tem o campo {field}")))
    }
}

/// O estado compartilhado por todas as conexões.
pub struct Session {
    pub data_dir: PathBuf,
    pub accounts: HashMap<String, OpenAccount>,
    /// Última chamada que conta como atividade.
    pub last_activity: Instant,
    /// Tempo de inatividade até travar.
    pub auto_lock: Duration,
    /// O bloqueio de tela do Omarchy está sendo vigiado.
    pub screen_lock_integration: bool,
    /// Tempo até limpar a área de transferência.
    pub clipboard_clear: Duration,
    /// Sessões de terminal aprovadas e quando foram usadas pela última vez.
    pub cli_approvals: HashMap<super::terminal::TerminalId, Instant>,
    /// Comparação na rede local.
    pub lan: super::lan::LanStatus,
    pub lan_port: u16,
    /// Desbloqueio rápido ligado nas configurações.
    pub quick_enabled: bool,
    /// Chaves embrulhadas na memória para o desbloqueio rápido.
    pub quick: Option<super::quick::QuickUnlock>,
    pub quick_ttl: Duration,
    failed_unlocks: u32,
    retry_after: Option<Instant>,
}

impl Session {
    pub fn locked(&self) -> bool {
        self.accounts.is_empty()
    }
}

/// Atraso depois de `failures` erros seguidos de senha: nenhum nos dois
/// primeiros, depois 1, 2, 4… até 30 segundos.
pub fn unlock_delay(failures: u32) -> Duration {
    if failures < 3 {
        return Duration::ZERO;
    }
    Duration::from_secs((1u64 << (failures - 3).min(5)).min(30))
}

/// Evento para as conexões da GUI.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub method: String,
    pub params: Value,
}

/// O daemon: sessão + canal de eventos.
#[derive(Clone)]
pub struct Daemon {
    pub session: Arc<Mutex<Session>>,
    pub events: broadcast::Sender<Event>,
    pub authorizer: super::quick::Authorizer,
    pub prompts: super::prompts::Prompts,
}

impl Default for Daemon {
    fn default() -> Self {
        Self::new(crate::paths::data_dir())
    }
}

#[derive(Deserialize)]
struct UnlockParams {
    password: String,
}

#[derive(Deserialize)]
struct AddAccountParams {
    server_url: String,
    email: String,
    password: String,
    secret_key: String,
    #[serde(default)]
    fingerprint: Option<String>,
    #[serde(default = "default_device_name")]
    device_name: String,
}

fn default_device_name() -> String {
    std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_owned()).unwrap_or_else(|_| "desktop".into())
}

fn params<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T, MethodError> {
    serde_json::from_value(v.clone()).map_err(|e| MethodError::new(codes::INVALID_PARAMS, e.to_string()))
}

fn account_error(e: AccountError) -> MethodError {
    match e {
        AccountError::BadCredentials | AccountError::SecretKeyFormat(_) => {
            MethodError::new(codes::UNLOCK_FAILED, e.to_string())
        }
        other => MethodError::new(codes::INTERNAL, other.to_string()),
    }
}

impl Daemon {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            session: Arc::new(Mutex::new(Session {
                data_dir,
                accounts: HashMap::new(),
                last_activity: Instant::now(),
                auto_lock: super::autolock::DEFAULT_AUTO_LOCK,
                screen_lock_integration: false,
                clipboard_clear: super::clipboard::DEFAULT_CLEAR_AFTER,
                cli_approvals: HashMap::new(),
                lan: super::lan::LanStatus { enabled: true, ..Default::default() },
                lan_port: omapasswd_core::lan::PORT,
                quick_enabled: false,
                quick: None,
                quick_ttl: super::quick::QUICK_TTL,
                failed_unlocks: 0,
                retry_after: None,
            })),
            events: broadcast::channel(256).0,
            authorizer: super::quick::Authorizer::Polkit,
            prompts: super::prompts::Prompts::default(),
        }
    }

    /// Despacha um método de uma conexão, com a aprovação do terminal quando
    /// o papel é o CLI.
    pub async fn call_from(&self, role: Role, peer_pid: Option<i32>, method: &str, p: &Value) -> MethodResult {
        if role == Role::Cli && super::terminal::NEEDS_APPROVAL.contains(&method) {
            self.approve_terminal(peer_pid).await?;
        }
        self.call(role, method, p).await
    }

    async fn approve_terminal(&self, pid: Option<i32>) -> Result<(), MethodError> {
        use super::terminal;
        let id = pid.and_then(terminal::terminal_of);
        {
            let mut s = self.session.lock().await;
            if s.locked() {
                return Err(MethodError::new(codes::LOCKED, "cofre travado"));
            }
            if let Some(id) = &id
                && let Some(last) = s.cli_approvals.get_mut(id)
                && terminal::still_valid(*last, Instant::now())
            {
                *last = Instant::now();
                return Ok(());
            }
        }
        let terminal =
            id.as_ref().map(|t| terminal::leader_name(t.sid)).unwrap_or_else(|| "processo sem terminal".into());
        let answer = self
            .ask("cli.approve", json!({ "terminal": terminal, "tty": id.as_ref().map(|t| t.tty) }))
            .await
            .map_err(|e| MethodError::new(codes::DENIED, e.to_string()))?;
        if !super::prompts::approved(&answer) {
            return Err(MethodError::new(codes::DENIED, "acesso do terminal negado"));
        }
        if let Some(id) = id {
            self.session.lock().await.cli_approvals.insert(id, Instant::now());
        }
        Ok(())
    }

    /// Despacha um método já autorizado para o papel.
    pub async fn call(&self, role: Role, method: &str, p: &Value) -> MethodResult {
        if !matches!(method, "status" | "ping") {
            self.session.lock().await.last_activity = Instant::now();
        }
        match method {
            "ping" => Ok(json!("pong")),
            "status" => {
                let s = self.session.lock().await;
                Ok(json!({
                    "locked": s.locked(),
                    "role": role,
                    "version": env!("CARGO_PKG_VERSION"),
                    "accounts": accounts::load_all(&s.data_dir).len(),
                    "swap_on_disk": super::harden::swap_on_disk(),
                    "screen_lock_integration": s.screen_lock_integration,
                }))
            }
            "lock" => match p.get("account_id").and_then(Value::as_str) {
                // Trava só uma conta; as outras seguem destravadas.
                Some(id) => {
                    let mut s = self.session.lock().await;
                    s.accounts.remove(id);
                    let all = s.locked();
                    drop(s);
                    let _ = self
                        .events
                        .send(Event { method: "account_locked".into(), params: json!({ "account_id": id }) });
                    if all {
                        self.lock("pedido").await;
                    }
                    Ok(json!({ "locked": all }))
                }
                None => {
                    self.lock("pedido").await;
                    Ok(json!({ "locked": true }))
                }
            },
            "unlock" => self.unlock(params::<UnlockParams>(p)?.password).await,
            "accounts" => {
                let s = self.session.lock().await;
                let list: Vec<Value> = accounts::load_all(&s.data_dir)
                    .into_iter()
                    .map(|d| {
                        json!({
                            "account_id": d.account_id,
                            "email": d.email,
                            "server_url": d.server_url,
                            "unlocked": s.accounts.contains_key(&d.account_id),
                        })
                    })
                    .collect();
                Ok(Value::Array(list))
            }
            "account.add" => self.add_account(params(p)?).await,
            "vaults" | "list" | "search" | "get" | "read" | "resolve" | "totp" | "create" | "edit" | "delete" => {
                use super::vaultapi as api;
                let mut s = self.session.lock().await;
                if s.locked() {
                    return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                }
                match method {
                    "vaults" => api::vaults(&s, p),
                    "list" => api::list(&s, p),
                    "search" => api::search_items(&s, p),
                    "get" => api::get(&s, p),
                    "read" | "resolve" => api::read(&s, p),
                    "totp" => api::totp(&s, p),
                    "create" => api::create(&mut s, p),
                    "edit" => api::edit(&mut s, p),
                    _ => api::delete(&mut s, p),
                }
            }
            "generate" => super::vaultapi::generate(p),
            "unlock.quick" => self.unlock_quick().await,
            "unlock.prompt" => {
                // Pede à GUI que destrave (ela chama `unlock` e responde ao pedido).
                if !self.session.lock().await.locked() {
                    return Ok(json!({ "locked": false }));
                }
                let answer = self
                    .ask("unlock", json!({ "requested_by": role }))
                    .await
                    .map_err(|e| MethodError::new(codes::DENIED, e.to_string()))?;
                if self.session.lock().await.locked() || !super::prompts::approved(&answer) {
                    return Err(MethodError::new(codes::LOCKED, "cofre continua travado"));
                }
                Ok(json!({ "locked": false }))
            }
            "lan.compare" => {
                let addr: std::net::SocketAddr = p
                    .get("addr")
                    .and_then(Value::as_str)
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| MethodError::new(codes::INVALID_PARAMS, "addr deve ser IP:porta"))?;
                let n = super::lan::compare_with(self, addr).await.map_err(|e| MethodError::new(codes::INTERNAL, e))?;
                Ok(json!({ "compared": n }))
            }
            "lan.set" => {
                let enabled = p.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                self.session.lock().await.lan.enabled = enabled;
                Ok(json!({ "enabled": enabled }))
            }
            "integrity" => {
                let s = self.session.lock().await;
                let list: Vec<Value> =
                    s.accounts.values().map(|a| super::lan::integrity(a, &s.lan, s.lan_port)).collect();
                Ok(Value::Array(list))
            }
            "prompt.get" => {
                let id = p.get("id").and_then(Value::as_str).unwrap_or_default();
                let prompt = self
                    .prompts
                    .get(id)
                    .await
                    .ok_or_else(|| MethodError::new(codes::NOT_FOUND, "pedido não existe mais"))?;
                Ok(json!({ "id": prompt.id, "kind": prompt.kind, "details": prompt.details }))
            }
            "prompt.pending" => {
                let list: Vec<Value> = self
                    .prompts
                    .pending()
                    .await
                    .into_iter()
                    .map(|p| json!({ "id": p.id, "kind": p.kind, "details": p.details }))
                    .collect();
                Ok(Value::Array(list))
            }
            "prompt.answer" => {
                let id = p.get("id").and_then(Value::as_str).unwrap_or_default();
                let answer = p.get("answer").cloned().unwrap_or(Value::Null);
                Ok(json!({ "delivered": self.prompts.answer(id, answer).await }))
            }
            "sync" => {
                let mut s = self.session.lock().await;
                if s.locked() {
                    return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                }
                let mut out = Vec::new();
                for (id, acc) in s.accounts.iter_mut() {
                    match acc.sync().await {
                        Ok(r) => out.push(json!({ "account_id": id, "pulled": r.pulled, "pushed": r.pushed, "conflicts": r.conflicts })),
                        Err(e) => out.push(json!({ "account_id": id, "error": e })),
                    }
                }
                let _ = self.events.send(Event { method: "synced".into(), params: json!(out) });
                drop(s);
                // Compara com os pares conhecidos sem segurar o sync de quem chamou.
                let daemon = self.clone();
                tokio::spawn(async move { super::lan::compare_after_sync(&daemon).await });
                Ok(Value::Array(out))
            }
            "copy" => {
                let vault = p.get("vault_id").and_then(Value::as_str).unwrap_or_default().to_owned();
                let item = p.get("item_id").and_then(Value::as_str).unwrap_or_default().to_owned();
                let field = p.get("field").and_then(Value::as_str).unwrap_or("password").to_owned();
                let (secret, clear_after) = {
                    let s = self.session.lock().await;
                    if s.locked() {
                        return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                    }
                    let acc = s
                        .accounts
                        .values()
                        .find(|a| a.store.vault_ids().contains(&vault))
                        .ok_or_else(|| MethodError::new(codes::NOT_FOUND, "cofre não encontrado"))?;
                    (zeroize::Zeroizing::new(acc.field(&vault, &item, &field)?), s.clipboard_clear)
                };
                super::clipboard::copy(&secret, clear_after)
                    .await
                    .map_err(|e| MethodError::new(codes::INTERNAL, e.to_string()))?;
                Ok(json!({ "copied": field, "clear_after_secs": clear_after.as_secs() }))
            }
            "quick.set" => {
                let enabled = p.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                let mut s = self.session.lock().await;
                s.quick_enabled = enabled;
                if !enabled {
                    s.quick = None;
                } else if !s.locked() {
                    let ttl = s.quick_ttl;
                    s.quick =
                        super::quick::QuickUnlock::new(s.accounts.values().map(|a| (&a.device, &a.unlocked)), ttl);
                }
                Ok(json!({ "enabled": enabled }))
            }
            other => Err(MethodError::new(codes::METHOD_NOT_FOUND, format!("método desconhecido: {other}"))),
        }
    }

    /// Pede algo ao usuário pela GUI (aberta ou iniciada para isso).
    pub async fn ask(&self, kind: &str, details: Value) -> Result<Value, super::prompts::PromptError> {
        let events = self.events.clone();
        self.prompts
            .ask(kind, details, move |p| {
                let _ = events.send(Event {
                    method: "prompt".into(),
                    params: json!({ "id": p.id, "kind": p.kind, "details": p.details }),
                });
            })
            .await
    }

    /// Trava a sessão: as chaves e os itens decifrados são descartados (e
    /// zerados, pelos tipos do núcleo) e os clientes são avisados.
    pub async fn lock(&self, reason: &str) {
        let mut s = self.session.lock().await;
        s.accounts.clear();
        s.cli_approvals.clear();
        let _ = self.events.send(Event { method: "locked".into(), params: json!({ "reason": reason }) });
    }

    async fn unlock(&self, password: String) -> MethodResult {
        let password = SecretString::from(password);
        let mut s = self.session.lock().await;
        if let Some(until) = s.retry_after
            && until > Instant::now()
        {
            let secs = (until - Instant::now()).as_secs().max(1);
            return Err(MethodError::new(codes::UNLOCK_FAILED, format!("muitas tentativas; aguarde {secs} s")));
        }
        let devices = accounts::load_all(&s.data_dir);
        if devices.is_empty() {
            return Err(MethodError::new(codes::NOT_FOUND, "nenhuma conta configurada neste dispositivo"));
        }
        let data_dir = s.data_dir.clone();
        // A mesma senha destrava todas as contas em que ela coincide; as
        // demais continuam travadas.
        let mut opened = Vec::new();
        for d in devices {
            if s.accounts.contains_key(&d.account_id) {
                opened.push(d.account_id.clone());
                continue;
            }
            let Ok(unlocked) = d.unlock(&password) else {
                continue;
            };
            let cache = Cache::open(&accounts::account_dir(&data_dir, &d.account_id).join("cache.db"))
                .map_err(|e| MethodError::new(codes::INTERNAL, e.to_string()))?;
            let mut device = d.clone();
            device.password_used_at = accounts::now_ms();
            let _ = accounts::save(&data_dir, &device);
            opened.push(d.account_id.clone());
            s.accounts.insert(d.account_id.clone(), OpenAccount::open(device, unlocked, cache));
        }
        if opened.is_empty() {
            s.failed_unlocks += 1;
            let delay = unlock_delay(s.failed_unlocks);
            s.retry_after = (!delay.is_zero()).then(|| Instant::now() + delay);
            return Err(MethodError::new(codes::UNLOCK_FAILED, AccountError::BadCredentials.to_string()));
        }
        s.failed_unlocks = 0;
        s.retry_after = None;
        s.last_activity = Instant::now();
        if s.quick_enabled {
            let ttl = s.quick_ttl;
            s.quick = super::quick::QuickUnlock::new(s.accounts.values().map(|a| (&a.device, &a.unlocked)), ttl);
        }
        let _ = self.events.send(Event { method: "unlocked".into(), params: json!({ "accounts": opened }) });
        Ok(json!({ "unlocked": opened }))
    }

    async fn unlock_quick(&self) -> MethodResult {
        {
            let s = self.session.lock().await;
            match &s.quick {
                None => {
                    return Err(MethodError::new(
                        codes::UNLOCK_FAILED,
                        "desbloqueio rápido indisponível: use a senha mestra",
                    ));
                }
                Some(q) if q.expired(Instant::now()) => {
                    return Err(MethodError::new(
                        codes::UNLOCK_FAILED,
                        "desbloqueio rápido expirou: use a senha mestra",
                    ));
                }
                Some(_) => {}
            }
        }
        // Fora do lock da sessão: a autenticação do sistema pode esperar o usuário.
        if !self.authorizer.authorize().await {
            return Err(MethodError::new(codes::DENIED, "autenticação do sistema negada"));
        }
        let mut s = self.session.lock().await;
        let opened = s.quick.as_ref().map(|q| q.open()).unwrap_or_default();
        let data_dir = s.data_dir.clone();
        let mut ids = Vec::new();
        for (device, unlocked) in opened {
            let cache = Cache::open(&accounts::account_dir(&data_dir, &device.account_id).join("cache.db"))
                .map_err(|e| MethodError::new(codes::INTERNAL, e.to_string()))?;
            ids.push(device.account_id.clone());
            s.accounts.insert(device.account_id.clone(), OpenAccount::open(device, unlocked, cache));
        }
        s.last_activity = Instant::now();
        let _ =
            self.events.send(Event { method: "unlocked".into(), params: json!({ "accounts": ids, "quick": true }) });
        Ok(json!({ "unlocked": ids }))
    }

    async fn add_account(&self, p: AddAccountParams) -> MethodResult {
        let data_dir = self.session.lock().await.data_dir.clone();
        let password = SecretString::from(p.password);
        let result = accounts::first_access(
            &data_dir,
            FirstAccess {
                server_url: &p.server_url,
                email: &p.email,
                password: &password,
                secret_key: &p.secret_key,
                confirmed_fingerprint: p.fingerprint.as_deref(),
                device_name: &p.device_name,
            },
        )
        .await;
        let (device, unlocked, _client) = match result {
            Ok(r) => r,
            Err(AccountError::NeedsConfirmation { fingerprint }) => {
                return Ok(json!({ "needs_confirmation": true, "fingerprint": fingerprint }));
            }
            Err(e) => return Err(account_error(e)),
        };
        let cache = Cache::open(&accounts::account_dir(&data_dir, &device.account_id).join("cache.db"))
            .map_err(|e| MethodError::new(codes::INTERNAL, e.to_string()))?;
        let account_id = device.account_id.clone();
        let mut s = self.session.lock().await;
        s.accounts.insert(account_id.clone(), OpenAccount::open(device, unlocked, cache));
        let _ = self.events.send(Event { method: "unlocked".into(), params: json!({ "accounts": [account_id] }) });
        Ok(json!({ "account_id": account_id }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlock_delay_grows_and_caps() {
        assert_eq!(unlock_delay(1), Duration::ZERO);
        assert_eq!(unlock_delay(2), Duration::ZERO);
        assert_eq!(unlock_delay(3), Duration::from_secs(1));
        assert_eq!(unlock_delay(4), Duration::from_secs(2));
        assert_eq!(unlock_delay(7), Duration::from_secs(16));
        assert_eq!(unlock_delay(20), Duration::from_secs(30));
    }
}
