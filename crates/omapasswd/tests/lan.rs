//! Dois daemons da mesma conta comparam as cabeças pela rede local (loopback).

mod support;

use omapasswd::client::Client;
use omapasswd::daemon::{lan, server, session::Daemon};
use omapasswd_core::vault::item::{Item, ItemData};
use omapasswd_proto::ipc::Role;
use serde_json::json;
use support::PASSWORD;

struct Node {
    _dir: tempfile::TempDir,
    daemon: Daemon,
    client: Client,
    lan_addr: std::net::SocketAddr,
}

async fn node(s: &support::TestServer, new: &omapasswd_core::crypto::account::NewAccount) -> Node {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lan_addr = listener.local_addr().unwrap();
    tokio::spawn(lan::listen_on(daemon.clone(), listener));
    let mut client = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    client
        .call(
            "account.add",
            json!({ "server_url": s.url, "email": "eu@exemplo.com", "password": PASSWORD, "secret_key": new.secret_key.to_display().to_string(), "fingerprint": s.identity.fingerprint() }),
        )
        .await
        .unwrap();
    Node { _dir: dir, daemon, client, lan_addr }
}

#[tokio::test]
async fn devices_compare_heads_and_record_consistency() {
    let s = support::start().await;
    let new = support::register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut desktop = node(&s, &new).await;
    let mut laptop = node(&s, &new).await;

    desktop.client.call("sync", json!(null)).await.unwrap();
    {
        let mut sess = desktop.daemon.session.lock().await;
        let acc = sess.accounts.values_mut().next().unwrap();
        acc.store.save_item(&vault, &Item::new("nota".into(), "Nota".into(), ItemData::SecureNote, 1), 1).unwrap();
    }
    desktop.client.call("sync", json!(null)).await.unwrap();
    laptop.client.call("sync", json!(null)).await.unwrap();
    desktop.client.call("sync", json!(null)).await.unwrap();

    // Antes: nunca comparado.
    let before = desktop.client.call("integrity", json!(null)).await.unwrap();
    assert_eq!(before[0]["vaults"][0]["needs_comparison"], json!(true));
    assert_eq!(before[0]["single_device"], json!(false));

    let r = desktop.client.call("lan.compare", json!({ "addr": laptop.lan_addr.to_string() })).await.unwrap();
    assert!(r["compared"].as_u64().unwrap() >= 1, "{r}");

    let after = desktop.client.call("integrity", json!(null)).await.unwrap();
    let v = &after[0]["vaults"][0];
    assert!(v["last_compared"].is_number(), "{after}");
    assert_eq!(v["needs_comparison"], json!(false));
    assert!(v["fork"].is_null());
    // O código curto bate entre os dois.
    let theirs = laptop.client.call("integrity", json!(null)).await.unwrap();
    assert_eq!(v["code"], theirs[0]["vaults"][0]["code"]);
    // O notebook também registrou a comparação.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(
        theirs[0]["vaults"][0]["last_compared"].is_number()
            || laptop.client.call("integrity", json!(null)).await.unwrap()[0]["vaults"][0]["last_compared"].is_number()
    );
}

#[tokio::test]
async fn known_peers_are_compared_automatically_after_a_sync() {
    let s = support::start().await;
    let new = support::register(&s, "eu@exemplo.com").await;
    let mut desktop = node(&s, &new).await;
    let mut laptop = node(&s, &new).await;
    laptop.client.call("sync", json!(null)).await.unwrap();
    // A descoberta já viu o notebook.
    desktop.daemon.session.lock().await.lan.peers = vec![laptop.lan_addr];
    desktop.client.call("sync", json!(null)).await.unwrap();
    let mut compared = false;
    for _ in 0..50 {
        let i = desktop.client.call("integrity", json!(null)).await.unwrap();
        if i[0]["vaults"][0]["last_compared"].is_number() {
            compared = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(compared, "comparação automática depois do sync");
    // Dentro de 15 minutos não compara de novo com o mesmo par.
    assert!(desktop.daemon.session.lock().await.lan.last_compared.contains_key(&laptop.lan_addr.to_string()));
}

#[tokio::test]
async fn unreachable_peer_is_reported_with_the_firewall_hint() {
    let s = support::start().await;
    let new = support::register(&s, "eu@exemplo.com").await;
    let mut desktop = node(&s, &new).await;
    desktop.client.call("sync", json!(null)).await.unwrap();
    // Porta fechada: simula o ufw bloqueando.
    let closed = { tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap() };
    let err = desktop.client.call("lan.compare", json!({ "addr": closed.to_string() })).await.unwrap_err();
    assert!(err.to_string().contains("conectar") || err.to_string().contains("firewall"), "{err}");
    assert!(lan::firewall_hint(47630).starts_with("sudo ufw allow"));
}
