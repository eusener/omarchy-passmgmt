//! O pedido de destravar: sempre abre o painel, é um só por vez, e destravar
//! por qualquer meio atende todos os que esperam.

mod support;

use std::time::Duration;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::accounts::{self, DeviceFile};
use omapasswd::daemon::quick::Authorizer;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_core::crypto::account::create_account;
use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_proto::ipc::{Role, codes};
use secrecy::SecretString;
use serde_json::{Value, json};
use support::PASSWORD;
use support::panel::FakePanel;
use tokio::task::JoinHandle;

type Reply = Result<Value, ClientError>;

struct Env {
    _dir: tempfile::TempDir,
    socket: std::path::PathBuf,
    panel: FakePanel,
}

/// Daemon com uma conta travada e um painel falso.
fn setup(adjust: impl FnOnce(&mut Daemon)) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let new = create_account(&"a".repeat(32), &SecretString::from(PASSWORD), KdfParams::FLOOR).unwrap();
    let device = DeviceFile {
        server_url: "https://x".into(),
        email: "eu@x".into(),
        account_id: new.record.account_id.clone(),
        device_id: "d".into(),
        secret_key: new.secret_key.to_display().to_string(),
        server_identity: String::new(),
        key_record: new.record,
        session_token: String::new(),
        password_used_at: 0,
        device_key: String::new(),
        device_certificate: None,
    };
    accounts::save(&data, &device).unwrap();
    let panel = FakePanel::new(dir.path());
    let mut daemon = Daemon::new(data);
    daemon.prompts.command = Some(panel.command.clone());
    adjust(&mut daemon);
    let socket = dir.path().join("rt/daemon.sock");
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon));
    Env { _dir: dir, socket, panel }
}

impl Env {
    async fn gui(&self) -> Client {
        Client::connect(&self.socket, Role::Gui, "gui").await.unwrap()
    }

    /// Alguém que pede para destravar e espera a resposta.
    async fn ask(&self, role: Role) -> JoinHandle<Reply> {
        let mut c = Client::connect(&self.socket, role, "pedinte").await.unwrap();
        tokio::spawn(async move { c.call("unlock.prompt", json!({})).await })
    }
}

fn code(r: Reply) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

async fn finish(waiting: JoinHandle<Reply>) -> Reply {
    tokio::time::timeout(Duration::from_secs(10), waiting).await.expect("pedido sem resposta").unwrap()
}

/// O próximo evento, que precisa ser `method`.
async fn event(c: &mut Client, method: &str) -> Value {
    let (m, params) = tokio::time::timeout(Duration::from_secs(5), c.next_notification()).await.unwrap().unwrap();
    assert_eq!(m, method);
    params
}

/// Espera o daemon ter recebido o que foi enviado por outra conexão.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(200)).await;
}

const UNLOCKED: fn() -> Value = || json!({ "locked": false });

#[tokio::test]
async fn unlock_opens_the_panel_even_with_a_gui_connected() {
    let env = setup(|_| {});
    let mut gui = env.gui().await;
    let waiting = env.ask(Role::NativeHost).await;
    let id = env.panel.launch(1).await;
    assert_eq!(gui.call("prompt.pending", json!(null)).await.unwrap(), json!([]));

    let mut panel = env.gui().await;
    let prompt = panel.call("prompt.get", json!({ "id": id })).await.unwrap();
    assert_eq!(prompt["kind"], json!("unlock"));
    assert_eq!(prompt["details"]["requested_by"], json!("native-host"));
    panel.call("prompt.answer", json!({ "id": id, "answer": { "approved": false } })).await.unwrap();
    assert_eq!(code(finish(waiting).await), codes::LOCKED);
    // O primeiro evento da GUI é o fim do pedido: `prompt` nunca chegou.
    assert_eq!(event(&mut gui, "prompt_closed").await["id"], json!(id));
}

