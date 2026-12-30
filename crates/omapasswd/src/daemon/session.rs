//! Estado da sessão do daemon e o despacho dos métodos.

use std::collections::HashMap;
use std::os::fd::RawFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use omapasswd_core::crypto::account::UnlockedAccount;
use omapasswd_core::vault::cache::Cache;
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

pub use omapasswd_core::app::{OpenAccount, SyncFailure, unlock_delay};

impl From<omapasswd_core::app::Error> for MethodError {
    fn from(e: omapasswd_core::app::Error) -> Self {
        use omapasswd_core::app::Error;
        let code = match &e {
            Error::NotFound(_) => codes::NOT_FOUND,
            Error::Invalid(_) => codes::INVALID_PARAMS,
            Error::Unavailable(_) => codes::UNAVAILABLE,
            Error::ReadOnly(_) => codes::DENIED,
            Error::KeyChanged(_) => codes::KEY_CHANGED,
            Error::Sync(_) => codes::SYNC,
            Error::NeedsPassphrase(_) => codes::PASSPHRASE_REQUIRED,
            Error::WrongPassphrase(_) => codes::UNLOCK_FAILED,
            Error::Internal(_) => codes::INTERNAL,
        };
        Self::new(code, e.to_string())
    }
}

/// O estado compartilhado por todas as conexões.
pub struct Session {
    pub data_dir: PathBuf,
    /// Último desbloqueio completo (senha, chave FIDO2 ou autenticação do
    /// sistema), em ms: a verificação do usuário das passkeys vale por 5 minutos.
    pub full_unlock_at: i64,
    /// Última sincronização sem erro em todas as contas, em ms (0: nenhuma
    /// nesta execução). A GUI aberta depois dela mostra a hora certa.
    pub last_sync_at: i64,
    /// Assinaturas SSH aprovadas com "lembrar até travar".
    pub ssh_approvals: super::ssh_agent::Approvals,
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
    /// Configurações persistidas.
    pub settings: super::settings::Settings,
    /// Cargas de pareamento recebidas, à espera da senha mestra.
    pub pending_pairings: HashMap<String, omapasswd_core::crypto::pairing::PairingPayload>,
    /// Importações lidas e ainda não gravadas (com segredos: somem ao travar).
    pub imports: HashMap<String, super::import::Pending>,
    /// Quantas vezes o cofre travou: uma aprovação dada antes não vale depois.
    pub lock_epoch: u64,
    failed_unlocks: u32,
    retry_after: Option<Instant>,
}

impl Session {
    pub fn locked(&self) -> bool {
        self.accounts.is_empty()
    }

    /// Uma aprovação pedida em `epoch` ainda vale? Não, se o cofre travou desde
    /// então, mesmo que já esteja destravado de novo.
    pub fn still_granted(&self, epoch: u64) -> bool {
        !self.locked() && self.lock_epoch == epoch
    }
}

/// Ferramentas do sistema de que o daemon depende e que não estão no PATH.
/// A GUI mostra cada uma com o que deixa de funcionar.
pub fn missing_tools() -> Vec<&'static str> {
    const TOOLS: &[&str] = &["wl-copy", "hyprctl", "avahi-publish", "systemd-run", "pkcheck"];
    let path = std::env::var_os("PATH").unwrap_or_default();
    TOOLS.iter().copied().filter(|t| !std::env::split_paths(&path).any(|d| d.join(t).is_file())).collect()
}

/// A conta pedida em `account_id`, ou a única destravada.
pub(crate) fn pick_account<'a>(s: &'a Session, p: &Value) -> Result<&'a OpenAccount, MethodError> {
    if s.locked() {
        return Err(MethodError::new(codes::LOCKED, "cofre travado"));
    }
    match p.get("account_id").and_then(Value::as_str) {
        Some(id) => s.accounts.get(id).ok_or_else(|| MethodError::new(codes::NOT_FOUND, "conta não destravada")),
        None => s.accounts.values().next().ok_or_else(|| MethodError::new(codes::LOCKED, "cofre travado")),
    }
}

pub(crate) fn pick_account_mut<'a>(s: &'a mut Session, p: &Value) -> Result<&'a mut OpenAccount, MethodError> {
    let id = pick_account(s, p)?.device.account_id.clone();
    Ok(s.accounts.get_mut(&id).expect("conta existe"))
}

