//! O objeto `Client`: a conta deste aparelho, do lado do app.
//!
//! O celular tem uma conta por vez (D3). O `Client` entra nela (pareamento,
//! Kit ou convite), destrava com a senha ou com a KEK da biometria, guarda a
//! contagem de senhas erradas na pasta da conta e trava largando as chaves.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use omapasswd_core::app::enroll::{self, Committed, FirstAccess, Register};
use omapasswd_core::app::{
    self, AccountError, DeviceFile, OpenAccount, biometric, device, kdf_for_new_accounts, now_ms, unlock_delay,
};
use omapasswd_core::crypto::SymmetricKey;
use omapasswd_core::crypto::account::UnlockedAccount;
use omapasswd_core::crypto::pairing::PairingPayload;
use omapasswd_core::crypto::server_identity::SignedHead;
use omapasswd_core::vault::cache::Cache;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::error::FfiError;
use crate::store::{SecretStore, StoreSealer, SyncListener, SyncStatus};

/// Tipo deste dispositivo na lista da conta.
const DEVICE_KIND: &str = "mobile";
/// Senhas erradas seguidas e a hora da última, na pasta da conta.
const ATTEMPTS_FILE: &str = "unlock_attempts.json";

/// A conta deste aparelho, sem segredos.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AccountInfo {
    pub account_id: String,
    pub email: String,
    pub server_url: String,
    pub device_id: String,
    /// O servidor recusou este aparelho: o app oferece sair da conta.
    pub revoked: bool,
}

/// O que o QR do Emergency Kit traz.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct KitInfo {
    pub server_url: String,
    pub email: String,
    pub secret_key: String,
}

/// O que o QR de pareamento revelou. A Secret Key fica no `Client`: falta só
/// a senha mestra ([`Client::enter_paired`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairOffer {
    pub server_url: String,
    pub email: String,
    pub fingerprint: String,
}

/// Entrada com Secret Key (digitada ou lida do Kit).
#[derive(Debug, Clone, uniffi::Record)]
pub struct EnterRequest {
    pub server_url: String,
    pub email: String,
    pub secret_key: String,
    pub password: String,
    /// Impressão digital confirmada pelo usuário; `None` só sonda o servidor
    /// e devolve [`FfiError::NeedsConfirmation`].
    pub fingerprint: Option<String>,
    pub device_name: String,
}

