//! Sync em segundo plano: uma alteração num daemon chega ao outro em menos
//! de 10 segundos, sem ninguém chamar `sync`, pelo aviso do servidor.

mod support;

use std::time::{Duration, Instant};

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon, syncloop};
use omapasswd_proto::ipc::Role;
use serde_json::{Value, json};
use support::PASSWORD;

async fn account(s: &support::TestServer, email: &str) -> (tempfile::TempDir, Client) {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let mut c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": email, "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap();
    c.call("sync", json!(null)).await.unwrap();
    // Intervalo longo de propósito: o que traz a mudança é o aviso, não o relógio.
    tokio::spawn(syncloop::run(daemon, Duration::from_secs(120)));
    (dir, c)
}

async fn titles(c: &mut Client) -> Vec<Value> {
    c.call("list", json!(null)).await.unwrap().as_array().unwrap().iter().map(|i| i["title"].clone()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_reaches_the_other_daemon_in_seconds() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let (_a, mut ana) = account(&s, "ana@exemplo.com").await;
    let (_b, mut bia) = account(&s, "bia@exemplo.com").await;
    let vault =
        ana.call("vault.create", json!({ "name": "Família" })).await.unwrap()["vault_id"].as_str().unwrap().to_owned();
    ana.call("sync", json!(null)).await.unwrap();
    let fp =
        ana.call("vault.share", json!({ "vault": vault, "email": "bia@exemplo.com" })).await.unwrap()["fingerprint"]
            .clone();
    ana.call(
        "vault.share",
        json!({ "vault": vault, "email": "bia@exemplo.com", "permission": "write", "fingerprint": fp }),
    )
    .await
    .unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    let ana_fp = bia.call("shares.pending", json!(null)).await.unwrap()[0]["fingerprint"].clone();
    bia.call("shares.accept", json!({ "vault_id": vault, "fingerprint": ana_fp })).await.unwrap();
    // Deixa os dois laços se assentarem ouvindo os avisos.
    tokio::time::sleep(Duration::from_secs(1)).await;

    for (forward, title) in [(true, "Senha do portão"), (false, "Alarme")] {
        let (from, to) = if forward { (&mut ana, &mut bia) } else { (&mut bia, &mut ana) };
        let note = json!({ "title": title, "notes": "1234#", "data": { "type": "secure_note" } });
        let start = Instant::now();
        from.call("item.save", json!({ "vault": vault, "item": note })).await.unwrap();
        while !titles(to).await.contains(&json!(title)) {
            assert!(start.elapsed() < Duration::from_secs(10), "{title} não chegou em 10 s");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        eprintln!("{title}: {:?}", start.elapsed());
    }
}
