//! Pedidos ao usuário: GUI conectada recebe o evento; sem GUI, o daemon abre
//! a janela do pedido (aqui, um comando falso) e espera a resposta.

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::Role;
use serde_json::json;

#[tokio::test]
async fn connected_gui_answers_and_without_gui_a_prompt_window_is_launched() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));

    // Com GUI conectada: ela recebe o evento e responde.
    let mut gui = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    gui.call("ping", json!(null)).await.unwrap();
    let d = daemon.clone();
    let asking = tokio::spawn(async move { d.ask("ssh.sign", json!({ "host": "github.com" })).await });
    let (method, params) =
        tokio::time::timeout(Duration::from_secs(3), gui.next_notification()).await.unwrap().unwrap();
    assert_eq!(method, "prompt");
    assert_eq!(params["details"]["host"], json!("github.com"));
    gui.call("prompt.answer", json!({ "id": params["id"], "answer": { "approved": true } })).await.unwrap();
    assert_eq!(asking.await.unwrap().unwrap(), json!({ "approved": true }));
    drop(gui);
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Sem GUI: o daemon executa o comando da janela com o id do pedido.
    let marker = dir.path().join("launched");
    let script = dir.path().join("fake-gui");
    std::fs::write(&script, format!("#!/bin/sh\necho \"$@\" > '{}'\n", marker.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    // SAFETY: único teste deste binário a usar a variável.
    unsafe { std::env::set_var("OMAPASSWD_PROMPT_CMD", format!("{} --prompt", script.display())) };
    let d = daemon.clone();
    let asking = tokio::spawn(async move { d.ask("cli.approve", json!({ "terminal": "kitty" })).await });
    let mut id = String::new();
    for _ in 0..50 {
        if let Ok(text) = std::fs::read_to_string(&marker) {
            id = text.split_whitespace().last().unwrap().to_owned();
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!id.is_empty(), "janela do pedido não foi aberta");
    // A janela aberta busca os detalhes e responde.
    let mut window = Client::connect(&socket, Role::Gui, "prompt").await.unwrap();
    let prompt = window.call("prompt.get", json!({ "id": id })).await.unwrap();
    assert_eq!(prompt["kind"], json!("cli.approve"));
    window.call("prompt.answer", json!({ "id": id, "answer": { "approved": false } })).await.unwrap();
    assert_eq!(asking.await.unwrap().unwrap(), json!({ "approved": false }));
}
