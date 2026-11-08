//! Backup e restauração de Wi-Fi pelo caminho do iwd: o helper de verdade,
//! executado sem pkexec sobre um diretório temporário no lugar de
//! /var/lib/iwd (`OMAPASSWD_WIFI_HELPER` e `OMAPASSWD_IWD_DIR` só existem em
//! builds de depuração). O caminho do NetworkManager está em `wifi_nm.rs`.

mod support;

use std::path::{Path, PathBuf};

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

const CAFE: &str = "Café da Esquina ☕📶";

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

/// O binário do helper, compilado se ainda não estiver em target/.
fn helper_bin() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let bin = exe.parent().unwrap().parent().unwrap().join("omapasswd-wifi-helper");
    if !bin.exists() {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        assert!(
            std::process::Command::new(cargo)
                .args(["build", "-p", "omapasswd-wifi-helper"])
                .status()
                .unwrap()
                .success()
        );
    }
    bin
}

fn hex_name(ssid: &str) -> String {
    format!("={}", ssid.bytes().map(|b| format!("{b:02x}")).collect::<String>())
}

fn set_dir(dir: &Path) {
    unsafe { std::env::set_var("OMAPASSWD_IWD_DIR", dir) };
}

async fn account(s: &support::TestServer, dir: &tempfile::TempDir) -> Client {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    let mut c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "ana@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap();
    c
}

async fn vault_items(c: &mut Client) -> Vec<Value> {
    c.call("wifi.status", json!(null)).await.unwrap()["vault"].as_array().unwrap().clone()
}

