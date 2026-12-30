//! Painel falso: o comando que o daemon executa só anota o id
//! do pedido, e o teste faz o papel do painel.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::accounts::{self, DeviceFile};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_core::crypto::account::create_account;
use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_proto::ipc::Role;
use secrecy::SecretString;
use serde_json::{Value, json};

use super::PASSWORD;

pub struct FakePanel {
    log: PathBuf,
    pub command: Vec<String>,
}

impl FakePanel {
    pub fn new(dir: &Path) -> Self {
        Self::named(dir, "panel")
    }

    pub fn named(dir: &Path, name: &str) -> Self {
        let log = dir.join(format!("{name}.log"));
        let script = dir.join(format!("fake-{name}"));
        std::fs::write(&script, format!("#!/bin/sh\necho \"$1\" >> '{}'\n", log.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { log, command: vec![script.display().to_string()] }
    }

    /// Os ids de cada partida do painel até agora.
    pub fn launches(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// Espera a partida de número `n` (a primeira é 1) e devolve o id.
    pub async fn launch(&self, n: usize) -> String {
        for _ in 0..250 {
            if let Some(id) = self.launches().get(n - 1) {
                return id.clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("o painel não foi iniciado {n} vez(es)");
    }
}

/// Faz o papel do painel em cada partida: destrava com a senha, ou responde ao
/// pedido com o que `answer` devolver. Com `null`, deixa o pedido na tela.
pub fn respond(socket: PathBuf, panel: FakePanel, mut answer: impl FnMut(&Value) -> Value + Send + 'static) {
    tokio::spawn(async move {
        let mut held = Vec::new();
        let mut launched = 0;
        loop {
            let id = loop {
                if let Some(id) = panel.launches().get(launched) {
                    break id.clone();
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            };
            launched += 1;
            let mut gui = Client::connect(&socket, Role::Gui, "painel").await.unwrap();
            // Encerrado antes de o painel aparecer: não há o que responder.
            let Ok(prompt) = gui.call("prompt.get", json!({ "id": id })).await else { continue };
            let reply = answer(&prompt);
            if prompt["kind"] == "unlock" {
                gui.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
            } else if reply.is_null() {
                held.push(gui);
            } else {
                gui.call("prompt.answer", json!({ "id": id, "answer": reply })).await.unwrap();
            }
        }
    });
}

pub struct Env {
    pub dir: tempfile::TempDir,
    pub daemon: Daemon,
    pub socket: std::path::PathBuf,
    pub panel: FakePanel,
}

/// Daemon com uma conta travada e um painel falso.
pub fn setup(adjust: impl FnOnce(&mut Daemon)) -> Env {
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
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    Env { dir, daemon, socket, panel }
}

impl Env {
    pub async fn gui(&self) -> Client {
        Client::connect(&self.socket, Role::Gui, "gui").await.unwrap()
    }
}

/// O código do erro que veio no lugar da resposta.
pub fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

/// O próximo evento, que precisa ser `method`. Os avisos de backup, que vêm por
/// conta própria depois de destravar, e os de itens mudados não contam.
pub async fn event(c: &mut Client, method: &str) -> Value {
    loop {
        let (m, params) = tokio::time::timeout(Duration::from_secs(5), c.next_notification()).await.unwrap().unwrap();
        if m == method || !["backups_changed", "vaults_changed"].contains(&m.as_str()) {
            assert_eq!(m, method);
            return params;
        }
    }
}

/// Espera o daemon ter recebido o que foi enviado por outra conexão.
pub async fn settle() {
    tokio::time::sleep(Duration::from_millis(200)).await;
}