pub(crate) use omapasswd_core::app::kdf_for_new_accounts;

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
    /// Acorda o sync em segundo plano depois de uma alteração local.
    pub sync_kick: Arc<tokio::sync::Notify>,
    pub events: broadcast::Sender<Event>,
    pub authorizer: super::quick::Authorizer,
    pub prompts: super::prompts::Prompts,
    /// Conexões abertas da extensão (pelo native host).
    pub native_hosts: Arc<std::sync::atomic::AtomicUsize>,
    /// A extensão Chromium com o ID antigo se conectou desde que o daemon subiu.
    pub legacy_extension: Arc<std::sync::atomic::AtomicBool>,
    /// Chaves de segurança FIDO2 (libfido2; nos testes, um autenticador em software).
    pub authenticator: Arc<dyn omapasswd_core::crypto::fido::Authenticator>,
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
    #[serde(default)]
    server_url: String,
    #[serde(default)]
    email: String,
    password: String,
    #[serde(default)]
    secret_key: String,
    #[serde(default)]
    fingerprint: Option<String>,
    /// Carga recebida por `pair.join`: substitui servidor, e-mail e Secret Key.
    #[serde(default)]
    pairing: Option<String>,
    #[serde(default = "default_device_name")]
    device_name: String,
    /// PIN da chave de segurança, quando a conta exige o segundo fator
    /// (vazio para chaves com biometria).
    #[serde(default)]
    security_key_pin: Option<String>,
}

#[derive(Deserialize)]
struct RegisterParams {
    server_url: String,
    invite: String,
    email: String,
    password: String,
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
        AccountError::InviteRejected
        | AccountError::EmailTaken
        | AccountError::FingerprintMismatch
        | AccountError::WeakKdf(_) => MethodError::new(codes::DENIED, e.to_string()),
        AccountError::SecondFactorRequired => MethodError::new(codes::SECOND_FACTOR, e.to_string()),
        AccountError::SecurityKey(_) => MethodError::new(codes::SECURITY_KEY, e.to_string()),
        // Servidor no ar, mas mal configurado: o texto fixo já diz o que fazer.
        AccountError::Net(omapasswd_core::net::NetError::ServerMisconfigured) => {
            MethodError::new(codes::UNAVAILABLE, e.to_string())
        }
        AccountError::Net(_) | AccountError::Http(_) => {
            MethodError::new(codes::UNAVAILABLE, format!("servidor inacessível: {e}"))
        }
        other => MethodError::new(codes::INTERNAL, other.to_string()),
    }
}

/// De quanto em quanto tempo uma aprovação pendente confere se quem pediu saiu.
const HANG_UP_CHECK: Duration = Duration::from_millis(500);

/// O outro lado fechou a conexão de vez? Não lê nada dela, e fechar só a
/// escrita (`POLLRDHUP`) não conta: o cliente ainda espera a resposta.
fn hung_up(socket: RawFd) -> bool {
    let mut p = libc::pollfd { fd: socket, events: 0, revents: 0 };
    // SAFETY: um `pollfd` válido, e `poll` com prazo 0 não bloqueia.
    unsafe { libc::poll(&mut p, 1, 0) == 1 && p.revents & libc::POLLHUP != 0 }
}

impl Daemon {
    pub fn new(data_dir: PathBuf) -> Self {
        let settings = super::settings::Settings::load(&data_dir);
        let events = broadcast::channel(256).0;
        let prompts = super::prompts::Prompts::new(events.clone());
        prompts.set_background_app(&settings.background_app);
        Self {
            session: Arc::new(Mutex::new(Session {
                data_dir,
                accounts: HashMap::new(),
                last_activity: Instant::now(),
                auto_lock: settings.auto_lock(),
                screen_lock_integration: false,
                clipboard_clear: settings.clipboard_clear(),
                cli_approvals: HashMap::new(),
                lan: super::lan::LanStatus { enabled: settings.lan_compare, ..Default::default() },
                lan_port: omapasswd_core::lan::PORT,
                quick_enabled: settings.quick_unlock,
                settings,
                pending_pairings: HashMap::new(),
                imports: HashMap::new(),
                quick: None,
                quick_ttl: super::quick::QUICK_TTL,
                lock_epoch: 0,
                failed_unlocks: 0,
                full_unlock_at: 0,
                last_sync_at: 0,
                ssh_approvals: Default::default(),
                retry_after: None,
            })),
            prompts,
            events,
            authorizer: super::quick::Authorizer::Polkit,
            native_hosts: Arc::default(),
            legacy_extension: Arc::default(),
            authenticator: Arc::new(super::libfido2::Libfido2::default()),
            sync_kick: Arc::new(tokio::sync::Notify::new()),
        }
    }

    /// Usa outro autenticador FIDO2 (testes).
    pub fn with_authenticator(mut self, a: Arc<dyn omapasswd_core::crypto::fido::Authenticator>) -> Self {
        self.authenticator = a;
        self
    }

