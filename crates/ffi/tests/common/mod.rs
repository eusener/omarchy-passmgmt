//! Auxiliares dos testes do FFI: um `SecretStore` em memória, um
//! `SyncListener` que anota os avisos e a entrada pelo Kit.
#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use omapasswd_ffi::{
    Client, EnterOutcome, EnterRequest, FfiError, LockReason, SecretStore, SyncListener, SyncState, SyncStatus,
};
use omapasswd_test_support::{PASSWORD, TestServer};

/// "Keystore" de teste: inverte os bytes e marca o começo. Pode "perder a
/// chave" para simular o bloqueio de tela removido.
#[derive(Default)]
pub struct MemStore {
    pub lost: AtomicBool,
}

pub const MARK: &[u8] = b"sealed:";

impl SecretStore for MemStore {
    fn seal(&self, plain: Vec<u8>) -> Result<Vec<u8>, FfiError> {
        Ok([MARK, &plain.iter().map(|b| !b).collect::<Vec<_>>()].concat())
    }
    fn open(&self, sealed: Vec<u8>) -> Result<Vec<u8>, FfiError> {
        if self.lost.load(Ordering::SeqCst) {
            return Err(FfiError::Store { detail: "chave do Keystore perdida".into() });
        }
        let body = sealed.strip_prefix(MARK).ok_or(FfiError::Store { detail: "não selado".into() })?;
        Ok(body.iter().map(|b| !b).collect())
    }
}

#[derive(Default)]
pub struct Events {
    pub states: Mutex<Vec<SyncStatus>>,
    pub locks: Mutex<Vec<LockReason>>,
    pub items_changed: Mutex<u32>,
}

impl SyncListener for Events {
    fn on_state(&self, state: SyncState) {
        self.states.lock().unwrap().push(state.status);
    }
    fn on_items_changed(&self) {
        *self.items_changed.lock().unwrap() += 1;
    }
    fn on_locked(&self, reason: LockReason) {
        self.locks.lock().unwrap().push(reason);
    }
}

pub struct Phone {
    pub dir: tempfile::TempDir,
    pub store: Arc<MemStore>,
    pub events: Arc<Events>,
    pub client: Arc<Client>,
}

impl Phone {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (store, events) = (Arc::new(MemStore::default()), Arc::new(Events::default()));
        let client = Client::new(root(&dir), store.clone(), events.clone()).unwrap();
        Self { dir, store, events, client }
    }

    /// O app foi fechado e aberto de novo.
    pub fn reopen(&mut self) {
        self.client = Client::new(root(&self.dir), self.store.clone(), self.events.clone()).unwrap();
    }
}

pub fn root(dir: &tempfile::TempDir) -> String {
    dir.path().join("accounts").to_string_lossy().into_owned()
}

pub fn kit(s: &TestServer, email: &str, sk: &str, password: &str, fingerprint: Option<String>) -> EnterRequest {
    EnterRequest {
        server_url: s.url.clone(),
        email: email.into(),
        secret_key: sk.into(),
        password: password.into(),
        fingerprint,
        device_name: "Pixel de teste".into(),
    }
}

/// Entra pelo Kit confirmando a impressão digital, como o usuário faria.
pub async fn enter_kit(p: &Phone, s: &TestServer, email: &str, sk: &str) -> EnterOutcome {
    let fp = p.client.probe_server(s.url.clone()).await.unwrap();
    p.client.clone().enter(kit(s, email, sk, PASSWORD, Some(fp))).await.unwrap()
}

pub fn done_email(out: &EnterOutcome) -> &str {
    match out {
        EnterOutcome::Done { account, .. } => &account.email,
        other => panic!("{other:?}"),
    }
}

/// Um "desktop" logado na mesma conta: uma sessão do `core`, já sincronizada.
pub async fn desktop(s: &TestServer, email: &str, sk: &str) -> (tempfile::TempDir, omapasswd_core::app::OpenAccount) {
    use omapasswd_core::app::enroll::{self, FirstAccess};
    use omapasswd_core::app::{AccountError, PlainSealer, unlock_with_password};
    let dir = tempfile::tempdir().unwrap();
    let password = secrecy::SecretString::from(PASSWORD);
    let req = |fp| FirstAccess {
        server_url: &s.url,
        email,
        password: &password,
        secret_key: sk,
        confirmed_fingerprint: fp,
        device_name: "desktop",
        device_kind: "desktop",
        second_factor: None,
    };
    let fp = match enroll::first_access(dir.path(), &PlainSealer, req(None)).await {
        Err(AccountError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => panic!("{:?}", other.err()),
    };
    let (device, ..) = enroll::first_access(dir.path(), &PlainSealer, req(Some(&fp))).await.unwrap();
    let mut acc = unlock_with_password(dir.path(), &PlainSealer, &device, &password).unwrap();
    acc.sync().await.unwrap();
    (dir, acc)
}

/// Um login simples do lado do `core`.
pub fn core_login(title: &str, password: &str) -> omapasswd_core::vault::item::Item {
    use omapasswd_core::vault::item::{Item, ItemData, Login};
    Item::new(
        String::new(),
        title.into(),
        ItemData::Login(Login { username: "ana".into(), password: password.into(), ..Default::default() }),
        0,
    )
}

/// Espera a condição por até `secs` segundos.
pub async fn eventually<F, Fut>(secs: u64, what: &str, mut f: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let until = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while std::time::Instant::now() < until {
        if f().await {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("não aconteceu em {secs} s: {what}");
}

impl Events {
    pub fn saw(&self, status: SyncStatus) -> bool {
        self.states.lock().unwrap().contains(&status)
    }
    pub fn len(&self) -> usize {
        self.states.lock().unwrap().len()
    }
    pub fn since(&self, n: usize) -> Vec<SyncStatus> {
        self.states.lock().unwrap()[n..].to_vec()
    }
}

/// API de senhas vazadas falsa: só conhece `senha123`, vazada 42 vezes.
pub async fn fake_hibp() -> String {
    use std::collections::HashMap;
    let (prefix, suffix) = omapasswd_core::breach::hash_parts("senha123");
    let ranges: HashMap<String, String> = HashMap::from([(prefix, format!("{}:42", suffix.as_str()))]);
    let app = axum::Router::new().route(
        "/range/{prefix}",
        axum::routing::get(move |axum::extract::Path(p): axum::extract::Path<String>| {
            let body = ranges.get(&p).cloned().unwrap_or_default();
            async move { body }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}
