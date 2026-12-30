//! O app do segundo plano: quem mostra os pedidos, o acesso rápido e a bandeja,
//! e a volta ao app atual quando o novo não aparece.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

use omapasswd::client::Client;
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;
use support::panel::{Env, FakePanel, code, event, settle, setup};

const AFTER: Duration = Duration::from_millis(800);

/// Daemon com o painel do app novo (`env.panel`) e o do atual.
fn two_panels() -> (Env, FakePanel) {
    let mut current = None;
    let env = setup(|d| {
        let dir = Path::new(&d.prompts.command.as_ref().unwrap()[0]).parent().unwrap().to_owned();
        let panel = FakePanel::named(&dir, "current");
        d.prompts.fallback_command = Some(panel.command.clone());
        d.prompts.fallback_after = AFTER;
        current = Some(panel);
    });
    (env, current.unwrap())
}

async fn shows(panel: &mut Client, id: &str) -> bool {
    panel.call("prompt.get", json!({ "id": id })).await.is_ok()
}

#[tokio::test]
async fn a_panel_that_never_comes_is_replaced_once_by_the_current_app() {
    let (env, current) = two_panels();
    let mut gui = env.gui().await;
    gui.call("unlock.show", json!(null)).await.unwrap();
    let id = env.panel.launch(1).await;
    assert!(current.launches().is_empty(), "ainda no prazo do app novo");
    assert_eq!(current.launch(1).await, id);

    // O atual buscou primeiro: o novo, atrasado, se fecha.
    let mut shown = env.gui().await;
    assert!(shows(&mut shown, &id).await);
    let mut late = env.gui().await;
    assert_eq!(code(late.call("prompt.get", json!({ "id": id })).await), codes::NOT_FOUND);
    // E, se o atual cair, o pedido é recusado: a volta acontece uma vez só.
    drop(shown);
    assert_eq!(event(&mut gui, "prompt_closed").await["id"], json!(id));
    tokio::time::sleep(AFTER).await;
    assert_eq!((env.panel.launches().len(), current.launches().len()), (1, 1));
}

#[tokio::test]
async fn the_new_panel_may_still_win_after_the_deadline() {
    let (env, current) = two_panels();
    let mut gui = env.gui().await;
    gui.call("unlock.show", json!(null)).await.unwrap();
    let id = current.launch(1).await;
    let mut new = env.gui().await;
    assert!(shows(&mut new, &id).await);
    let mut old = env.gui().await;
    assert!(!shows(&mut old, &id).await);
    new.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    event(&mut gui, "unlocked").await;
    assert_eq!(event(&mut gui, "prompt_closed").await["id"], json!(id));
}

#[tokio::test]
async fn a_new_panel_that_dies_early_hands_the_request_to_the_current_app() {
    let (env, current) = two_panels();
    let mut gui = env.gui().await;
    gui.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    let waiting = env.daemon.prompts.request_approval("ssh.sign", json!({ "n": 1 }), None).unwrap();
    let id = env.panel.launch(1).await;
    let mut new = env.gui().await;
    assert!(shows(&mut new, &id).await);
    drop(new);
    assert_eq!(current.launch(1).await, id);
    let mut old = env.gui().await;
    assert!(shows(&mut old, &id).await);
    old.call("prompt.answer", json!({ "id": id, "answer": { "approved": true } })).await.unwrap();
    let mut waiting = waiting;
    assert_eq!((&mut waiting.reply).await.unwrap(), Ok(json!({ "approved": true })));
}

#[tokio::test]
async fn a_new_panel_that_dies_late_refuses_the_request() {
    let (env, current) = two_panels();
    let mut gui = env.gui().await;
    gui.call("unlock.show", json!(null)).await.unwrap();
    let id = env.panel.launch(1).await;
    let mut new = env.gui().await;
    assert!(shows(&mut new, &id).await);
    tokio::time::sleep(AFTER + Duration::from_millis(200)).await;
    drop(new);
    assert_eq!(event(&mut gui, "prompt_closed").await["id"], json!(id));
    settle().await;
    assert!(current.launches().is_empty());
}

#[tokio::test]
async fn other_windows_hear_about_changes_and_settings() {
    let env = setup(|_| {});
    let mut one = env.gui().await;
    let mut two = env.gui().await;
    one.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    event(&mut two, "unlocked").await;

    let mut settings = one.call("settings", json!(null)).await.unwrap();
    assert_eq!(settings["background_app"], json!("current"));
    settings["background_app"] = json!("outro");
    assert_eq!(code(one.call("settings.set", settings.clone()).await), codes::INVALID_PARAMS);
    settings["background_app"] = json!("next");
    one.call("settings.set", settings).await.unwrap();
    event(&mut two, "settings_changed").await;
    // Escolhido, mas não instalado: vale o atual.
    assert_eq!(two.call("status", Value::Null).await.unwrap()["background_app"], json!("current"));
}

/// Roda o CLI com apps falsos, que anotam os argumentos e saem com um código.
fn cli(args: &[&str], choice: &str, next: Option<&str>, gui: Option<&str>) -> (Output, String) {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    let bin = |name: &str, body: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\necho {name} \"$@\" >> '{}'\n{body}\n", log.display())).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    bin("omapasswd-gui", "exit 0");
    bin("outro-gui", "exit 0");
    if let Some(body) = next {
        bin("omapasswd-next", body);
    }
    std::fs::write(dir.path().join("settings.json"), json!({ "background_app": choice }).to_string()).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_omapasswd"));
    cmd.args(args).env("OMAPASSWD_DATA_DIR", dir.path()).env("PATH", dir.path()).env_remove("OMAPASSWD_GUI");
    if let Some(gui) = gui {
        cmd.env("OMAPASSWD_GUI", dir.path().join(gui));
    }
    let out = cmd.output().unwrap();
    (out, std::fs::read_to_string(&log).unwrap_or_default())
}

#[test]
fn quick_and_tray_open_the_chosen_app() {
    let opened = |args: &[&str], choice, next, gui| cli(args, choice, next, gui).1;
    assert_eq!(opened(&["quick"], "current", Some("exit 0"), None), "omapasswd-gui --quick\n");
    assert_eq!(opened(&["quick"], "next", None, None), "omapasswd-gui --quick\n", "não instalado");
    assert_eq!(opened(&["quick"], "next", Some("exit 0"), None), "omapasswd-next --quick\n");
    assert_eq!(opened(&["tray"], "next", Some("exit 0"), None), "omapasswd-next --tray\n");
    assert_eq!(opened(&["tray"], "current", Some("exit 0"), None), "omapasswd-gui --tray\n");
    assert_eq!(opened(&["quick"], "next", Some("exit 0"), Some("outro-gui")), "outro-gui --quick\n");
}

#[test]
fn a_new_app_that_fails_to_start_gives_way_to_the_current_one() {
    let (out, log) = cli(&["quick"], "next", Some("exit 3"), None);
    assert!(out.status.success());
    assert_eq!(log, "omapasswd-next --quick\nomapasswd-gui --quick\n");
    // Morto por um sinal, como num pânico.
    let (_, log) = cli(&["tray"], "next", Some("kill -ABRT $$"), None);
    assert_eq!(log, "omapasswd-next --tray\nomapasswd-gui --tray --fallback\n");
}

#[tokio::test]
async fn the_cli_role_still_cannot_change_settings() {
    let env = setup(|_| {});
    let mut c = Client::connect(&env.socket, Role::Cli, "terminal").await.unwrap();
    assert!(c.call("settings.set", json!({ "background_app": "next" })).await.is_err());
}