    /// Despacha um método de uma conexão, com a aprovação do terminal quando
    /// o papel é o CLI. `socket` é o da conexão, para notar que ela fechou.
    pub async fn call_from(
        &self,
        role: Role,
        peer_pid: Option<i32>,
        socket: RawFd,
        method: &str,
        p: &Value,
    ) -> MethodResult {
        if role == Role::Cli && super::terminal::NEEDS_APPROVAL.contains(&method) {
            self.approve_terminal(peer_pid, socket).await?;
        }
        self.call(role, method, p).await
    }

    async fn approve_terminal(&self, pid: Option<i32>, socket: RawFd) -> Result<(), MethodError> {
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
        let details = json!({ "terminal": terminal, "tty": id.as_ref().map(|t| t.tty) });
        let (answer, epoch) = self
            .ask("cli.approve", details, id.clone().map(super::prompts::Group::Terminal), socket)
            .await
            .map_err(|e| MethodError::new(codes::DENIED, e.to_string()))?;
        if !super::prompts::approved(&answer) {
            return Err(MethodError::new(codes::DENIED, "acesso do terminal negado"));
        }
        let mut s = self.session.lock().await;
        if !s.still_granted(epoch) {
            return Err(MethodError::new(codes::LOCKED, "o cofre travou antes da aprovação"));
        }
        if let Some(id) = id {
            s.cli_approvals.insert(id, Instant::now());
        }
        Ok(())
    }

    /// Despacha um método já autorizado para o papel.
    pub async fn call(&self, role: Role, method: &str, p: &Value) -> MethodResult {
        let r = self.call_inner(role, method, p).await;
        if r.is_ok() && super::syncloop::CHANGES.contains(&method) {
            self.sync_kick.notify_one();
            // As outras janelas mudam já, sem esperar o servidor. Destravar tem
            // o aviso dele.
            if !method.starts_with("unlock") {
                let _ = self.events.send(Event { method: "vaults_changed".into(), params: json!(null) });
            }
        }
        r
    }