#[tokio::test]
async fn simultaneous_requests_share_one_panel() {
    let env = setup(|_| {});
    let mut gui = env.gui().await;
    let first = env.ask(Role::NativeHost).await;
    let id = env.panel.launch(1).await;
    let second = env.ask(Role::Cli).await;
    settle().await;

    let mut panel = env.gui().await;
    let prompt = panel.call("prompt.get", json!({ "id": id })).await.unwrap();
    assert_eq!(prompt["details"]["requested_by"], json!("native-host"), "vale quem pediu primeiro");
    // Com o painel conectado, mais um pedido só lhe devolve o foco.
    assert_eq!(gui.call("unlock.show", json!(null)).await.unwrap(), json!({ "shown": true }));
    assert_eq!(event(&mut panel, "prompt_focus").await["id"], json!(id));

    panel.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    assert_eq!(finish(first).await.unwrap(), UNLOCKED());
    assert_eq!(finish(second).await.unwrap(), UNLOCKED());
    assert_eq!(env.panel.launches().len(), 1);
}

#[tokio::test]
async fn a_panel_that_never_connects_is_launched_again_with_the_same_id() {
    let env = setup(|d| d.prompts.relaunch_after = Duration::from_millis(600));
    let mut gui = env.gui().await;
    gui.call("unlock.show", json!(null)).await.unwrap();
    let id = env.panel.launch(1).await;
    gui.call("unlock.show", json!(null)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(env.panel.launches().len(), 1, "cedo demais para tentar de novo");
    gui.call("unlock.show", json!(null)).await.unwrap();
    assert_eq!(env.panel.launch(2).await, id);
    // A contagem recomeça na segunda partida.
    gui.call("unlock.show", json!(null)).await.unwrap();
    settle().await;
    assert_eq!(env.panel.launches().len(), 2);
}

#[tokio::test]
async fn the_deadline_refuses_everyone_and_is_not_extended() {
    let env = setup(|d| d.prompts.unlock_timeout = Duration::from_millis(1500));
    let mut gui = env.gui().await;
    let started = std::time::Instant::now();
    let first = env.ask(Role::NativeHost).await;
    let id = env.panel.launch(1).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    let second = env.ask(Role::NativeHost).await;
    assert_eq!(code(finish(first).await), codes::DENIED);
    assert_eq!(code(finish(second).await), codes::DENIED);
    assert!(started.elapsed() < Duration::from_millis(2300), "o segundo pedido não estende o prazo");
    assert_eq!(event(&mut gui, "prompt_closed").await["id"], json!(id));
}

#[tokio::test]
async fn a_panel_that_dies_refuses_and_the_next_request_opens_another() {
    let env = setup(|_| {});
    let waiting = env.ask(Role::NativeHost).await;
    let id = env.panel.launch(1).await;
    let mut panel = env.gui().await;
    panel.call("prompt.get", json!({ "id": id })).await.unwrap();
    // Um painel repetido não toma o pedido, e fechá-lo não o recusa.
    let mut duplicate = env.gui().await;
    assert_eq!(code(duplicate.call("prompt.get", json!({ "id": id })).await), codes::NOT_FOUND);
    drop(duplicate);
    settle().await;
    assert!(!waiting.is_finished());

    drop(panel);
    assert_eq!(code(finish(waiting).await), codes::LOCKED);
    let _again = env.ask(Role::NativeHost).await;
    assert_ne!(env.panel.launch(2).await, id);
}

#[tokio::test]
async fn a_panel_that_dies_after_sending_the_password_still_unlocks() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let env = setup(|_| {});
    let waiting = env.ask(Role::NativeHost).await;
    let id = env.panel.launch(1).await;
    let (read, mut write) = tokio::net::UnixStream::connect(&env.socket).await.unwrap().into_split();
    let mut lines = BufReader::new(read).lines();
    let mut send = async |id: u32, method: &str, params: Value| {
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        write.write_all(format!("{request}\n").as_bytes()).await.unwrap();
    };
    send(1, "hello", json!({ "role": "gui", "client": "painel" })).await;
    send(2, "prompt.get", json!({ "id": id })).await;
    lines.next_line().await.unwrap();
    assert!(lines.next_line().await.unwrap().unwrap().contains("requested_by"));
    send(3, "unlock", json!({ "password": PASSWORD })).await;
    drop(lines);
    drop(write);
    assert_eq!(finish(waiting).await.unwrap(), UNLOCKED());
}

