//! Cofres compartilhados pelo daemon: criar, conferir a impressão digital,
//! aceitar o compartilhamento recebido, mudar permissão e remover.

mod support;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

async fn daemon(dir: &tempfile::TempDir) -> Client {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    Client::connect(&socket, Role::Gui, "teste").await.unwrap()
}

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

async fn account(s: &support::TestServer, email: &str) -> (tempfile::TempDir, Client) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": email, "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap();
    (dir, c)
}

fn find<'a>(vaults: &'a Value, name: &str) -> Option<&'a Value> {
    vaults.as_array().unwrap().iter().find(|v| v["name"] == json!(name))
}

#[tokio::test]
async fn share_accept_change_permission_and_remove() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let (_a, mut ana) = account(&s, "ana@exemplo.com").await;
    let (_b, mut bia) = account(&s, "bia@exemplo.com").await;

    let created = ana.call("vault.create", json!({ "name": "Família" })).await.unwrap();
    let vault = created["vault_id"].as_str().unwrap().to_owned();
    ana.call("sync", json!(null)).await.unwrap();

    // E-mail sem conta.
    let r = ana.call("vault.share", json!({ "vault": vault, "email": "ninguem@exemplo.com" })).await;
    assert_eq!(code(r), codes::NOT_FOUND);
    // Primeira vez: a impressão digital volta para conferência; errada não compartilha.
    let r = ana.call("vault.share", json!({ "vault": vault, "email": "bia@exemplo.com" })).await.unwrap();
    assert_eq!(r["needs_confirmation"], json!(true));
    let fp = r["fingerprint"].as_str().unwrap().to_owned();
    let again = ana
        .call("vault.share", json!({ "vault": vault, "email": "bia@exemplo.com", "fingerprint": "SHA256:errada" }))
        .await
        .unwrap();
    assert_eq!(again["needs_confirmation"], json!(true));
    let r = ana
        .call(
            "vault.share",
            json!({ "vault": vault, "email": "bia@exemplo.com", "permission": "read", "fingerprint": fp }),
        )
        .await
        .unwrap();
    assert_eq!(r["shared"], json!(true));

    // A Bia vê o compartilhamento pendente com a impressão digital da Ana.
    bia.call("sync", json!(null)).await.unwrap();
    assert!(find(&bia.call("vaults", json!(null)).await.unwrap(), "Família").is_none());
    let pending = bia.call("shares.pending", json!(null)).await.unwrap();
    assert_eq!(pending[0]["email"], json!("ana@exemplo.com"));
    let ana_fp = pending[0]["fingerprint"].as_str().unwrap().to_owned();
    let r = bia.call("shares.accept", json!({ "vault_id": vault, "fingerprint": "SHA256:errada" })).await;
    assert_eq!(code(r), codes::INVALID_PARAMS);
    bia.call("shares.accept", json!({ "vault_id": vault, "fingerprint": ana_fp })).await.unwrap();
    let vaults = bia.call("vaults", json!(null)).await.unwrap();
    let familia = find(&vaults, "Família").expect("cofre aceito aparece com o nome");
    assert_eq!(familia["shared"], json!(true));
    assert_eq!(familia["permission"], json!("read"));
    assert_eq!(bia.call("shares.pending", json!(null)).await.unwrap(), json!([]));
    // Somente leitura: nem a gravação local passa.
    let r = bia.call("create", json!({ "vault": vault, "title": "Nova", "generate_password": true })).await;
    assert_eq!(code(r), codes::DENIED);

    // Membros vistos pelos dois lados.
    let m = bia.call("vault.members", json!({ "vault": vault })).await.unwrap();
    assert_eq!(m["can_manage"], json!(false));
    let emails: Vec<_> = m["members"].as_array().unwrap().iter().map(|x| x["email"].clone()).collect();
    assert_eq!(emails, [json!("ana@exemplo.com"), json!("bia@exemplo.com")]);
    assert_eq!(m["members"][0]["creator"], json!(true));

    // Segunda vez, conta já conferida: compartilha direto (aqui, mudar permissão).
    let bia_id = m["members"][1]["account_id"].as_str().unwrap().to_owned();
    ana.call("vault.set_permission", json!({ "vault": vault, "account_id": bia_id, "permission": "write" }))
        .await
        .unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    assert_eq!(find(&bia.call("vaults", json!(null)).await.unwrap(), "Família").unwrap()["permission"], json!("write"));

    // A Ana não se remove sozinha; remover a Bia tira o cofre dela.
    let ana_id = m["members"][0]["account_id"].as_str().unwrap().to_owned();
    let r = ana.call("vault.remove_member", json!({ "vault": vault, "account_id": ana_id })).await;
    assert_eq!(code(r), codes::INVALID_PARAMS);
    ana.call("vault.remove_member", json!({ "vault": vault, "account_id": bia_id })).await.unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    assert!(find(&bia.call("vaults", json!(null)).await.unwrap(), "Família").is_none());
}

#[tokio::test]
async fn a_swapped_key_for_a_verified_account_stops_the_share() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let (_a, mut ana) = account(&s, "ana@exemplo.com").await;
    let (_b, _bia) = account(&s, "bia@exemplo.com").await;
    let (_c, _caio) = account(&s, "caio@exemplo.com").await;
    let v1 = ana.call("vault.create", json!({ "name": "Casa" })).await.unwrap()["vault_id"].clone();
    let fp = ana.call("vault.share", json!({ "vault": v1, "email": "bia@exemplo.com" })).await.unwrap()["fingerprint"]
        .clone();
    ana.call("vault.share", json!({ "vault": v1, "email": "bia@exemplo.com", "fingerprint": fp })).await.unwrap();

    // O servidor passa a apresentar as chaves do Caio para o e-mail da Bia.
    let db = s.pool.get().await.unwrap();
    let caio: Vec<u8> =
        db.query_one("SELECT key_record FROM accounts WHERE email = 'caio@exemplo.com'", &[]).await.unwrap().get(0);
    db.execute("UPDATE accounts SET key_record = $1 WHERE email = 'bia@exemplo.com'", &[&caio]).await.unwrap();

    let v2 = ana.call("vault.create", json!({ "name": "Trabalho" })).await.unwrap()["vault_id"].clone();
    let r = ana.call("vault.share", json!({ "vault": v2, "email": "bia@exemplo.com" })).await;
    assert_eq!(code(r), codes::KEY_CHANGED);
    let m = ana.call("vault.members", json!({ "vault": v2 })).await.unwrap();
    assert_eq!(m["members"].as_array().unwrap().len(), 1, "nada foi entregue");
}