/// Cadastro com convite.
#[derive(Debug, Clone, uniffi::Record)]
pub struct RegisterRequest {
    pub server_url: String,
    pub invite: String,
    pub email: String,
    pub password: String,
    pub fingerprint: Option<String>,
    pub device_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum EnterOutcome {
    /// Entrou, e o cofre está destravado.
    Done {
        account: AccountInfo,
        /// A pasta já era desta conta: o cache e os anexos foram mantidos, e o
        /// registro antigo deste aparelho pode ser revogado.
        reused_cache: bool,
        removed_accounts: Vec<String>,
    },
    /// Já há outra conta neste aparelho: chame [`Client::finish_enter`] com a
    /// resposta do usuário. Nada foi apagado ainda.
    ReplaceOther { current_email: Option<String> },
}

/// Biometria: ativada? Vale agora (senha usada há menos de 14 dias)?
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct BiometricStatus {
    pub enabled: bool,
    pub password_expired: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Attempts {
    failures: u32,
    last_failure_at: i64,
}

/// Uma entrada registrada no servidor, esperando a confirmação para trocar
/// de conta.
struct PendingEntry {
    device: DeviceFile,
    unlocked: UnlockedAccount,
    /// As cabeças do dispositivo que mostrou o QR, para comparar depois do
    /// primeiro sync.
    heads: Vec<SignedHead>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) open: Option<OpenAccount>,
    pending: Option<PendingEntry>,
    pairing: Option<PairingPayload>,
    pairing_heads: Vec<SignedHead>,
}

#[derive(uniffi::Object)]
pub struct Client {
    pub(crate) root: PathBuf,
    pub(crate) sealer: StoreSealer,
    pub(crate) listener: Arc<dyn SyncListener>,
    pub(crate) state: Mutex<State>,
    /// Hora do último sync completo nesta abertura do app.
    pub(crate) last_sync: std::sync::Mutex<Option<i64>>,
    pub(crate) kick: Arc<tokio::sync::Notify>,
    pub(crate) sync_task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    pub(crate) poll: std::sync::Mutex<std::time::Duration>,
}

fn secret(s: String) -> SecretString {
    SecretString::from(s)
}

fn attempts_path(root: &Path, account_id: &str) -> PathBuf {
    device::account_dir(root, account_id).join(ATTEMPTS_FILE)
}

fn read_attempts(root: &Path, account_id: &str) -> Attempts {
    std::fs::read(attempts_path(root, account_id))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write_attempts(root: &Path, account_id: &str, a: &Attempts) -> Result<(), FfiError> {
    let path = attempts_path(root, account_id);
    if a.failures == 0 {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(FfiError::internal(e)),
            _ => Ok(()),
        };
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(a).expect("serializa")).map_err(FfiError::internal)?;
    std::fs::rename(&tmp, &path).map_err(FfiError::internal)
}

/// Quanto falta para a próxima tentativa de senha. Um relógio que voltou para
/// antes da última falha conta como espera inteira.
fn remaining_wait(a: &Attempts, now: i64) -> u64 {
    let delay = unlock_delay(a.failures).as_millis() as i64;
    let elapsed = now - a.last_failure_at;
    if elapsed < 0 { delay as u64 } else { (delay - elapsed).max(0) as u64 }
}

impl Client {
    fn info(&self, d: &DeviceFile) -> AccountInfo {
        AccountInfo {
            account_id: d.account_id.clone(),
            email: d.email.clone(),
            server_url: d.server_url.clone(),
            device_id: d.device_id.clone(),
            revoked: self.revoked(&d.account_id),
        }
    }

    /// O cofre abriu: sync completo e o laço de sync.
    fn opened(self: &Arc<Self>, out: &EnterOutcome) {
        if matches!(out, EnterOutcome::Done { .. }) {
            self.start_sync_loop();
        }
    }

    fn account_id(&self) -> Result<String, FfiError> {
        enroll::account_folders(&self.root).into_iter().next().ok_or(FfiError::NoAccount)
    }

    pub(crate) fn device(&self) -> Result<DeviceFile, FfiError> {
        let id = self.account_id()?;
        device::load(&device::account_dir(&self.root, &id), &self.sealer).map_err(|_| FfiError::DeviceUnreadable)
    }

    /// Termina a entrada guardada: troca de pasta e abre o cofre.
    fn commit(&self, st: &mut State, replace_other: bool) -> Result<EnterOutcome, FfiError> {
        let Some(p) = st.pending.as_ref() else {
            return Err(FfiError::NotFound { detail: "nenhuma entrada em andamento".into() });
        };
        let id = p.device.account_id.clone();
        let others: Vec<String> = enroll::account_folders(&self.root).into_iter().filter(|o| *o != id).collect();
        if !others.is_empty() && !replace_other {
            let current_email = others
                .first()
                .and_then(|o| device::load(&device::account_dir(&self.root, o), &self.sealer).ok().map(|d| d.email));
            return Ok(EnterOutcome::ReplaceOther { current_email });
        }
        let Committed { reused_cache, removed_accounts } = enroll::commit_pending(&self.root, &id, replace_other)?;
        let p = st.pending.take().expect("conferido acima");
        let mut device = p.device;
        device.password_used_at = now_ms();
        device::save(&self.root, &self.sealer, &device)?;
        write_attempts(&self.root, &id, &Attempts::default())?;
        let cache = Cache::open(&device::account_dir(&self.root, &id).join("cache.db")).map_err(FfiError::internal)?;
        let account = self.info(&device);
        let open = OpenAccount::open(device, p.unlocked, cache);
        app::integrity::remember_pairing_heads(&open, &p.heads);
        st.open = Some(open);
        Ok(EnterOutcome::Done { account, reused_cache, removed_accounts })
    }

