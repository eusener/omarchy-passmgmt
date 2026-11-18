//! Servidor adversário de ponta a ponta, contra clientes reais (daemons). O
//! "servidor malicioso" é quem controla o banco e a chave do servidor: cada
//! caso adultera o PostgreSQL (ou a chave de identidade) e confere que o
//! cliente dá o alerta e que nenhum dado do cofre muda.
//!
//! Casos: injetar época, injetar membro, rollback, omissão, rebaixar a KDF,
//! trocar a chave pública de um membro, bifurcar o cofre entre dois
//! dispositivos (detectado na primeira comparação pela rede local) e trocar a
//! chave de identidade do servidor sem rotação assinada.

mod support;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{lan, server, session::Daemon};
use omapasswd_core::crypto::account::NewAccount;
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::{PASSWORD, TestServer};

struct Node {
    _dir: tempfile::TempDir,
    c: Client,
    lan_addr: std::net::SocketAddr,
}

async fn node(s: &TestServer, email: &str, new: &NewAccount) -> Node {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lan_addr = listener.local_addr().unwrap();
    tokio::spawn(lan::listen_on(daemon, listener));
    let mut c = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    c.call(
        "account.add",
        json!({ "server_url": s.url, "email": email, "password": PASSWORD,
                "secret_key": new.secret_key.to_display().to_string(), "fingerprint": s.identity.fingerprint() }),
    )
    .await
    .unwrap();
    c.call("sync", json!(null)).await.unwrap();
    Node { _dir: dir, c, lan_addr }
}

/// Conta da Ana com dois itens no Pessoal e um cofre Família com uma nota.
struct World {
    s: TestServer,
    ana: NewAccount,
    desktop: Node,
    personal: String,
    family: String,
}

