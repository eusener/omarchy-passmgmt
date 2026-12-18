//! Socket do daemon: papéis, métodos permitidos e permissões do diretório.

use std::os::unix::fs::PermissionsExt;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::json;

async fn start() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt").join("daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    (dir, socket)
}

#[tokio::test]
async fn same_user_connects_and_calls() {
    let (_dir, socket) = start().await;
    let mode = std::fs::metadata(socket.parent().unwrap()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let mut c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    assert_eq!(c.call("ping", json!(null)).await.unwrap(), json!("pong"));
    assert_eq!(c.call("status", json!(null)).await.unwrap()["locked"], json!(true));
}

#[tokio::test]
async fn method_outside_the_role_is_refused() {
    let (_dir, socket) = start().await;
    let mut ext = Client::connect(&socket, Role::NativeHost, "extensão").await.unwrap();
    match ext.call("export", json!({})).await {
        Err(ClientError::Rpc(e)) => assert_eq!(e.code, codes::NOT_ALLOWED),
        other => panic!("{other:?}"),
    }
    match ext.call("list", json!({})).await {
        Err(ClientError::Rpc(e)) => assert_eq!(e.code, codes::NOT_ALLOWED),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn calls_before_hello_are_refused_and_second_daemon_does_not_steal_the_socket() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let (_dir, socket) = start().await;
    let stream = tokio::net::UnixStream::connect(&socket).await.unwrap();
    let (r, mut w) = stream.into_split();
    w.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"status\"}\n").await.unwrap();
    let line = BufReader::new(r).lines().next_line().await.unwrap().unwrap();
    assert!(line.contains(&codes::NO_HELLO.to_string()), "{line}");
    assert!(server::bind(&socket).is_err(), "outro daemon não rouba o socket");
}

#[tokio::test]
async fn gui_receives_lock_events() {
    let (_dir, socket) = start().await;
    let mut gui = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    let mut cli = Client::connect(&socket, Role::Cli, "cli").await.unwrap();
    cli.call("lock", json!(null)).await.unwrap();
    let (method, _) = gui.next_notification().await.unwrap();
    assert_eq!(method, "locked");
}

#[tokio::test]
async fn tray_setting_defaults_on_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    let mut gui = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let mut settings = gui.call("settings", json!(null)).await.unwrap();
    assert_eq!(settings["tray"], json!(true));
    settings["tray"] = json!(false);
    let saved = gui.call("settings.set", settings).await.unwrap();
    assert_eq!(saved["tray"], json!(false));
    assert_eq!(gui.call("settings", json!(null)).await.unwrap()["tray"], json!(false));
    let file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("data/settings.json")).unwrap()).unwrap();
    assert_eq!(file["tray"], json!(false));
}