    async fn call_inner(&self, role: Role, method: &str, p: &Value) -> MethodResult {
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
                    "extension_connected": self.native_hosts.load(std::sync::atomic::Ordering::SeqCst) > 0,
                    // A cópia carregada à mão, com o ID antigo, ainda em uso.
                    "legacy_extension": self.legacy_extension.load(std::sync::atomic::Ordering::SeqCst),
                    "missing_tools": missing_tools(),
                    "wayland": std::env::var_os("WAYLAND_DISPLAY").is_some(),
                    // Promoções em cofres órfãos, em destaque até serem dispensadas.
                    "promotions": s.accounts.values().flat_map(super::sharing::active_promotions).collect::<Vec<_>>(),
                    // Chave de segurança: botão na tela de desbloqueio e avisos.
                    "security_key": super::security_keys::status(self, &s.data_dir),
                    // Desbloqueio pelo login do sistema: só depois de uma senha mestra
                    // nesta execução do daemon, e enquanto não expira.
                    "quick_unlock": s.quick.as_ref().is_some_and(|q| !q.expired(Instant::now())),
                    "last_sync_at": s.last_sync_at,
                    // Digital pronta no polkit: a tela oferece "Destravar com a digital".
                    "fingerprint": super::quick::fingerprint_ready(),
                    "quick_unlock_enabled": s.quick_enabled,
                    // O app do segundo plano, já sabendo se o novo está instalado.
                    "background_app": crate::background::resolve(&s.settings.background_app),
                    // Relógio desviado do servidor: os códigos 2FA podem falhar.
                    "clock_skew": s.accounts.values().filter_map(|a| a.clock_skew)
                        .filter(|k| omapasswd_core::vault::totp::skew_matters(*k))
                        .max_by_key(|k| k.abs()),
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
            "account.register" => self.register(params(p)?).await,
            "account.kit" => {
                // O Kit mostra a Secret Key: pede a senha mestra de novo, mesmo destravado.
                let password = SecretString::from(params::<UnlockParams>(p)?.password);
                let s = self.session.lock().await;
                let devices = accounts::load_all(&s.data_dir);
                let wanted = p.get("account_id").and_then(Value::as_str);
                let device = devices
                    .iter()
                    .find(|d| wanted.is_none_or(|w| w == d.account_id))
                    .ok_or_else(|| MethodError::new(codes::NOT_FOUND, "conta não encontrada"))?;
                omapasswd_core::app::devices::Kit::with_password(device, &password).map_err(account_error)?;
                super::devices::kit(device)
            }
            "account.compromised" => {
                let params = super::compromised::parse(p)?;
                let mut s = self.session.lock().await;
                if s.locked() {
                    return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                }
                let id = match params.account_id.clone() {
                    Some(id) => id,
                    None => pick_account(&s, p)?.device.account_id.clone(),
                };
                let data_dir = s.data_dir.clone();
                let acc = s
                    .accounts
                    .get_mut(&id)
                    .ok_or_else(|| MethodError::new(codes::NOT_FOUND, "conta não destravada"))?;
                // Como para ver o Kit: a senha mestra atual de novo, mesmo destravado.
                acc.device.unlock(&SecretString::from(params.password)).map_err(account_error)?;
                let r = super::compromised::run(
                    &data_dir,
                    acc,
                    &SecretString::from(params.new_password),
                    kdf_for_new_accounts(),
                )
                .await;
                // O desbloqueio rápido guardava as chaves antigas.
                s.quick = None;
                drop(s);
                let _ = self.events.send(Event { method: "vaults_changed".into(), params: json!(null) });
                r
            }
            "pair.start" | "devices" | "device.revoke" => {
                let (ctx, heads) = {
                    let s = self.session.lock().await;
                    let acc = pick_account(&s, p)?;
                    (acc.ctx()?, omapasswd_core::vault::fork::local_heads(acc.store.cache()))
                };
                match method {
                    "pair.start" => super::devices::pair_start(&ctx, heads, self.events.clone()).await,
                    "devices" => super::devices::list(&ctx).await,
                    _ => {
                        let id = p.get("device_id").and_then(Value::as_str).unwrap_or_default();
                        let lost = p.get("lost_or_stolen").and_then(Value::as_bool).unwrap_or(false);
                        super::devices::revoke(&ctx, id, lost).await
                    }
                }
            }
            "pair.join" => {
                let qr = p.get("qr").and_then(Value::as_str).unwrap_or_default();
                let payload = super::devices::pair_join(qr).await?;
                let id = omapasswd_core::crypto::account::new_id()
                    .map_err(|e| MethodError::new(codes::INTERNAL, e.to_string()))?;
                let out = json!({ "pairing": id, "email": payload.email, "server_url": payload.server_url });
                self.session.lock().await.pending_pairings.insert(id, payload);
                Ok(out)
            }
            "qr.encode" => {
                let text = p.get("text").and_then(Value::as_str).unwrap_or_default();
                let svg =
                    super::qr::encode_svg(text).map_err(|e| MethodError::new(codes::INVALID_PARAMS, e.to_string()))?;
                Ok(json!({ "svg": svg }))
            }
            "qr.scan" => {
                use super::qr;
                let r = match p.get("source").and_then(Value::as_str).unwrap_or("screen") {
                    "camera" => qr::scan_camera(Duration::from_secs(20)).await,
                    "file" => {
                        qr::decode_file(std::path::Path::new(p.get("path").and_then(Value::as_str).unwrap_or_default()))
                    }
                    _ => qr::scan_screen().await,
                };
                r.map(|text| json!({ "text": text })).map_err(|e| MethodError::new(codes::NOT_FOUND, e.to_string()))
            }
            "totp.parse" => super::vaultapi::describe_totp(p.get("text").and_then(Value::as_str).unwrap_or_default()),
            "totp.scan" => {
                // QR de um site que mostra o 2FA: a região da tela ou uma imagem.
                use super::qr;
                let r = match p.get("source").and_then(Value::as_str).unwrap_or("screen") {
                    "file" => {
                        qr::decode_file(std::path::Path::new(p.get("path").and_then(Value::as_str).unwrap_or_default()))
                    }
                    _ => qr::scan_screen().await,
                };
                let text = r.map_err(|e| MethodError::new(codes::NOT_FOUND, e.to_string()))?;
                if !text.starts_with("otpauth://") {
                    return Err(MethodError::new(codes::INVALID_PARAMS, "este QR code não é de um código 2FA"));
                }
                let mut out = super::vaultapi::describe_totp(&text)?;
                out["text"] = json!(text);
                Ok(out)
            }
            "settings" => Ok(serde_json::to_value(&self.session.lock().await.settings).expect("serializa")),
            "settings.set" => {
                let new: super::settings::Settings = params(p)?;
                new.validate().map_err(|e| MethodError::new(codes::INVALID_PARAMS, e))?;
                let mut s = self.session.lock().await;
                new.save(&s.data_dir).map_err(|e| MethodError::new(codes::INTERNAL, e.to_string()))?;
                s.auto_lock = new.auto_lock();
                s.clipboard_clear = new.clipboard_clear();
                s.lan.enabled = new.lan_compare;
                if new.quick_unlock != s.quick_enabled {
                    s.quick_enabled = new.quick_unlock;
                    s.quick = None;
                    if new.quick_unlock && !s.locked() {
                        let ttl = s.quick_ttl;
                        s.quick =
                            super::quick::QuickUnlock::new(s.accounts.values().map(|a| (&a.device, &a.unlocked)), ttl);
                    }
                }
                s.settings = new.clone();
                self.prompts.set_background_app(&new.background_app);
                let _ = self.events.send(Event { method: "settings_changed".into(), params: json!(null) });
                Ok(serde_json::to_value(new).expect("serializa"))
            }
            "vault.create"
            | "vault.rename"
            | "vault.members"
            | "vault.share"
            | "vault.set_permission"
            | "vault.remove_member"
            | "shares.pending"
            | "shares.accept"
            | "promotion.dismiss"
            | "account.fingerprint" => {
                use super::sharing as sh;
                let mut s = self.session.lock().await;
                let r = match method {
                    "account.fingerprint" => return sh::own_fingerprint(pick_account(&s, p)?),
                    "vault.create" => sh::create(pick_account_mut(&mut s, p)?, p).await,
                    "shares.pending" => sh::pending(pick_account_mut(&mut s, p)?).await,
                    "shares.accept" => sh::accept(pick_account_mut(&mut s, p)?, p).await,
                    _ => {
                        if s.locked() {
                            return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                        }
                        let wanted = p.get("vault").and_then(Value::as_str).unwrap_or_default().to_owned();
                        let (acc, vault_id) = super::vaultapi::find_vault_mut(&mut s, p, &wanted)?;
                        match method {
                            "vault.rename" => sh::rename(acc, &vault_id, p).await,
                            "vault.members" => sh::members(acc, &vault_id).await,
                            "vault.share" => sh::share(acc, &vault_id, p).await,
                            "vault.set_permission" => sh::set_permission(acc, &vault_id, p).await,
                            "vault.remove_member" => sh::remove_member(acc, &vault_id, p).await,
                            _ => {
                                let seq = p.get("seq").and_then(Value::as_u64).unwrap_or_default();
                                sh::dismiss_promotion(acc, &vault_id, seq)
                            }
                        }
                    }
                };
                if r.is_ok() && method != "vault.members" && method != "shares.pending" {
                    let _ = self.events.send(Event { method: "vaults_changed".into(), params: json!(null) });
                }
                r
            }
            "vaults" | "list" | "search" | "get" | "read" | "resolve" | "totp" | "create" | "edit" | "delete"
            | "item.save" | "history" | "history.restore" | "trash" | "trash.restore" | "recovery_code.mark" => {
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
                    "item.save" => api::save_item(&mut s, p),
                    "history" => api::history(&s, p),
                    "history.restore" => api::history_restore(&mut s, p),
                    "trash" => api::trash(&s, p),
                    "trash.restore" => api::trash_restore(&mut s, p),
                    "recovery_code.mark" => api::mark_recovery_code(&mut s, p),
                    _ => api::delete(&mut s, p),
                }
            }
            "generate" => super::vaultapi::generate(p),
            "strength" => super::watchtower::estimate(p),
            "passkey.create" | "passkey.list" | "passkey.get" => {
                let mut s = self.session.lock().await;
                match method {
                    "passkey.create" => super::passkeys::create(&mut s, p),
                    "passkey.list" => super::passkeys::list(&s, p),
                    _ => super::passkeys::get(&s, p),
                }
            }
            "reverify" => {
                // A autenticação do sistema (senha do usuário ou digital) renova a
                // verificação do usuário das passkeys. Fora do lock: espera o usuário.
                if self.session.lock().await.locked() {
                    return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                }
                if !self.authorizer.authorize().await {
                    return Err(MethodError::new(codes::DENIED, "verificação negada"));
                }
                self.session.lock().await.full_unlock_at = accounts::now_ms();
                Ok(json!({ "verified": true }))
            }
            "suggest" | "fill" | "check_login" | "save_targets" | "save_login" | "update_login" => {
                use super::extension as ext;
                let mut s = self.session.lock().await;
                match method {
                    "suggest" => ext::suggest(&s, p),
                    "fill" => ext::fill(&s, p),
                    "check_login" => ext::check_login(&s, p),
                    "save_targets" => ext::save_targets(&s),
                    "save_login" => ext::save_login(&mut s, p),
                    _ => ext::update_login(&mut s, p),
                }
            }
            "ssh.generate" => super::ssh_keys::generate(self, p).await,
            "ssh.import" => super::ssh_keys::import(self, p).await,
            "attachment.add" | "attachment.save" | "attachment.remove" => {
                let mut s = self.session.lock().await;
                if s.locked() {
                    return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                }
                let r = match method {
                    "attachment.add" => super::attachments::add(&mut s, p),
                    "attachment.save" => return super::attachments::save(&s, p),
                    _ => super::attachments::remove(&mut s, p),
                };
                drop(s);
                if r.is_ok() {
                    let _ = self.events.send(Event { method: "vaults_changed".into(), params: json!(null) });
                }
                r
            }
            "import.preview" => super::import::preview(&mut *self.session.lock().await, p),
            "import.commit" => {
                let r = super::import::commit(&mut *self.session.lock().await, p);
                if r.is_ok() {
                    let _ = self.events.send(Event { method: "vaults_changed".into(), params: json!(null) });
                }
                r
            }
            "import.cancel" => super::import::cancel(&mut *self.session.lock().await, p),
            "export.backup" => super::backups::export_backup(&*self.session.lock().await, p),
            "export.json" => super::backups::export_json(&*self.session.lock().await, p),
            "backup.inspect" => super::backups::inspect(p),
            "backup.restore" => super::backups::restore(self, p).await,
            "backups.status" => super::backups::status(&*self.session.lock().await),
            "backups.run" => {
                let r = super::backups::run_now(&*self.session.lock().await);
                if r.is_ok() {
                    let _ = self.events.send(Event { method: "backups_changed".into(), params: json!(null) });
                }
                r
            }
            "backups.verify" => super::backups::verify(&*self.session.lock().await),
            "watchtower" => super::watchtower::report(&*self.session.lock().await),
            "watchtower.check" => {
                super::watchtower::check(self, p.get("force").and_then(Value::as_bool).unwrap_or(false)).await
            }
            "watchtower.password" => super::watchtower::check_password(self, p).await,
            "watchtower.ignore" => super::watchtower::ignore(&mut *self.session.lock().await, p),
            "wifi.status" => super::wifi::status(self).await,
            "wifi.backup" => super::wifi::backup(self, p).await,
            "wifi.restore" => super::wifi::restore(self, p).await,
            "wifi.qr" => super::wifi::qr(self, p).await,
            "unlock.quick" => self.unlock_quick().await,
            "unlock.fido2" => {
                let pin = p.get("pin").and_then(Value::as_str).map(str::to_owned);
                super::security_keys::unlock(self, pin).await
            }
            "security_keys" => super::security_keys::list(self, p).await,
            "security_keys.add" => super::security_keys::add(self, p).await,
            "security_keys.remove" => super::security_keys::remove(self, p).await,
            "security_keys.require" => super::security_keys::require(self, p).await,
            "unlock.prompt" => {
                // Abre o painel e espera: ele chama `unlock` e o pedido se resolve.
                let requested_by = json!(role);
                let answer = self
                    .ask_unlock(requested_by.as_str().unwrap_or_default())
                    .await
                    .map_err(|e| MethodError::new(codes::DENIED, e.to_string()))?;
                if self.session.lock().await.locked() || !super::prompts::approved(&answer) {
                    return Err(MethodError::new(codes::LOCKED, "cofre continua travado"));
                }
                Ok(json!({ "locked": false }))
            }
            "unlock.show" => {
                // Como `unlock.prompt`, mas sem esperar: a conexão da bandeja
                // continua recebendo eventos com o painel aberto.
                let s = self.session.lock().await;
                if !s.locked() {
                    return Ok(json!({ "locked": false }));
                }
                self.prompts.request_unlock("gui").map_err(|e| MethodError::new(codes::UNAVAILABLE, e.to_string()))?;
                Ok(json!({ "shown": true }))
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
                let prompt =
                    self.prompts.get(id).ok_or_else(|| MethodError::new(codes::NOT_FOUND, "pedido não existe mais"))?;
                Ok(json!({ "id": prompt.id, "kind": prompt.kind, "details": prompt.details }))
            }
            "prompt.answer" => {
                let id = p.get("id").and_then(Value::as_str).unwrap_or_default();
                let answer = p.get("answer").cloned().unwrap_or(Value::Null);
                Ok(json!({ "delivered": self.prompts.answer(id, answer) }))
            }
            "sync" => {
                let s = self.session.lock().await;
                if s.locked() {
                    return Err(MethodError::new(codes::LOCKED, "cofre travado"));
                }
                drop(s);
                self.sync_all().await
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

    /// Sincroniza todas as contas destravadas (método `sync` e sync em
    /// segundo plano) e avisa a GUI.
    pub async fn sync_all(&self) -> MethodResult {
        let mut s = self.session.lock().await;
        let mut out = Vec::new();
        for (id, acc) in s.accounts.iter_mut() {
            match acc.sync().await {
                Ok(r) => out.push(
                    json!({ "account_id": id, "pulled": r.pulled, "pushed": r.pushed, "conflicts": r.conflicts }),
                ),
                Err(e) => out.push(json!({
                    "account_id": id, "error": e.message, "offline": e.offline, "outdated": e.outdated,
                })),
            }
        }
        if !out.is_empty() && out.iter().all(|r| r.get("error").is_none()) {
            s.last_sync_at = accounts::now_ms();
        }
        super::security_keys::after_sync(&mut s);
        let _ = self.events.send(Event { method: "synced".into(), params: json!(out) });
        drop(s);
        // Compara com os pares conhecidos sem segurar o sync de quem chamou.
        let daemon = self.clone();
        tokio::spawn(async move { super::lan::compare_after_sync(&daemon).await });
        Ok(Value::Array(out))
    }

    /// Pede uma aprovação pelo painel e espera a vez e a resposta. Com ela vem a
    /// `lock_epoch` do pedido, para conferir com `still_granted` antes do uso.
    /// Desiste se quem pediu fechar `socket`.
    pub async fn ask(
        &self,
        kind: &str,
        details: Value,
        group: Option<super::prompts::Group>,
        socket: RawFd,
    ) -> Result<(Value, u64), super::prompts::PromptError> {
        use super::prompts::{PromptError, deny};
        let (mut waiting, epoch) = {
            // Com a sessão presa, a trava não passa entre a conferência e o pedido.
            let s = self.session.lock().await;
            if s.locked() {
                return Ok((deny(), s.lock_epoch));
            }
            (self.prompts.request_approval(kind, details, group)?, s.lock_epoch)
        };
        let mut check = tokio::time::interval(HANG_UP_CHECK);
        loop {
            tokio::select! {
                reply = &mut waiting.reply => return reply.unwrap_or(Err(PromptError::Gone)).map(|a| (a, epoch)),
                _ = check.tick() => if hung_up(socket) { return Err(PromptError::Gone) },
            }
        }
    }

    /// Pede para destravar pelo painel e espera. Volta aprovado na hora se o
    /// cofre já está destravado.
    pub async fn ask_unlock(&self, requested_by: &str) -> Result<Value, super::prompts::PromptError> {
        let answer = {
            // Com a sessão presa, um desbloqueio não passa entre a conferência e o pedido.
            let s = self.session.lock().await;
            if !s.locked() {
                return Ok(json!({ "approved": true }));
            }
            self.prompts.request_unlock(requested_by)?
        };
        answer.await.map_err(|_| super::prompts::PromptError::Timeout)
    }

    /// Trava a sessão: as chaves e os itens decifrados são descartados (e
    /// zerados, pelos tipos do núcleo) e os clientes são avisados.
    pub async fn lock(&self, reason: &str) {
        let mut s = self.session.lock().await;
        s.accounts.clear();
        s.imports.clear();
        s.cli_approvals.clear();
        s.ssh_approvals.clear();
        s.lock_epoch += 1;
        self.prompts.cancel_approvals();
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
            let account =
                match omapasswd_core::app::unlock_with_password(&data_dir, &accounts::PlainSealer, &d, &password) {
                    Ok(a) => a,
                    Err(AccountError::Invalid(e)) => return Err(MethodError::new(codes::INTERNAL, e)),
                    Err(_) => continue,
                };
            opened.push(d.account_id.clone());
            s.accounts.insert(d.account_id.clone(), account);
        }
        if opened.is_empty() {
            s.failed_unlocks += 1;
            let delay = unlock_delay(s.failed_unlocks);
            s.retry_after = (!delay.is_zero()).then(|| Instant::now() + delay);
            return Err(MethodError::new(codes::UNLOCK_FAILED, AccountError::BadCredentials.to_string()));
        }
        self.finish_unlock(&mut s, opened)
    }