#[tokio::test]
async fn unlocking_elsewhere_answers_whoever_was_waiting() {
    let env = setup(|d| d.authorizer = Authorizer::Fixed(true));
    let mut gui = env.gui().await;
    gui.call("quick.set", json!({ "enabled": true })).await.unwrap();
    for (n, method, params) in [(1, "unlock", json!({ "password": PASSWORD })), (2, "unlock.quick", json!(null))] {
        let waiting = env.ask(Role::NativeHost).await;
        let id = env.panel.launch(n).await;
        let mut panel = env.gui().await;
        panel.call("prompt.get", json!({ "id": id })).await.unwrap();
        gui.call(method, params).await.unwrap();
        assert_eq!(finish(waiting).await.unwrap(), UNLOCKED(), "{method}");
        event(&mut panel, "unlocked").await;
        assert_eq!(event(&mut panel, "prompt_closed").await["id"], json!(id));
        gui.call("lock", json!(null)).await.unwrap();
    }
}

#[tokio::test]
async fn entering_an_account_answers_whoever_was_waiting() {
    let s = support::start().await;
    let new = support::register(&s, "eu@exemplo.com").await;
    let env = setup(|_| {});
    let mut gui = env.gui().await;
    let waiting = env.ask(Role::NativeHost).await;
    let id = env.panel.launch(1).await;
    let mut panel = env.gui().await;
    panel.call("prompt.get", json!({ "id": id })).await.unwrap();
    let added = json!({
        "server_url": s.url, "email": "eu@exemplo.com", "password": PASSWORD,
        "secret_key": new.secret_key.to_display().to_string(), "fingerprint": s.identity.fingerprint(),
    });
    gui.call("account.add", added).await.unwrap();
    assert_eq!(finish(waiting).await.unwrap(), UNLOCKED());
    event(&mut panel, "unlocked").await;
    assert_eq!(event(&mut panel, "prompt_closed").await["id"], json!(id));
}

#[tokio::test]
async fn show_answers_at_once_and_keeps_the_connection_live() {
    let env = setup(|_| {});
    let mut tray = env.gui().await;
    assert_eq!(tray.call("unlock.show", json!(null)).await.unwrap(), json!({ "shown": true }));
    let id = env.panel.launch(1).await;
    let mut panel = env.gui().await;
    let prompt = panel.call("prompt.get", json!({ "id": id })).await.unwrap();
    assert_eq!(prompt["details"]["requested_by"], json!("gui"));
    assert_eq!(tray.call("ping", json!(null)).await.unwrap(), json!("pong"));
    panel.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    event(&mut tray, "unlocked").await;
    assert_eq!(tray.call("unlock.show", json!(null)).await.unwrap(), UNLOCKED());

    for role in [Role::Cli, Role::NativeHost] {
        let mut c = Client::connect(&env.socket, role, "outro").await.unwrap();
        assert_eq!(code(c.call("unlock.show", json!(null)).await), codes::NOT_ALLOWED);
    }
}

#[tokio::test]
async fn show_reports_a_panel_that_cannot_start() {
    let env = setup(|d| d.prompts.command = Some(vec!["/nao/existe/painel".into()]));
    let mut tray = env.gui().await;
    assert_eq!(code(tray.call("unlock.show", json!(null)).await), codes::UNAVAILABLE);
    // Nada ficou pendente: o próximo pedido tenta de novo, e falha de novo.
    assert_eq!(code(tray.call("unlock.show", json!(null)).await), codes::UNAVAILABLE);
}