async fn password_of(c: &mut Client, item: &Value) -> String {
    let r = c.call("get", json!({ "vault": item["vault_id"], "item": item["id"], "reveal": true })).await.unwrap();
    r["item"]["data"]["password"].as_str().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn iwd_backup_restore_conflicts_and_denied_authorization() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let helper = helper_bin();
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let iwd = dir.path().join("iwd");
    std::fs::create_dir(&iwd).unwrap();
    std::fs::write(iwd.join("Casa.psk"), "[Security]\nPassphrase=senha-da-casa\n").unwrap();
    std::fs::write(
        iwd.join(format!("{}.psk", hex_name(CAFE))),
        "[Security]\nPassphrase=cafezinho123\n\n[Settings]\nHidden=true\n",
    )
    .unwrap();
    std::fs::write(iwd.join("Visitantes.open"), "").unwrap();
    std::fs::write(iwd.join("Empresa.8021x"), "[Security]\nEAP-Method=PEAP\n").unwrap();
    set_dir(&iwd);
    unsafe { std::env::set_var("OMAPASSWD_WIFI_HELPER", &helper) };

    let mut c = account(&s, &dir).await;
    c.call("sync", json!(null)).await.unwrap();
    let personal = c.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();

    // A lista do sistema, ainda sem nada no cofre.
    let st = c.call("wifi.status", json!(null)).await.unwrap();
    assert_eq!(st["backend"], json!("iwd"));
    let ssids: Vec<&str> = st["system"].as_array().unwrap().iter().map(|n| n["ssid"].as_str().unwrap()).collect();
    assert_eq!(ssids, ["Café da Esquina ☕📶", "Casa", "Visitantes"]);
    assert!(st["system"].as_array().unwrap().iter().all(|n| n["in_vault"] == json!(false)));
    assert!(st["system"].as_array().unwrap().iter().all(|n| n.get("password").is_none()), "sem senhas na lista");

    // Backup: três itens, com o SSID exato e a senha.
    let r = c.call("wifi.backup", json!({ "vault": personal, "ssids": [CAFE, "Casa", "Visitantes"] })).await.unwrap();
    assert_eq!(r["created"].as_array().unwrap().len(), 3, "{r}");
    let items = vault_items(&mut c).await;
    let cafe = items.iter().find(|i| i["ssid"] == json!(CAFE)).unwrap().clone();
    assert_eq!(cafe["hidden"], json!(true));
    assert_eq!(cafe["on_system"], json!(true));
    assert_eq!(password_of(&mut c, &cafe).await, "cafezinho123");

    // De novo: nada muda. Com a senha trocada no sistema: atualiza, sem duplicar.
    let r = c.call("wifi.backup", json!({ "vault": personal, "ssids": [CAFE, "Casa", "Visitantes"] })).await.unwrap();
    assert_eq!(r["unchanged"].as_array().unwrap().len(), 3, "{r}");
    std::fs::write(iwd.join("Casa.psk"), "[Security]\nPassphrase=senha-nova-da-casa\n").unwrap();
    let r = c.call("wifi.backup", json!({ "vault": personal, "ssids": ["Casa"] })).await.unwrap();
    assert_eq!(r["updated"], json!(["Casa"]));
    let items = vault_items(&mut c).await;
    assert_eq!(items.len(), 3);
    let casa = items.iter().find(|i| i["ssid"] == json!("Casa")).unwrap().clone();
    assert_eq!(password_of(&mut c, &casa).await, "senha-nova-da-casa");

    // Máquina nova: restaura tudo num diretório vazio.
    let fresh = dir.path().join("iwd-novo");
    set_dir(&fresh);
    let refs: Vec<Value> = items.iter().map(|i| json!({ "vault_id": i["vault_id"], "id": i["id"] })).collect();
    let r = c.call("wifi.restore", json!({ "items": refs })).await.unwrap();
    assert_eq!(r["written"].as_array().unwrap().len(), 3, "{r}");
    let cafe_file = std::fs::read_to_string(fresh.join(format!("{}.psk", hex_name(CAFE)))).unwrap();
    assert_eq!(cafe_file, "[Security]\nPassphrase=cafezinho123\n\n[Settings]\nHidden=true\nAutoConnect=true\n");
    assert!(fresh.join("Visitantes.open").exists());
    let r = c.call("wifi.restore", json!({ "items": refs })).await.unwrap();
    assert_eq!(r["unchanged"].as_array().unwrap().len(), 3, "{r}");

    // Senha diferente no cofre: pergunta antes de substituir.
    let mut edited =
        c.call("get", json!({ "vault": casa["vault_id"], "item": casa["id"], "reveal": true })).await.unwrap()["item"]
            .clone();
    edited["data"]["password"] = json!("senha-do-cofre");
    c.call("item.save", json!({ "vault": casa["vault_id"], "item": edited })).await.unwrap();
    let casa_ref = json!([{ "vault_id": casa["vault_id"], "id": casa["id"] }]);
    let r = c.call("wifi.restore", json!({ "items": casa_ref })).await.unwrap();
    assert_eq!(r["conflicts"], json!(["Casa"]));
    assert!(std::fs::read_to_string(fresh.join("Casa.psk")).unwrap().contains("senha-nova-da-casa"));
    let r = c.call("wifi.restore", json!({ "items": casa_ref, "replace": ["Casa"] })).await.unwrap();
    assert_eq!(r["written"], json!(["Casa"]));
    assert!(std::fs::read_to_string(fresh.join("Casa.psk")).unwrap().contains("senha-do-cofre"));

    // Conteúdo malicioso no cofre: SSID com ../ fica dentro do diretório, e
    // uma senha com quebra de linha é recusada.
    let evil = |ssid: &str, password: &str| json!({ "title": ssid, "data": { "type": "wifi_network", "ssid": ssid, "security": "wpa_psk", "password": password, "hidden": false } });
    let a = c.call("item.save", json!({ "vault": personal, "item": evil("../../etc/x", "12345678") })).await.unwrap();
    let b = c
        .call("item.save", json!({ "vault": personal, "item": evil("Injeção", "1234\n[IPv4]\nAddress=10.0.0.9") }))
        .await
        .unwrap();
    let r = c.call("wifi.restore", json!({ "items": [a, b] })).await.unwrap();
    assert_eq!(r["written"], json!(["../../etc/x"]));
    assert_eq!(r["rejected"][0]["ssid"], json!("Injeção"));
    assert!(fresh.join(format!("{}.psk", hex_name("../../etc/x"))).exists());
    assert!(!dir.path().join("etc").exists());
    assert!(
        std::fs::read_dir(&fresh)
            .unwrap()
            .all(|e| !std::fs::read_to_string(e.unwrap().path()).unwrap().contains("IPv4"))
    );

    // QR da rede.
    let qr = c.call("wifi.qr", json!({ "vault_id": cafe["vault_id"], "id": cafe["id"] })).await.unwrap();
    assert!(qr["svg"].as_str().unwrap().contains("<svg"));
    assert!(qr.get("text").is_none(), "a senha não sai em texto");

    // Autorização negada (pkexec sai com 126): nada é importado.
    let denied = dir.path().join("negado.sh");
    std::fs::write(&denied, "#!/bin/sh\nexit 126\n").unwrap();
    std::fs::set_permissions(&denied, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let before = vault_items(&mut c).await.len();
    unsafe { std::env::set_var("OMAPASSWD_WIFI_HELPER", &denied) };
    let r = c.call("wifi.backup", json!({ "vault": personal, "ssids": ["Casa"] })).await;
    assert_eq!(code(r), codes::DENIED);
    unsafe { std::env::set_var("OMAPASSWD_WIFI_HELPER", &helper) };
    assert_eq!(vault_items(&mut c).await.len(), before);
}
