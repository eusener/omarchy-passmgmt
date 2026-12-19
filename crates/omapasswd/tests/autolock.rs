//! Bloqueio automático: inatividade e sinais do logind, num barramento D-Bus
//! privado em que o teste faz o papel do logind.

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use omapasswd::client::Client;
use omapasswd::daemon::{autolock, server, session::Daemon};
use omapasswd_proto::ipc::Role;
use serde_json::json;

struct Bus {
    child: Child,
    address: String,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn private_bus() -> Bus {
    use std::io::BufRead;
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("dbus-daemon");
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    Bus { child, address: line.trim().to_owned() }
}

async fn start(dir: &tempfile::TempDir) -> (Daemon, Client) {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(listener, daemon.clone()));
    let gui = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    (daemon, gui)
}

#[tokio::test]
async fn suspend_and_session_lock_signals_lock_the_vault() {
    let bus = private_bus();
    // SAFETY: o teste roda num processo próprio e define a variável antes de
    // qualquer conexão D-Bus.
    unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", &bus.address) };
    let dir = tempfile::tempdir().unwrap();
    let (daemon, mut gui) = start(&dir).await;
    tokio::spawn(autolock::watch_logind(daemon.clone()));
    tokio::time::sleep(Duration::from_millis(300)).await;

    // O barramento privado é o "sistema" aqui; o teste se conecta a ele como logind.
    let conn = zbus::connection::Builder::address(bus.address.as_str()).build().await.unwrap();
    conn.request_name("org.freedesktop.login1").await.unwrap();

    conn.emit_signal(
        None::<()>,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "PrepareForSleep",
        &(true,),
    )
    .await
    .unwrap();
    let (method, params) =
        tokio::time::timeout(Duration::from_secs(5), gui.next_notification()).await.unwrap().unwrap();
    assert_eq!((method.as_str(), params["reason"].as_str()), ("locked", Some("suspensão")));

    // Acordar (PrepareForSleep false) não faz nada; Lock da sessão trava.
    conn.emit_signal(
        None::<()>,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "PrepareForSleep",
        &(false,),
    )
    .await
    .unwrap();
    conn.emit_signal(None::<()>, "/org/freedesktop/login1/session/_31", "org.freedesktop.login1.Session", "Lock", &())
        .await
        .unwrap();
    let (method, params) =
        tokio::time::timeout(Duration::from_secs(5), gui.next_notification()).await.unwrap().unwrap();
    assert_eq!((method.as_str(), params["reason"].as_str()), ("locked", Some("sessão bloqueada")));
}

#[tokio::test]
async fn inactivity_locks_after_the_timeout_and_activity_postpones_it() {
    use omapasswd::daemon::accounts::DeviceFile;
    use omapasswd::daemon::session::OpenAccount;
    use omapasswd_core::crypto::account::create_account;
    use omapasswd_core::crypto::kdf::KdfParams;
    use omapasswd_core::vault::{cache::Cache, store::VaultStore};

    let dir = tempfile::tempdir().unwrap();
    let (daemon, mut gui) = start(&dir).await;
    let new = create_account("a".repeat(32).as_str(), &secrecy::SecretString::from("pw"), KdfParams::FLOOR).unwrap();
    {
        let mut s = daemon.session.lock().await;
        s.auto_lock = Duration::from_millis(500);
        let device = DeviceFile {
            server_url: "https://x".into(),
            email: "eu@x".into(),
            account_id: new.record.account_id.clone(),
            device_id: "d".into(),
            secret_key: new.secret_key.to_display().to_string(),
            server_identity: String::new(),
            key_record: new.record.clone(),
            session_token: String::new(),
            password_used_at: 0,
            device_key: String::new(),
            device_certificate: None,
        };
        s.accounts.insert(
            new.record.account_id.clone(),
            OpenAccount {
                device,
                unlocked: new.unlocked,
                store: VaultStore::new(Cache::in_memory().unwrap()),
                clock_skew: None,
                record_changed: None,
                unlock_changed: false,
                strength_memo: Default::default(),
                events_api: None,
            },
        );
        s.last_activity = std::time::Instant::now();
    }
    tokio::spawn(autolock::run_inactivity(daemon.clone(), Duration::from_millis(50)));
    // Atividade a cada 200 ms adia o bloqueio.
    let socket = dir.path().join("rt/daemon.sock");
    let mut cli = Client::connect(&socket, Role::Cli, "cli").await.unwrap();
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cli.call("accounts", json!(null)).await.unwrap();
    }
    assert!(!daemon.session.lock().await.locked(), "atividade mantém destravado");
    // `status` não conta como atividade: sem outras chamadas, trava.
    let (method, params) = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            cli.call("status", json!(null)).await.unwrap();
            if let Ok(n) = tokio::time::timeout(Duration::from_millis(100), gui.next_notification()).await {
                break n.unwrap();
            }
        }
    })
    .await
    .unwrap();
    assert_eq!((method.as_str(), params["reason"].as_str()), ("locked", Some("inatividade")));
    assert!(daemon.session.lock().await.locked());
}
