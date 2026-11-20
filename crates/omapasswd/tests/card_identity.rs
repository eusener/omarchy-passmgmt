//! Cartão e identidade no daemon: a identidade antiga aparece migrada sem ser
//! reescrita na leitura, e o resumo do cartão usa a bandeira detectada.

mod support;

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_core::vault::item::{Identity, Item, ItemData};
use omapasswd_proto::ipc::Role;
use serde_json::json;
use support::PASSWORD;

async fn setup() -> (Daemon, Client, String, tempfile::TempDir, support::TestServer) {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let mut c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "ana@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap();
    c.call("sync", json!(null)).await.unwrap();
    let vault = c.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].as_str().unwrap().to_owned();
    (daemon, c, vault, dir, s)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn old_identity_shows_migrated_and_is_rewritten_only_on_save() {
    let (daemon, mut c, vault, _dir, _s) = setup().await;
    // Uma identidade gravada por uma versão anterior, direto no armazenamento.
    let old = Item::new(
        "id-antiga".into(),
        "Eu".into(),
        ItemData::Identity(Identity {
            full_name: "Ana".into(),
            document_number: "123.456.789-09".into(),
            ..Default::default()
        }),
        1_700_000_000_000,
    );
    {
        let mut s = daemon.session.lock().await;
        let acc = s.accounts.values_mut().next().unwrap();
        acc.store.save_item(&vault, &old, 1_700_000_000_000).unwrap();
    }
    let stored = |daemon: Daemon| async move {
        let s = daemon.session.lock().await;
        let item = s.accounts.values().next().unwrap().store.get_item(&vault_id(&s), "id-antiga").unwrap();
        let ItemData::Identity(i) = &item.data else { panic!() };
        (i.document_number.clone(), i.cpf.clone())
    };
    fn vault_id(s: &omapasswd::daemon::session::Session) -> String {
        s.accounts.values().next().unwrap().store.vault_ids()[0].clone()
    }

    let got = c.call("get", json!({ "vault": vault, "item": "id-antiga" })).await.unwrap();
    assert_eq!(got["item"]["data"]["cpf"], json!("123.456.789-09"), "{got}");
    assert_eq!(got["item"]["data"]["document_number"], json!(""));
    // Ler não reescreve.
    assert_eq!(stored(daemon.clone()).await, ("123.456.789-09".into(), String::new()));

    // Salvar (a GUI manda o que recebeu) grava a migração.
    c.call("item.save", json!({ "vault": vault, "item": got["item"] })).await.unwrap();
    assert_eq!(stored(daemon.clone()).await, (String::new(), "123.456.789-09".into()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn card_summary_and_hint_use_the_detected_brand() {
    let (_daemon, mut c, vault, _dir, _s) = setup().await;
    let card = json!({ "vault": vault, "item": { "title": "Meu cartão", "data": {
        "type": "card", "holder": "ANA", "number": "4111111111111111", "expiry": "08/2030", "cvv": "123" } } });
    let saved = c.call("item.save", card).await.unwrap();
    let list = c.call("list", json!(null)).await.unwrap();
    let row = list.as_array().unwrap().iter().find(|r| r["id"] == saved["id"]).unwrap().clone();
    assert_eq!(row["detail"], json!("Visa •••• 1111"), "{row}");
    // O detalhe sem revelar traz a bandeira e os últimos dígitos para a prévia.
    let got = c.call("get", json!({ "vault": vault, "item": saved["id"] })).await.unwrap();
    assert_eq!(got["item"]["data"]["number"], json!("••••••"));
    assert_eq!(got["card"], json!({ "brand": "visa", "last4": "1111", "expired": false }), "{got}");
}
