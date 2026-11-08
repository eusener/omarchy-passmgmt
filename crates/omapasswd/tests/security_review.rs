//! Revisão de segurança (19.3): o `pg_dump` do servidor, depois de uso real
//! (itens de todos os tipos, anexo, cofre compartilhado, histórico, nome de
//! cofre), não contém nenhum título, senha, nota, usuário, URL, segredo 2FA,
//! nome de arquivo nem conteúdo de anexo em claro. Ficam só os metadados que o
//! modelo de ameaça admite (e-mails, ids, tamanhos, horários).

mod support;

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::Role;
use serde_json::json;
use support::PASSWORD;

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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pg_dump_has_no_plaintext() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let (dir, mut ana) = account(&s, "ana@exemplo.com").await;
    let (_b, mut bia) = account(&s, "bia@exemplo.com").await;
    let personal = ana.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();

    // Valores distintivos, para procurar no dump.
    let secrets = [
        "TituloSecretoDoLogin",
        "SenhaMuitoSecreta-9F3k",
        "SenhaAntigaDoHistorico-7Q",
        "usuario.secreto.ana",
        "site-secreto-exemplo.com.br",
        "JBSWY3DPEHPK3PXPSECRETO",
        "NotaConfidencialDaAna",
        "CofreFamiliaSecreto",
        "NotaDoCofreCompartilhado",
        "certidao-secreta.pdf",
        "ConteudoDoAnexoSecreto",
        "4111111111111111",
        "NumeroDoDocumento123",
    ];
    let login = json!({ "title": secrets[0], "notes": secrets[6], "data": { "type": "login", "username": secrets[3],
                        "password": secrets[2], "urls": [{ "url": format!("https://{}/entrar", secrets[4]) }],
                        "totp": format!("otpauth://totp/Ex:ana?secret={}", secrets[5]) } });
    let id = ana.call("item.save", json!({ "vault": personal, "item": login })).await.unwrap()["id"].clone();
    let mut item =
        ana.call("get", json!({ "vault": personal, "item": id, "reveal": true })).await.unwrap()["item"].clone();
    item["data"]["password"] = json!(secrets[1]);
    ana.call("item.save", json!({ "vault": personal, "item": item })).await.unwrap();
    let card =
        json!({ "title": "Cartão", "data": { "type": "card", "number": secrets[11], "cvv": "123", "holder": "ANA" } });
    ana.call("item.save", json!({ "vault": personal, "item": card })).await.unwrap();
    let identity = json!({ "title": "Documento", "data": { "type": "identity", "document_number": secrets[12] } });
    ana.call("item.save", json!({ "vault": personal, "item": identity })).await.unwrap();
    let file = dir.path().join(secrets[9]);
    std::fs::write(&file, secrets[10].repeat(50)).unwrap();
    ana.call("attachment.add", json!({ "vault": personal, "item": id, "path": file })).await.unwrap();

    let family =
        ana.call("vault.create", json!({ "name": secrets[7] })).await.unwrap()["vault_id"].as_str().unwrap().to_owned();
    ana.call("sync", json!(null)).await.unwrap();
    let fp =
        ana.call("vault.share", json!({ "vault": family, "email": "bia@exemplo.com" })).await.unwrap()["fingerprint"]
            .clone();
    ana.call("vault.share", json!({ "vault": family, "email": "bia@exemplo.com", "fingerprint": fp })).await.unwrap();
    let note = json!({ "title": "Compartilhada", "notes": secrets[8], "data": { "type": "secure_note" } });
    ana.call("item.save", json!({ "vault": family, "item": note })).await.unwrap();
    ana.call("sync", json!(null)).await.unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    let ana_fp = bia.call("shares.pending", json!(null)).await.unwrap()[0]["fingerprint"].clone();
    bia.call("shares.accept", json!({ "vault_id": family, "fingerprint": ana_fp })).await.unwrap();

    // O dump de verdade, como o container de backup faria.
    let db: String = s.pool.get().await.unwrap().query_one("SELECT current_database()", &[]).await.unwrap().get(0);
    let base = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://omapasswd:omapasswd@127.0.0.1:55432/omapasswd".into());
    let url = format!("{}/{db}", base.rsplit_once('/').unwrap().0);
    let out =
        std::process::Command::new("pg_dump").args(["--no-owner", "--data-only", &url]).output().expect("pg_dump");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let dump = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(dump.len() > 10_000, "dump vazio demais");
    // Os bytea saem em hexadecimal no dump: procura também nessa forma.
    for secret in secrets {
        let hex: String = secret.bytes().map(|b| format!("{b:02x}")).collect();
        assert!(!dump.contains(secret), "{secret} em claro no pg_dump");
        assert!(!dump.to_lowercase().contains(&hex), "{secret} em claro (bytea) no pg_dump");
    }
    // Metadado admitido pelo modelo de ameaça: os e-mails das contas.
    assert!(dump.contains("ana@exemplo.com"));
    eprintln!("pg_dump: {} bytes, nenhum dos {} valores em claro", dump.len(), secrets.len());
}