    /// Depois de destravar (senha ou chave de segurança): zera as tentativas,
    /// prepara o desbloqueio rápido e avisa os clientes.
    pub(crate) fn finish_unlock(&self, s: &mut Session, opened: Vec<String>) -> MethodResult {
        s.failed_unlocks = 0;
        s.retry_after = None;
        s.last_activity = Instant::now();
        s.full_unlock_at = accounts::now_ms();
        if s.quick_enabled {
            let ttl = s.quick_ttl;
            s.quick = super::quick::QuickUnlock::new(s.accounts.values().map(|a| (&a.device, &a.unlocked)), ttl);
        }
        let _ = self.events.send(Event { method: "unlocked".into(), params: json!({ "accounts": opened }) });
        self.prompts.unlocked();
        // Backup semanal que venceu com o cofre travado: roda agora.
        let daemon = self.clone();
        tokio::spawn(async move { super::backups::run_if_due(&daemon, accounts::now_ms()).await });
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
        s.full_unlock_at = accounts::now_ms();
        let _ =
            self.events.send(Event { method: "unlocked".into(), params: json!({ "accounts": ids, "quick": true }) });
        self.prompts.unlocked();
        Ok(json!({ "unlocked": ids }))
    }

    async fn add_account(&self, mut p: AddAccountParams) -> MethodResult {
        let data_dir = self.session.lock().await.data_dir.clone();
        if let Some(id) = &p.pairing {
            // A chave do servidor veio do dispositivo que já confia nele.
            let payload = self
                .session
                .lock()
                .await
                .pending_pairings
                .get(id)
                .cloned()
                .ok_or_else(|| MethodError::new(codes::NOT_FOUND, "pareamento expirado: leia o QR de novo"))?;
            p.fingerprint = Some(super::devices::payload_fingerprint(&payload)?);
            p.server_url = payload.server_url.clone();
            p.email = payload.email.clone();
            p.secret_key = payload.secret_key.clone();
        }
        let password = SecretString::from(p.password);
        let result = omapasswd_core::app::enroll::first_access(
            &data_dir,
            &accounts::PlainSealer,
            FirstAccess {
                server_url: &p.server_url,
                email: &p.email,
                password: &password,
                secret_key: &p.secret_key,
                confirmed_fingerprint: p.fingerprint.as_deref(),
                device_name: &p.device_name,
                device_kind: "desktop",
                second_factor: p
                    .security_key_pin
                    .clone()
                    .map(|pin| (self.authenticator.clone(), Some(pin).filter(|p| !p.is_empty()))),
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
        if let Some(id) = &p.pairing {
            self.session.lock().await.pending_pairings.remove(id);
        }
        let account_id = device.account_id.clone();
        self.open_new(&data_dir, device, unlocked).await?;
        Ok(json!({ "account_id": account_id }))
    }

    async fn register(&self, p: RegisterParams) -> MethodResult {
        let (data_dir, kdf) = {
            let s = self.session.lock().await;
            (s.data_dir.clone(), kdf_for_new_accounts())
        };
        let password = SecretString::from(p.password);
        let result = omapasswd_core::app::enroll::register(
            &data_dir,
            &accounts::PlainSealer,
            accounts::Register {
                server_url: &p.server_url,
                invite: &p.invite,
                email: &p.email,
                password: &password,
                confirmed_fingerprint: p.fingerprint.as_deref(),
                device_name: &p.device_name,
                device_kind: "desktop",
                kdf,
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
        // O Kit vai junto: a GUI o mostra e exige a confirmação de que foi guardado.
        let kit = super::devices::kit(&device)?;
        self.open_new(&data_dir, device, unlocked).await?;
        Ok(json!({ "account_id": kit["account_id"], "kit": kit }))
    }

    async fn open_new(
        &self,
        data_dir: &std::path::Path,
        device: DeviceFile,
        unlocked: UnlockedAccount,
    ) -> Result<(), MethodError> {
        let cache = Cache::open(&accounts::account_dir(data_dir, &device.account_id).join("cache.db"))
            .map_err(|e| MethodError::new(codes::INTERNAL, e.to_string()))?;
        let account_id = device.account_id.clone();
        let mut s = self.session.lock().await;
        s.accounts.insert(account_id.clone(), OpenAccount::open(device, unlocked, cache));
        s.last_activity = Instant::now();
        // Cadastro e primeiro acesso usam a senha mestra: desbloqueio completo.
        s.full_unlock_at = accounts::now_ms();
        let _ = self.events.send(Event { method: "unlocked".into(), params: json!({ "accounts": [account_id] }) });
        self.prompts.unlocked();
        Ok(())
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

#[cfg(test)]
mod approval_tests {
    use super::*;
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;

    #[test]
    fn only_a_closed_connection_counts_as_gone() {
        let (daemon, mut client) = UnixStream::pair().unwrap();
        assert!(!hung_up(daemon.as_raw_fd()));
        client.write_all(b"mais dados").unwrap();
        assert!(!hung_up(daemon.as_raw_fd()), "dados à espera");
        client.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(!hung_up(daemon.as_raw_fd()), "só a escrita fechada");
        drop(client);
        assert!(hung_up(daemon.as_raw_fd()));
    }
}
