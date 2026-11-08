//! Backup e restauração com o NetworkManager desta máquina, pelo D-Bus de
//! verdade. Cria redes de teste (prefixo `omapasswd-t`, sem conexão
//! automática) e apaga todas no fim, mesmo se o teste falhar. Fica fora do
//! `just check` por mexer na configuração de rede do sistema:
//!
//!     cargo test -p omapasswd --test wifi_nm -- --ignored

mod support;

use std::process::Command;

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::Role;
use serde_json::{Value, json};
use support::PASSWORD;

const PREFIX: &str = "omapasswd-t";
const CAFE: &str = "omapasswd-t Café ☕📶";
const AGENT: &str = "omapasswd-t-agente";
const OPEN: &str = "omapasswd-t-aberta";

fn nmcli(args: &[&str]) -> String {
    let out = Command::new("nmcli").args(args).output().unwrap();
    assert!(out.status.success(), "nmcli {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Apaga as conexões de teste, pelo UUID (os nomes têm espaço e emoji).
struct Cleanup;
impl Drop for Cleanup {
    fn drop(&mut self) {
        let list = Command::new("nmcli").args(["-t", "-f", "UUID,NAME", "con", "show"]).output().unwrap();
        for line in String::from_utf8_lossy(&list.stdout).lines() {
            if let Some((uuid, name)) = line.split_once(':')
                && name.starts_with(PREFIX)
            {
                let _ = Command::new("nmcli").args(["con", "delete", "uuid", uuid]).output();
            }
        }
    }
}

fn psk_of(name: &str) -> String {
    nmcli(&["-s", "-g", "802-11-wireless-security.psk", "con", "show", "id", name]).trim().to_owned()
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

fn ours(list: &Value) -> Vec<Value> {
    list.as_array().unwrap().iter().filter(|n| n["ssid"].as_str().unwrap().starts_with(PREFIX)).cloned().collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "altera as conexões do NetworkManager do sistema"]
async fn networkmanager_backup_and_restore() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let _cleanup = Cleanup;
    drop(Cleanup);
    let off = ["connection.autoconnect", "no"];
    nmcli(
        &[
            &[
                "con",
                "add",
                "type",
                "wifi",
                "con-name",
                CAFE,
                "ssid",
                CAFE,
                "wifi-sec.key-mgmt",
                "wpa-psk",
                "wifi-sec.psk",
                "cafezinho123",
            ][..],
            &off,
        ]
        .concat(),
    );
    nmcli(
        &[
            &[
                "con",
                "add",
                "type",
                "wifi",
                "con-name",
                AGENT,
                "ssid",
                AGENT,
                "wifi-sec.key-mgmt",
                "wpa-psk",
                "wifi-sec.psk-flags",
                "1",
            ][..],
            &off,
        ]
        .concat(),
    );
    nmcli(&[&["con", "add", "type", "wifi", "con-name", OPEN, "ssid", OPEN][..], &off].concat());

    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = account(&s, &dir).await;
    c.call("sync", json!(null)).await.unwrap();
    let personal = c.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();

    let st = c.call("wifi.status", json!(null)).await.unwrap();
    assert_eq!(st["backend"], json!("networkmanager"));
    let system = ours(&st["system"]);
    assert_eq!(system.len(), 3, "{system:?}");
    let agent = system.iter().find(|n| n["ssid"] == json!(AGENT)).unwrap();
    assert_eq!(agent["available"], json!(false));
    assert_eq!(agent["unavailable_reason"], json!("agent"));

    // A rede com a senha no agente do usuário não vai para o cofre sem senha.
    let r = c.call("wifi.backup", json!({ "vault": personal, "ssids": [CAFE, AGENT, OPEN] })).await.unwrap();
    let mut created: Vec<&str> = r["created"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    created.sort();
    assert_eq!(created, [CAFE, OPEN], "{r}");
    assert_eq!(r["unavailable"][0]["ssid"], json!(AGENT));
    let items = ours(&c.call("wifi.status", json!(null)).await.unwrap()["vault"]);
    assert_eq!(items.len(), 2);
    let cafe = items.iter().find(|i| i["ssid"] == json!(CAFE)).unwrap().clone();

    // Reinstalação: a rede some do sistema e volta do cofre, com o SSID exato.
    nmcli(&["con", "delete", "id", CAFE]);
    let cafe_ref = json!([{ "vault_id": cafe["vault_id"], "id": cafe["id"] }]);
    let r = c.call("wifi.restore", json!({ "items": cafe_ref })).await.unwrap();
    assert_eq!(r["written"], json!([CAFE]), "{r}");
    assert_eq!(nmcli(&["-g", "802-11-wireless.ssid", "con", "show", "id", CAFE]).trim(), CAFE);
    assert_eq!(psk_of(CAFE), "cafezinho123");
    let r = c.call("wifi.restore", json!({ "items": cafe_ref })).await.unwrap();
    assert_eq!(r["unchanged"], json!([CAFE]), "{r}");

    // Senha diferente: só troca depois de confirmar, e mantém a mesma conexão.
    let uuid_before = nmcli(&["-g", "connection.uuid", "con", "show", "id", CAFE]);
    let mut edited =
        c.call("get", json!({ "vault": cafe["vault_id"], "item": cafe["id"], "reveal": true })).await.unwrap()["item"]
            .clone();
    edited["data"]["password"] = json!("senha-do-cofre");
    c.call("item.save", json!({ "vault": cafe["vault_id"], "item": edited })).await.unwrap();
    let r = c.call("wifi.restore", json!({ "items": cafe_ref })).await.unwrap();
    assert_eq!(r["conflicts"], json!([CAFE]), "{r}");
    assert_eq!(psk_of(CAFE), "cafezinho123");
    let r = c.call("wifi.restore", json!({ "items": cafe_ref, "replace": [CAFE] })).await.unwrap();
    assert_eq!(r["written"], json!([CAFE]), "{r}");
    assert_eq!(psk_of(CAFE), "senha-do-cofre");
    assert_eq!(nmcli(&["-g", "connection.uuid", "con", "show", "id", CAFE]), uuid_before);

    // Senha trocada no sistema: o backup atualiza o item, sem duplicar.
    nmcli(&["con", "modify", "id", CAFE, "wifi-sec.psk", "outra-senha-1"]);
    let r = c.call("wifi.backup", json!({ "vault": personal, "ssids": [CAFE] })).await.unwrap();
    assert_eq!(r["updated"], json!([CAFE]), "{r}");
    assert_eq!(ours(&c.call("wifi.status", json!(null)).await.unwrap()["vault"]).len(), 2);
}