    /// Entrou no servidor (em `.pending`): guarda e tenta terminar.
    fn entered(&self, st: &mut State, device: DeviceFile, unlocked: UnlockedAccount) -> Result<EnterOutcome, FfiError> {
        st.open = None;
        let heads = std::mem::take(&mut st.pairing_heads);
        st.pending = Some(PendingEntry { device, unlocked, heads });
        self.commit(st, false)
    }

    fn pending_root(&self) -> Result<PathBuf, FfiError> {
        enroll::clean_pending(&self.root).map_err(FfiError::internal)?;
        let dir = enroll::pending_dir(&self.root);
        std::fs::create_dir_all(&dir).map_err(FfiError::internal)?;
        Ok(dir)
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Client {
    /// `accounts_root` é `filesDir/accounts`. Apaga o que sobrou de uma
    /// entrada interrompida.
    #[uniffi::constructor]
    pub fn new(
        accounts_root: String,
        store: Arc<dyn SecretStore>,
        listener: Arc<dyn SyncListener>,
    ) -> Result<Arc<Self>, FfiError> {
        let root = PathBuf::from(accounts_root);
        std::fs::create_dir_all(&root).map_err(FfiError::internal)?;
        enroll::clean_pending(&root).map_err(FfiError::internal)?;
        Ok(Arc::new(Self {
            root,
            sealer: StoreSealer(store),
            listener,
            state: Mutex::new(State::default()),
            last_sync: Default::default(),
            kick: Default::default(),
            sync_task: Default::default(),
            poll: std::sync::Mutex::new(crate::sync::POLL),
        }))
    }

    /// A conta deste aparelho, se houver. [`FfiError::DeviceUnreadable`]
    /// quando a pasta existe mas o `device.json` não abre.
    pub fn account(&self) -> Result<Option<AccountInfo>, FfiError> {
        match self.device() {
            Ok(d) => Ok(Some(self.info(&d))),
            Err(FfiError::NoAccount) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Impressão digital do servidor, para o usuário conferir antes de entrar.
    pub async fn probe_server(&self, server_url: String) -> Result<String, FfiError> {
        let (_, fingerprint) = omapasswd_core::net::first_contact(&server_url, now_ms())
            .await
            .map_err(|e| FfiError::Unavailable { detail: e.to_string() })?;
        Ok(fingerprint)
    }

    /// Lê o QR do Emergency Kit.
    pub fn read_kit_qr(&self, text: String) -> Result<KitInfo, FfiError> {
        let k = enroll::KitQr::parse(&text)?;
        Ok(KitInfo { server_url: k.server_url, email: k.email, secret_key: k.secret_key })
    }

    /// Troca o QR mostrado pelo desktop pela Secret Key e pela chave do
    /// servidor. A impressão digital já vem conferida pelo pareamento.
    pub async fn pair_join(&self, qr: String) -> Result<PairOffer, FfiError> {
        let payload = enroll::pair_join(&qr).await?;
        let fingerprint = enroll::payload_fingerprint(&payload)?;
        let offer = PairOffer { server_url: payload.server_url.clone(), email: payload.email.clone(), fingerprint };
        self.state.lock().await.pairing = Some(payload);
        Ok(offer)
    }

    /// Termina o pareamento com a senha mestra.
    pub async fn enter_paired(
        self: Arc<Self>,
        password: String,
        device_name: String,
    ) -> Result<EnterOutcome, FfiError> {
        let payload = {
            let mut st = self.state.lock().await;
            let payload =
                st.pairing.clone().ok_or_else(|| FfiError::NotFound { detail: "leia o QR de novo".into() })?;
            st.pairing_heads = payload.heads.clone();
            payload
        };
        let fingerprint = enroll::payload_fingerprint(&payload)?;
        let out = self
            .clone()
            .enter(EnterRequest {
                server_url: payload.server_url.clone(),
                email: payload.email.clone(),
                secret_key: payload.secret_key.clone(),
                password,
                fingerprint: Some(fingerprint),
                device_name,
            })
            .await;
        let mut st = self.state.lock().await;
        st.pairing_heads.clear();
        if !matches!(out, Err(FfiError::BadCredentials)) {
            st.pairing = None;
        }
        out
    }

    /// Entra com a Secret Key. A senha errada não registra dispositivo nem
    /// grava nada.
    pub async fn enter(self: Arc<Self>, req: EnterRequest) -> Result<EnterOutcome, FfiError> {
        let pending = self.pending_root()?;
        let password = secret(req.password);
        let result = enroll::first_access(
            &pending,
            &self.sealer,
            FirstAccess {
                server_url: &req.server_url,
                email: &req.email,
                password: &password,
                secret_key: &req.secret_key,
                confirmed_fingerprint: req.fingerprint.as_deref(),
                device_name: &req.device_name,
                device_kind: DEVICE_KIND,
                second_factor: None,
            },
        )
        .await;
        let (device, unlocked, _) = match result {
            Ok(r) => r,
            Err(e) => {
                let _ = enroll::clean_pending(&self.root);
                return Err(e.into());
            }
        };
        let mut st = self.state.lock().await;
        let out = self.entered(&mut st, device, unlocked)?;
        drop(st);
        self.opened(&out);
        Ok(out)
    }

    /// Cria a conta com um convite.
    pub async fn register(self: Arc<Self>, req: RegisterRequest) -> Result<EnterOutcome, FfiError> {
        let pending = self.pending_root()?;
        let password = secret(req.password);
        let result = enroll::register(
            &pending,
            &self.sealer,
            Register {
                server_url: &req.server_url,
                invite: &req.invite,
                email: &req.email,
                password: &password,
                confirmed_fingerprint: req.fingerprint.as_deref(),
                device_name: &req.device_name,
                device_kind: DEVICE_KIND,
                kdf: kdf_for_new_accounts(),
            },
        )
        .await;
        let (device, unlocked, _) = match result {
            Ok(r) => r,
            Err(e) => {
                let _ = enroll::clean_pending(&self.root);
                return Err(e.into());
            }
        };
        let mut st = self.state.lock().await;
        let out = self.entered(&mut st, device, unlocked)?;
        drop(st);
        self.opened(&out);
        Ok(out)
    }

    /// A resposta do usuário a [`EnterOutcome::ReplaceOther`]: com `true`, a
    /// outra conta é apagada; com `false`, a entrada é desfeita.
    pub async fn finish_enter(self: Arc<Self>, replace_other: bool) -> Result<EnterOutcome, FfiError> {
        let mut st = self.state.lock().await;
        if !replace_other {
            st.pending = None;
            enroll::clean_pending(&self.root).map_err(FfiError::internal)?;
            return Err(FfiError::Invalid { detail: "entrada cancelada".into() });
        }
        let out = self.commit(&mut st, true)?;
        drop(st);
        self.opened(&out);
        Ok(out)
    }

    /// Quanto falta (ms) para aceitar outra senha.
    pub fn unlock_wait_ms(&self) -> Result<u64, FfiError> {
        Ok(remaining_wait(&read_attempts(&self.root, &self.account_id()?), now_ms()))
    }

    /// Destrava com a senha mestra, sem rede. Senha errada conta uma falha,
    /// guardada na pasta da conta; o acerto zera a contagem.
    pub async fn unlock(self: Arc<Self>, password: String) -> Result<AccountInfo, FfiError> {
        let device = self.device()?;
        let id = device.account_id.clone();
        let mut attempts = read_attempts(&self.root, &id);
        let wait_ms = remaining_wait(&attempts, now_ms());
        if wait_ms > 0 {
            return Err(FfiError::TooSoon { wait_ms });
        }
        let (root, sealer, password) = (self.root.clone(), self.sealer.clone(), secret(password));
        let opened = tokio::task::spawn_blocking(move || app::unlock_with_password(&root, &sealer, &device, &password))
            .await
            .map_err(FfiError::internal)?;
        match opened {
            Ok(acc) => {
                write_attempts(&self.root, &id, &Attempts::default())?;
                let account = self.info(&acc.device);
                self.state.lock().await.open = Some(acc);
                self.start_sync_loop();
                Ok(account)
            }
            Err(AccountError::BadCredentials) => {
                attempts.failures = attempts.failures.saturating_add(1);
                attempts.last_failure_at = now_ms();
                write_attempts(&self.root, &id, &attempts)?;
                Err(FfiError::BadCredentials)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Destrava com a KEK que o Keystore liberou pela biometria.
    pub async fn unlock_with_kek(self: Arc<Self>, kek: Vec<u8>) -> Result<AccountInfo, FfiError> {
        let device = self.device()?;
        let bytes: [u8; 32] =
            kek.as_slice().try_into().map_err(|_| FfiError::Invalid { detail: "KEK de tamanho inválido".into() })?;
        let kek = SymmetricKey::from_bytes(bytes);
        let root = self.root.clone();
        let acc = tokio::task::spawn_blocking(move || biometric::unlock_with_kek(&root, &device, &kek))
            .await
            .map_err(FfiError::internal)??;
        let account = self.info(&acc.device);
        self.state.lock().await.open = Some(acc);
        self.start_sync_loop();
        Ok(account)
    }

    pub fn biometric_status(&self) -> Result<BiometricStatus, FfiError> {
        let device = self.device()?;
        Ok(BiometricStatus {
            enabled: biometric::is_enabled(&self.root, &device.account_id),
            password_expired: biometric::password_expired(&device, now_ms()),
        })
    }

    /// Ativa a biometria (pede a senha de novo) e devolve a KEK, que o app
    /// cifra com a chave do Keystore liberada pelo `BiometricPrompt`.
    pub async fn enable_biometric(&self, password: String) -> Result<Vec<u8>, FfiError> {
        let mut st = self.state.lock().await;
        let acc = st.open.as_mut().ok_or(FfiError::Locked)?;
        let kek = biometric::enable(&self.root, &self.sealer, acc, &secret(password))?;
        Ok(kek.expose().to_vec())
    }

    pub fn disable_biometric(&self) -> Result<(), FfiError> {
        Ok(biometric::disable(&self.root, &self.account_id()?)?)
    }

    pub async fn is_unlocked(&self) -> bool {
        self.state.lock().await.open.is_some()
    }

    /// Trava: as chaves zeram ao largar a conta aberta.
    pub async fn lock(&self) {
        // Primeiro o laço: um sync em andamento solta a conta ao ser cancelado.
        self.stop_sync_loop();
        let mut st = self.state.lock().await;
        st.open = None;
        st.pending = None;
        st.pairing = None;
        drop(st);
        self.emit(SyncStatus::Locked, None);
    }

    /// Sai da conta: trava e apaga a pasta dela. O app apaga as chaves do
    /// Keystore (a do `SecretStore` e a da biometria).
    pub async fn sign_out(&self) -> Result<(), FfiError> {
        self.lock().await;
        for id in enroll::account_folders(&self.root) {
            std::fs::remove_dir_all(self.root.join(id)).map_err(FfiError::internal)?;
        }
        enroll::clean_pending(&self.root).map_err(FfiError::internal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn espera_cresce_e_relogio_para_tras_espera_tudo() {
        let a = Attempts { failures: 2, last_failure_at: 1_000 };
        assert_eq!(remaining_wait(&a, 1_000), 0);
        let a = Attempts { failures: 3, last_failure_at: 1_000 };
        assert_eq!(remaining_wait(&a, 1_400), 600);
        assert_eq!(remaining_wait(&a, 2_000), 0);
        assert_eq!(remaining_wait(&a, 500), 1_000);
        let a = Attempts { failures: 20, last_failure_at: 0 };
        assert_eq!(remaining_wait(&a, 0), 30_000);
    }
}
