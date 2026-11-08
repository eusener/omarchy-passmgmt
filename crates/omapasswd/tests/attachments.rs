//! Anexos sincronizados entre contas que dividem um cofre: o anexo sobe ao
//! servidor cifrado, antes do item; o outro lado baixa, salva uma cópia
//! idêntica e também anexa; remover some nos dois lados; um anexo que o
//! servidor perdeu aparece como ausente, sem quebrar o item.

mod support;

use std::os::unix::fs::PermissionsExt;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

async fn account(s: &support::TestServer, email: &str) -> (tempfile::TempDir, Client) {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), Daemon::new(dir.path().join("data"))));
    let mut c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": email, "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap();
    c.call("sync", json!(null)).await.unwrap();
    (dir, c)
}

async fn item(c: &mut Client, vault: &str, id: &Value) -> Value {
    c.call("get", json!({ "vault": vault, "item": id })).await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn attachments_sync_between_members_of_a_vault() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let (a_dir, mut ana) = account(&s, "ana@exemplo.com").await;
    let (b_dir, mut bia) = account(&s, "bia@exemplo.com").await;

    // Cofre Família, com a Bia podendo gravar.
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

    // A Ana anexa a certidão a uma nota.
    let note = json!({ "title": "Documentos da casa", "data": { "type": "secure_note" } });
    let id = ana.call("item.save", json!({ "vault": vault, "item": note })).await.unwrap()["id"].clone();
    let certidao: Vec<u8> = (0..300_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    let file = a_dir.path().join("certidão de nascimento.pdf");
    std::fs::write(&file, &certidao).unwrap();
    let added = ana.call("attachment.add", json!({ "vault": vault, "item": id, "path": file })).await.unwrap();
    assert_eq!(added["size"], json!(300_000));
    let got = item(&mut ana, &vault, &id).await;
    assert_eq!(got["item"]["attachments"][0]["file_name"], json!("certidão de nascimento.pdf"));
    assert_eq!(got["item"]["attachments"][0]["mime_type"], json!("application/pdf"));
    assert_eq!(got["missing_attachments"], json!([]));
    ana.call("sync", json!(null)).await.unwrap();

    // No servidor, só o envelope cifrado.
    let att_id = added["id"].as_str().unwrap().to_owned();
    {
        let db = s.pool.get().await.unwrap();
        let row = db.query_one("SELECT data FROM attachments WHERE attachment_id = $1", &[&att_id]).await.unwrap();
        let data: Vec<u8> = row.get(0);
        assert!(data.len() >= certidao.len());
        assert!(!data.windows(64).any(|w| w == &certidao[1000..1064]), "anexo em claro no servidor");
    }

    // A Bia recebe o item e o anexo, e salva uma cópia idêntica.
    bia.call("sync", json!(null)).await.unwrap();
    let got = item(&mut bia, &vault, &id).await;
    assert_eq!(got["missing_attachments"], json!([]));
    let copy = b_dir.path().join("saida/certidão.pdf");
    bia.call("attachment.save", json!({ "vault": vault, "item": id, "attachment": att_id, "path": copy }))
        .await
        .unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), certidao);
    assert_eq!(std::fs::metadata(&copy).unwrap().permissions().mode() & 0o777, 0o600);

    // A Bia anexa outro arquivo; a Ana recebe.
    let foto = b_dir.path().join("planta.png");
    std::fs::write(&foto, b"\x89PNG planta da casa").unwrap();
    let second = bia.call("attachment.add", json!({ "vault": vault, "item": id, "path": foto })).await.unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    ana.call("sync", json!(null)).await.unwrap();
    let got = item(&mut ana, &vault, &id).await;
    assert_eq!(got["item"]["attachments"].as_array().unwrap().len(), 2);
    let back = a_dir.path().join("planta-copia.png");
    ana.call("attachment.save", json!({ "vault": vault, "item": id, "attachment": second["id"], "path": back }))
        .await
        .unwrap();
    assert_eq!(std::fs::read(&back).unwrap(), b"\x89PNG planta da casa");

    // Remover some dos dois lados (o histórico do item guarda a versão anterior).
    ana.call("attachment.remove", json!({ "vault": vault, "item": id, "attachment": att_id })).await.unwrap();
    ana.call("sync", json!(null)).await.unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    let got = item(&mut bia, &vault, &id).await;
    let names: Vec<&Value> = got["item"]["attachments"].as_array().unwrap().iter().map(|a| &a["file_name"]).collect();
    assert_eq!(names, [&json!("planta.png")]);

    // Grande demais: recusado sem ler o arquivo.
    let big = a_dir.path().join("video.mkv");
    std::fs::File::create(&big).unwrap().set_len(51 * 1024 * 1024).unwrap();
    let r = ana.call("attachment.add", json!({ "vault": vault, "item": id, "path": big })).await;
    assert_eq!(code(r), codes::INVALID_PARAMS);

    // Um anexo que o servidor perdeu: o item chega, o anexo aparece como ausente.
    let lost = a_dir.path().join("recibo.txt");
    std::fs::write(&lost, b"recibo").unwrap();
    let lost_id = ana.call("attachment.add", json!({ "vault": vault, "item": id, "path": lost })).await.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ana.call("sync", json!(null)).await.unwrap();
    s.pool.get().await.unwrap().execute("DELETE FROM attachments WHERE attachment_id = $1", &[&lost_id]).await.unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    let got = item(&mut bia, &vault, &id).await;
    assert_eq!(got["missing_attachments"], json!([lost_id]));
    let r = bia
        .call(
            "attachment.save",
            json!({ "vault": vault, "item": id, "attachment": lost_id, "path": b_dir.path().join("x") }),
        )
        .await;
    assert_eq!(code(r), codes::NOT_FOUND);
    // E o sync seguinte não falha por isso.
    let r = bia.call("sync", json!(null)).await.unwrap();
    assert!(r[0].get("error").is_none(), "{r}");

    // O terminal não mexe em anexos.
    let mut cli = Client::connect(&a_dir.path().join("rt/daemon.sock"), Role::Cli, "teste").await.unwrap();
    for m in ["attachment.add", "attachment.save", "attachment.remove"] {
        assert_eq!(code(cli.call(m, json!({})).await), codes::NOT_ALLOWED, "{m}");
    }
}