async fn world(s: TestServer) -> World {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let ana = support::register(&s, "ana@exemplo.com").await;
    let personal = ana.personal_vault.vault_id.clone();
    let mut desktop = node(&s, "ana@exemplo.com", &ana).await;
    let login =
        json!({ "title": "GitHub", "data": { "type": "login", "username": "ana", "password": "senha-original-1" } });
    desktop.c.call("item.save", json!({ "vault": personal, "item": login })).await.unwrap();
    let note = json!({ "title": "Nota", "notes": "texto original", "data": { "type": "secure_note" } });
    desktop.c.call("item.save", json!({ "vault": personal, "item": note })).await.unwrap();
    let family = desktop.c.call("vault.create", json!({ "name": "Família" })).await.unwrap()["vault_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let gate = json!({ "title": "Portão", "notes": "1234#", "data": { "type": "secure_note" } });
    desktop.c.call("item.save", json!({ "vault": family, "item": gate })).await.unwrap();
    desktop.c.call("sync", json!(null)).await.unwrap();
    World { s, ana, desktop, personal, family }
}

/// Tudo o que o cliente mostra: itens com segredos, por cofre e título.
async fn snapshot(c: &mut Client) -> Value {
    let mut out = Vec::new();
    for i in c.call("list", json!(null)).await.unwrap().as_array().unwrap() {
        let mut item = c.call("get", json!({ "vault": i["vault_id"], "item": i["id"], "reveal": true })).await.unwrap()
            ["item"]
            .clone();
        item.as_object_mut().unwrap().remove("updated_at");
        out.push(json!({ "vault": i["vault_id"], "item": item }));
    }
    out.sort_by_key(|v| v["item"]["title"].as_str().unwrap().to_owned());
    json!(out)
}

fn sync_error(r: &Value) -> String {
    r.as_array()
        .unwrap()
        .iter()
        .find_map(|a| a.get("error").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_default()
}

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

async fn frozen(c: &mut Client, vault: &str) -> bool {
    let i = c.call("integrity", json!(null)).await.unwrap();
    i[0]["vaults"].as_array().unwrap().iter().any(|v| v["vault_id"] == json!(vault) && v["frozen"] == json!(true))
}

/// Sincroniza, exige o alerta e confere que nada mudou.
async fn expect_alert(w: &mut World, label: &str) -> String {
    let before = snapshot(&mut w.desktop.c).await;
    let r = w.desktop.c.call("sync", json!(null)).await.unwrap();
    let error = sync_error(&r);
    assert!(!error.is_empty(), "{label}: o cliente aceitou sem alerta: {r}");
    assert_eq!(snapshot(&mut w.desktop.c).await, before, "{label}: dados alterados");
    eprintln!("{label}: alerta \"{error}\"");
    error
}

async fn db(w: &World) -> deadpool_postgres::Object {
    w.s.pool.get().await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn injected_epoch_is_rejected() {
    let mut w = world(support::start().await).await;
    // O servidor declara uma época nova e entrega à Ana uma "chave" que ele
    // montou a partir da entrega verdadeira, trocando a época.
    let db = db(&w).await;
    let row = db
        .query_one("SELECT recipient, grant_data FROM vault_grants WHERE vault_id = $1 AND epoch = 0", &[&w.family])
        .await
        .unwrap();
    let (recipient, data): (String, Vec<u8>) = (row.get(0), row.get(1));
    let mut forged: Value = serde_json::from_slice(&data).unwrap();
    forged["epoch"] = json!(1);
    let forged = serde_json::to_vec(&forged).unwrap();
    db.execute(
        "INSERT INTO vault_grants (vault_id, epoch, recipient, grant_data) VALUES ($1, 1, $2, $3)",
        &[&w.family, &recipient, &forged],
    )
    .await
    .unwrap();
    db.execute("UPDATE vaults SET epoch = 1 WHERE vault_id = $1", &[&w.family]).await.unwrap();
    expect_alert(&mut w, "época injetada").await;
    // O cofre fica congelado: nada é cifrado com a chave forjada.
    assert!(frozen(&mut w.desktop.c, &w.family).await);
    let note = json!({ "title": "Depois", "data": { "type": "secure_note" } });
    assert!(w.desktop.c.call("item.save", json!({ "vault": w.family, "item": note })).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn injected_member_is_rejected_and_freezes_the_vault() {
    let mut w = world(support::start().await).await;
    // Uma entrada assinada pela própria Ana, mas de outro cofre, entra no log da Família.
    let db = db(&w).await;
    db.execute(
        "INSERT INTO member_log (vault_id, seq, entry, hash)
         SELECT $1, (SELECT max(seq) + 1 FROM member_log WHERE vault_id = $1), entry, hash
         FROM member_log WHERE vault_id = $2 AND seq = 0",
        &[&w.family, &w.personal],
    )
    .await
    .unwrap();
    expect_alert(&mut w, "membro injetado").await;
    assert!(frozen(&mut w.desktop.c, &w.family).await, "o cofre adulterado fica congelado");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rollback_is_rejected() {
    let mut w = world(support::start().await).await;
    // O servidor "volta no tempo": some a última entrada do log de itens.
    let db = db(&w).await;
    db.execute(
        "DELETE FROM item_log WHERE vault_id = $1 AND seq = (SELECT max(seq) FROM item_log WHERE vault_id = $1)",
        &[&w.personal],
    )
    .await
    .unwrap();
    expect_alert(&mut w, "rollback").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn omission_is_rejected() {
    let mut w = world(support::start().await).await;
    let mut laptop = node(&w.s, "ana@exemplo.com", &w.ana).await;
    // O desktop grava duas notas; o servidor esconde a primeira do notebook.
    for title in ["Primeira", "Segunda"] {
        let n = json!({ "title": title, "data": { "type": "secure_note" } });
        w.desktop.c.call("item.save", json!({ "vault": w.personal, "item": n })).await.unwrap();
    }
    w.desktop.c.call("sync", json!(null)).await.unwrap();
    let db = db(&w).await;
    db.execute(
        "DELETE FROM item_log WHERE vault_id = $1 AND seq = (SELECT max(seq) - 1 FROM item_log WHERE vault_id = $1)",
        &[&w.personal],
    )
    .await
    .unwrap();
    let before = snapshot(&mut laptop.c).await;
    let r = laptop.c.call("sync", json!(null)).await.unwrap();
    let error = sync_error(&r);
    assert!(!error.is_empty(), "omissão aceita pelo notebook: {r}");
    assert_eq!(snapshot(&mut laptop.c).await, before);
    eprintln!("omissão (entrada do meio): alerta \"{error}\"");

    // Quem chega depois também não aceita o log com o começo faltando.
    db.execute("DELETE FROM item_log WHERE vault_id = $1 AND seq = 1", &[&w.personal]).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), Daemon::new(dir.path().join("data"))));
    let mut laptop = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    laptop
        .call(
            "account.add",
            json!({ "server_url": w.s.url, "email": "ana@exemplo.com", "password": PASSWORD,
                    "secret_key": w.ana.secret_key.to_display().to_string(), "fingerprint": w.s.identity.fingerprint() }),
        )
        .await
        .unwrap();
    let r = laptop.call("sync", json!(null)).await.unwrap();
    let error = sync_error(&r);
    assert!(!error.is_empty(), "omissão aceita: {r}");
    assert!(error.contains("integridade"), "{error}");
    assert!(laptop.call("list", json!({ "vault": w.personal })).await.unwrap().as_array().unwrap().is_empty());
    eprintln!("omissão (dispositivo novo): alerta \"{error}\"");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kdf_downgrade_is_refused() {
    let w = world(support::start().await).await;
    // O servidor anuncia parâmetros fracos para quem entra num dispositivo novo.
    db(&w)
        .await
        .execute(
            "UPDATE accounts SET kdf_memory_kib = 8192, kdf_iterations = 1, kdf_parallelism = 1 WHERE email = 'ana@exemplo.com'",
            &[],
        )
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), Daemon::new(dir.path().join("data"))));
    let mut laptop = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    let r = laptop
        .call(
            "account.add",
            json!({ "server_url": w.s.url, "email": "ana@exemplo.com", "password": PASSWORD,
                    "secret_key": w.ana.secret_key.to_display().to_string(), "fingerprint": w.s.identity.fingerprint() }),
        )
        .await;
    let e = r.expect_err("parâmetros abaixo do piso aceitos");
    assert!(format!("{e:?}").contains("abaixo do mínimo"), "{e:?}");
    eprintln!("KDF rebaixada: recusada ({e:?})");
    assert!(laptop.call("accounts", json!(null)).await.unwrap().as_array().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn swapped_public_key_is_caught_before_sharing() {
    let mut w = world(support::start().await).await;
    let bia = support::register(&w.s, "bia@exemplo.com").await;
    let _mallory = support::register(&w.s, "mallory@exemplo.com").await;
    let mut bia_node = node(&w.s, "bia@exemplo.com", &bia).await;
    // A Ana confere a Bia uma vez e compartilha (a chave fica fixada).
    let fp = w.desktop.c.call("vault.share", json!({ "vault": w.family, "email": "bia@exemplo.com" })).await.unwrap()["fingerprint"].clone();
    w.desktop
        .c
        .call(
            "vault.share",
            json!({ "vault": w.family, "email": "bia@exemplo.com", "permission": "read", "fingerprint": fp }),
        )
        .await
        .unwrap();
    // O servidor troca as chaves da Bia pelas da Mallory.
    db(&w)
        .await
        .execute(
            "UPDATE accounts SET key_record = (SELECT key_record FROM accounts WHERE email = 'mallory@exemplo.com')
             WHERE email = 'bia@exemplo.com'",
            &[],
        )
        .await
        .unwrap();
    let before = snapshot(&mut w.desktop.c).await;
    // Compartilhar de novo cifraria a chave do cofre para a Mallory: recusado.
    let r = w
        .desktop
        .c
        .call("vault.share", json!({ "vault": w.personal, "email": "bia@exemplo.com", "fingerprint": fp }))
        .await;
    assert_eq!(code(r), codes::KEY_CHANGED, "a troca de chave passou despercebida");
    let r = w.desktop.c.call("vault.share", json!({ "vault": w.personal, "email": "bia@exemplo.com" })).await;
    assert_eq!(code(r), codes::KEY_CHANGED);
    assert_eq!(snapshot(&mut w.desktop.c).await, before);
    eprintln!("chave pública trocada: KEY_CHANGED");
    // A Bia também nota a própria chave trocada no servidor.
    let r = bia_node.c.call("sync", json!(null)).await.unwrap();
    let error = sync_error(&r);
    assert!(error.contains("chaves públicas"), "a Bia não foi avisada: {r}");
    eprintln!("chave pública trocada (lado da Bia): {error}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_between_two_devices_is_caught_on_the_first_lan_comparison() {
    let mut w = world(support::start().await).await;
    let mut laptop = node(&w.s, "ana@exemplo.com", &w.ana).await;
    // O desktop grava; o servidor esconde a entrada do notebook...
    let a = json!({ "title": "Do desktop", "data": { "type": "secure_note" } });
    w.desktop.c.call("item.save", json!({ "vault": w.personal, "item": a })).await.unwrap();
    w.desktop.c.call("sync", json!(null)).await.unwrap();
    db(&w)
        .await
        .execute(
            "DELETE FROM item_log WHERE vault_id = $1 AND seq = (SELECT max(seq) FROM item_log WHERE vault_id = $1)",
            &[&w.personal],
        )
        .await
        .unwrap();
    // ...e aceita do notebook outra entrada na mesma posição: o cofre bifurca.
    let b = json!({ "title": "Do notebook", "data": { "type": "secure_note" } });
    laptop.c.call("item.save", json!({ "vault": w.personal, "item": b })).await.unwrap();
    let r = laptop.c.call("sync", json!(null)).await.unwrap();
    assert!(sync_error(&r).is_empty(), "o notebook não vê nada de errado sozinho: {r}");
    let before = snapshot(&mut w.desktop.c).await;
    // Primeira comparação pela rede local, antes de qualquer outro sync.
    let r = w.desktop.c.call("lan.compare", json!({ "addr": laptop.lan_addr.to_string() })).await;
    eprintln!("fork: comparação devolveu {r:?}");
    let integrity = w.desktop.c.call("integrity", json!(null)).await.unwrap();
    let v =
        integrity[0]["vaults"].as_array().unwrap().iter().find(|v| v["vault_id"] == json!(w.personal)).unwrap().clone();
    assert!(!v["fork"].is_null(), "fork não detectado: {integrity}");
    // A prova traz as duas cabeças assinadas, do mesmo cofre e log, e diferentes.
    let proof = &v["fork"]["proof"];
    for side in ["mine", "theirs"] {
        assert_eq!(proof[side]["vault_id"], json!(w.personal), "{proof}");
        assert!(proof[side]["signature"].as_str().is_some_and(|s| !s.is_empty()), "{proof}");
    }
    assert_eq!(proof["mine"]["log"], proof["theirs"]["log"]);
    assert_ne!(proof["mine"]["hash"], proof["theirs"]["hash"]);
    assert_eq!(v["frozen"], json!(true));
    assert_eq!(snapshot(&mut w.desktop.c).await, before);
    eprintln!("fork: detectado e congelado, prova {}", v["fork"]);
    // O congelamento vale também para gravações locais.
    let c = json!({ "title": "Mais uma", "data": { "type": "secure_note" } });
    assert!(w.desktop.c.call("item.save", json!({ "vault": w.personal, "item": c })).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn identity_key_swapped_without_signature_is_refused() {
    let key_dir = tempfile::tempdir().unwrap();
    let key = key_dir.path().join("identity.key");
    let mut w = world(support::start_with_identity_file(&key).await).await;
    let old_fp = w.s.identity.fingerprint();
    // Quem invade o servidor troca a chave por outra, sem rotação assinada.
    let other = key_dir.path().join("outra.key");
    omapasswd_server::identity::load_or_create(&other).unwrap();
    std::fs::copy(&other, &key).unwrap();
    w.s.identity.reload();
    let error = expect_alert(&mut w, "chave do servidor trocada").await;
    assert!(!error.is_empty());
    // Um dispositivo novo também não entra com a impressão digital antiga.
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), Daemon::new(dir.path().join("data"))));
    let mut laptop = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    let r = laptop
        .call(
            "account.add",
            json!({ "server_url": w.s.url, "email": "ana@exemplo.com", "password": PASSWORD,
                    "secret_key": w.ana.secret_key.to_display().to_string(), "fingerprint": old_fp }),
        )
        .await;
    assert!(r.is_err(), "dispositivo novo aceitou a chave trocada");
    eprintln!("chave do servidor trocada (dispositivo novo): {r:?}");
}
