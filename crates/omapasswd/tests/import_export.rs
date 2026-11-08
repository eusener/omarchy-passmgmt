//! Importação, exportação e backups pelo daemon, contra servidores de teste:
//!
//! - importar com prévia, duplicatas (pular, mesclar, importar) e cancelar,
//!   sem nunca alterar o arquivo de origem;
//! - exportar um `.opwbackup` e restaurá-lo num servidor novo, comparando
//!   itens, anexos e históricos; JSON em claro só com a senha mestra;
//! - backup automático: semanal, no desbloqueio, 8 cópias, verificação,
//!   lembrete de 90 dias e restauração só com senha mestra e Secret Key.

mod support;

use std::io::Write;
use std::path::Path;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{accounts, backups, server, session::Daemon};
use omapasswd_core::backup::{self, Secret};
use omapasswd_core::crypto::kdf::SecretKey;
use omapasswd_core::vault::cache::Cache;
use omapasswd_proto::ipc::{Role, codes};
use secrecy::SecretString;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::PASSWORD;

const DAY: i64 = 24 * 3600 * 1000;

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

struct Setup {
    c: Client,
    daemon: Daemon,
    personal: Value,
    account_id: String,
    data: std::path::PathBuf,
}

async fn account(s: &support::TestServer, dir: &Path) -> Setup {
    let socket = dir.join("rt/daemon.sock");
    let data = dir.join("data");
    let daemon = Daemon::new(data.clone());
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
    let personal = c.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();
    let account_id = c.call("accounts", json!(null)).await.unwrap()[0]["account_id"].as_str().unwrap().to_owned();
    Setup { c, daemon, personal, account_id, data }
}

fn sha(path: &Path) -> Vec<u8> {
    Sha256::digest(std::fs::read(path).unwrap()).to_vec()
}

/// Um `.1pux` pequeno com um login e um anexo.
fn onepux(path: &Path) {
    let data = json!({ "accounts": [{ "vaults": [{ "attrs": { "name": "Pessoal" }, "items": [
        { "uuid": "1", "state": "active", "categoryUuid": "001", "createdAt": 1700000000,
          "details": {
            "loginFields": [{ "value": "ana", "designation": "username" }, { "value": "Ex3mpl0!", "designation": "password" }],
            "sections": [{ "fields": [{ "title": "recibo", "id": "f1",
                "value": { "file": { "fileName": "recibo.txt", "documentId": "d1", "decryptedSize": 13 } } }] }] },
          "overview": { "title": "Loja Exemplo", "url": "https://loja.exemplo.com.br" } },
        { "uuid": "2", "state": "active", "categoryUuid": "101",
          "details": { "sections": [{ "fields": [{ "title": "agência", "id": "branch", "value": { "string": "0001" } }] }] },
          "overview": { "title": "Conta corrente" } }
    ]}]}]});
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("export.data", opts).unwrap();
    zip.write_all(data.to_string().as_bytes()).unwrap();
    zip.start_file("files/d1__recibo.txt", opts).unwrap();
    zip.write_all(b"recibo de 10%").unwrap();
    zip.finish().unwrap();
}

fn kinds(counts: &Value) -> Value {
    counts["by_kind"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn import_with_preview_duplicates_and_cancel() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let Setup { mut c, personal, .. } = account(&s, dir.path()).await;

    // Apple Senhas.
    let apple = dir.path().join("Senhas.csv");
    std::fs::write(
        &apple,
        "Title,URL,Username,Password,Notes,OTPAuth\n\
         GitHub,https://github.com/,ana,gh-senha-1,,otpauth://totp/GitHub:ana?secret=JBSWY3DPEHPK3PXP\n\
         Fórum,https://forum.exemplo.org/,ana,forum-1,conta antiga,\n",
    )
    .unwrap();
    let before = sha(&apple);
    let p = c.call("import.preview", json!({ "path": apple, "vault": personal })).await.unwrap();
    assert_eq!(p["format"], json!("apple_csv"));
    assert_eq!(p["counts"]["total"], json!(2));
    assert_eq!(kinds(&p["counts"]), json!({ "login": 2 }));
    assert_eq!(p["duplicates"], json!([]));
    // Cancelar não grava nada.
    c.call("import.cancel", json!({ "id": p["id"] })).await.unwrap();
    assert_eq!(code(c.call("import.commit", json!({ "id": p["id"], "vault": personal })).await), codes::NOT_FOUND);
    assert_eq!(c.call("list", json!(null)).await.unwrap().as_array().unwrap().len(), 0);

    let p = c.call("import.preview", json!({ "path": apple, "vault": personal })).await.unwrap();
    let r = c.call("import.commit", json!({ "id": p["id"], "vault": personal, "duplicates": "skip" })).await.unwrap();
    assert_eq!(r["created"], json!(2));
    assert_eq!(r["path"], json!(apple));

    // Reimportar com "pular duplicatas": nenhum item novo.
    let p = c.call("import.preview", json!({ "path": apple, "vault": personal })).await.unwrap();
    assert_eq!(p["duplicates"].as_array().unwrap().len(), 2);
    let r = c.call("import.commit", json!({ "id": p["id"], "vault": personal, "duplicates": "skip" })).await.unwrap();
    assert_eq!((r["created"].clone(), r["skipped"].clone()), (json!(0), json!(2)));
    assert_eq!(c.call("list", json!(null)).await.unwrap().as_array().unwrap().len(), 2);
    assert_eq!(sha(&apple), before, "o arquivo importado não pode mudar");

    // Mesclar: a senha nova entra, a anterior fica no histórico.
    let apple2 = dir.path().join("Senhas-2.csv");
    std::fs::write(&apple2, "Title,URL,Username,Password,Notes,OTPAuth\nGitHub,https://github.com/,ana,gh-senha-2,,\n")
        .unwrap();
    let p = c.call("import.preview", json!({ "path": apple2, "vault": personal })).await.unwrap();
    let r = c.call("import.commit", json!({ "id": p["id"], "vault": personal, "duplicates": "merge" })).await.unwrap();
    assert_eq!(r["merged"], json!(1));
    let gh = c.call("search", json!({ "query": "GitHub" })).await.unwrap()[0].clone();
    let item =
        c.call("get", json!({ "vault": personal, "item": gh["id"], "reveal": true })).await.unwrap()["item"].clone();
    assert_eq!(item["data"]["password"], json!("gh-senha-2"));
    assert!(item["data"]["totp"].as_str().unwrap().starts_with("otpauth://"), "a mesclagem mantém o TOTP");
    let history = c.call("history", json!({ "vault": personal, "item": gh["id"] })).await.unwrap();
    assert_eq!(history[0]["item"]["data"]["password"], json!("gh-senha-1"));
    // Importar mesmo assim: cria a cópia.
    let p = c.call("import.preview", json!({ "path": apple2, "vault": personal })).await.unwrap();
    let r = c.call("import.commit", json!({ "id": p["id"], "vault": personal, "duplicates": "import" })).await.unwrap();
    assert_eq!(r["created"], json!(1));

    // CSV genérico: primeiro o cabeçalho e a amostra (senha mascarada), depois o mapeamento.
    let generic = dir.path().join("planilha.csv");
    std::fs::write(&generic, "Nome;Site;Login;Senha;Observação\nRoteador;http://192.168.0.1;admin;r0t3ad0r;sala\n")
        .unwrap();
    let p = c.call("import.preview", json!({ "path": generic, "vault": personal })).await.unwrap();
    assert_eq!(p["needs_mapping"], json!(true));
    assert_eq!(p["headers"], json!(["Nome", "Site", "Login", "Senha", "Observação"]));
    assert_eq!(p["sample"][0][3], json!("••••••"));
    assert_eq!(p["suggested"][4], json!({ "role": "field", "label": "Observação" }));
    let mapping = json!([{ "role": "title" }, { "role": "url" }, { "role": "username" }, { "role": "password" }, { "role": "notes" }]);
    let p = c.call("import.preview", json!({ "path": generic, "vault": personal, "mapping": mapping })).await.unwrap();
    let r = c.call("import.commit", json!({ "id": p["id"], "vault": personal })).await.unwrap();
    assert_eq!(r["created"], json!(1));
    let router = c.call("search", json!({ "query": "Roteador" })).await.unwrap()[0].clone();
    let item = c.call("get", json!({ "vault": personal, "item": router["id"], "reveal": true })).await.unwrap()["item"]
        .clone();
    assert_eq!((item["data"]["password"].clone(), item["notes"].clone()), (json!("r0t3ad0r"), json!("sala")));

    // 1Password: anexo no cofre e categoria sem equivalente listada como nota.
    let pux = dir.path().join("export.1pux");
    onepux(&pux);
    let p = c.call("import.preview", json!({ "path": pux, "vault": personal })).await.unwrap();
    assert_eq!(p["format"], json!("one_pux"));
    assert_eq!(p["counts"]["attachments"], json!(1));
    assert_eq!(p["converted"], json!([{ "title": "Conta corrente", "from": "Conta bancária" }]));
    let r = c.call("import.commit", json!({ "id": p["id"], "vault": personal })).await.unwrap();
    assert_eq!((r["created"].clone(), r["attachments"].clone()), (json!(2), json!(1)));

    // Bitwarden cifrado: recusado com a explicação.
    let bw = dir.path().join("bitwarden.json");
    std::fs::write(&bw, r#"{"encrypted": true, "items": []}"#).unwrap();
    let r = c.call("import.preview", json!({ "path": bw, "vault": personal })).await;
    assert_eq!(code(r), codes::INVALID_PARAMS);

    // Travar descarta a importação pendente.
    let p = c.call("import.preview", json!({ "path": apple, "vault": personal })).await.unwrap();
    c.call("lock", json!(null)).await.unwrap();
    c.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    assert_eq!(code(c.call("import.commit", json!({ "id": p["id"], "vault": personal })).await), codes::NOT_FOUND);

    // O terminal não importa nem exporta.
    let socket = dir.path().join("rt/daemon.sock");
    let mut cli = Client::connect(&socket, Role::Cli, "teste").await.unwrap();
    for m in ["import.preview", "export.backup", "export.json", "backup.restore", "backups.run"] {
        assert_eq!(code(cli.call(m, json!({})).await), codes::NOT_ALLOWED, "{m}");
    }
}

/// Itens comparáveis entre contas: sem ids, datas de gravação nem cofres,
/// com o conteúdo dos anexos no lugar da referência.
fn normalize(doc: &Value) -> Value {
    let files = doc["attachments"].as_object().unwrap();
    let content = |vault: &str, a: &Value| {
        let path = format!("attachments/{vault}/{}", a["id"].as_str().unwrap());
        json!({ "name": a["file_name"], "mime": a["mime_type"], "size": a["size"], "data": files.get(&path).cloned() })
    };
    let item = |vault: &str, i: &Value| {
        let mut i = i.clone();
        let atts: Vec<Value> = i["attachments"].as_array().unwrap().iter().map(|a| content(vault, a)).collect();
        for k in ["id", "updated_at", "attachments"] {
            i.as_object_mut().unwrap().remove(k);
        }
        i["attachments"] = json!(atts);
        i
    };
    let mut vaults: Vec<Value> = doc["accounts"][0]["vaults"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let vid = v["vault_id"].as_str().unwrap();
            let mut items: Vec<Value> = v["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| {
                    let history: Vec<Value> =
                        d["history"].as_array().unwrap().iter().map(|r| item(vid, &r["item"])).collect();
                    json!({ "item": item(vid, &d["item"]), "history": history })
                })
                .collect();
            items.sort_by_key(|i| i["item"]["title"].as_str().unwrap().to_owned());
            json!({ "name": v["name"], "personal": v["personal"], "items": items })
        })
        .collect();
    vaults.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    json!(vaults)
}

async fn export_json(c: &mut Client, path: &Path) -> Value {
    c.call("export.json", json!({ "path": path, "master_password": PASSWORD })).await.unwrap();
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn export_and_restore_on_a_new_server_keeps_items_attachments_and_history() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let Setup { mut c, personal, .. } = account(&s, &dir.path().join("a")).await;

    let pux = dir.path().join("export.1pux");
    onepux(&pux);
    let p = c.call("import.preview", json!({ "path": pux, "vault": personal })).await.unwrap();
    c.call("import.commit", json!({ "id": p["id"], "vault": personal })).await.unwrap();
    // Um login com duas senhas anteriores no histórico.
    let login = json!({ "title": "GitHub", "data": { "type": "login", "username": "ana", "password": "senha-do-github-v1",
                        "urls": [{ "url": "https://github.com" }] } });
    let id = c.call("item.save", json!({ "vault": personal, "item": login })).await.unwrap()["id"].clone();
    for pw in ["senha-do-github-v2", "senha-do-github-v3"] {
        let mut item =
            c.call("get", json!({ "vault": personal, "item": id, "reveal": true })).await.unwrap()["item"].clone();
        item["data"]["password"] = json!(pw);
        c.call("item.save", json!({ "vault": personal, "item": item })).await.unwrap();
    }
    let family = c.call("vault.create", json!({ "name": "Família" })).await.unwrap()["vault_id"].clone();
    let note = json!({ "title": "Senha do portão", "notes": "1234#", "data": { "type": "secure_note" } });
    c.call("item.save", json!({ "vault": family, "item": note })).await.unwrap();
    c.call("sync", json!(null)).await.unwrap();

    // Backup cifrado com senha escolhida.
    let file = dir.path().join("saida/conta.opwbackup");
    assert_eq!(
        code(c.call("export.backup", json!({ "path": file, "password": "curta" })).await),
        codes::INVALID_PARAMS
    );
    let r = c.call("export.backup", json!({ "path": file, "password": "senha do backup 123" })).await.unwrap();
    assert_eq!((r["items"].clone(), r["attachments"].clone()), (json!(4), json!(1)));
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes.starts_with(b"OPWBACKUP"));
    for plain in [&b"GitHub"[..], b"senha-do-github-v3", b"recibo de 10%", "Família".as_bytes()] {
        assert!(!bytes.windows(plain.len()).any(|w| w == plain), "texto em claro no backup");
    }
    assert_eq!(std::fs::read_dir(file.parent().unwrap()).unwrap().count(), 1, "sem arquivos temporários");

    // JSON em claro: só com a senha mestra certa.
    let json_path = dir.path().join("saida/conta.json");
    let r = c.call("export.json", json!({ "path": json_path, "master_password": "errada" })).await;
    assert_eq!(code(r), codes::UNLOCK_FAILED);
    assert!(!json_path.exists());
    let original = export_json(&mut c, &json_path).await;

    // Servidor novo, conta nova, restauração.
    let s2 = support::start().await;
    let Setup { c: mut c2, .. } = account(&s2, &dir.path().join("b")).await;
    assert_eq!(c2.call("backup.inspect", json!({ "path": file })).await.unwrap(), json!({ "kind": "password" }));
    let r = c2.call("backup.restore", json!({ "path": file, "password": "senha errada" })).await;
    assert_eq!(code(r), codes::UNLOCK_FAILED);
    let r = c2.call("backup.restore", json!({ "path": file, "password": "senha do backup 123" })).await.unwrap();
    assert_eq!((r["items"].clone(), r["attachments"].clone()), (json!(4), json!(1)));
    c2.call("sync", json!(null)).await.unwrap();
    let restored = export_json(&mut c2, &dir.path().join("b/restaurado.json")).await;
    assert_eq!(normalize(&restored), normalize(&original));
    // O histórico do login veio inteiro, na ordem.
    let gh = &normalize(&restored)[1]["items"];
    let gh = gh.as_array().unwrap().iter().find(|i| i["item"]["title"] == json!("GitHub")).unwrap();
    let old: Vec<&Value> = gh["history"].as_array().unwrap().iter().map(|h| &h["data"]["password"]).collect();
    assert_eq!(old, [&json!("senha-do-github-v1"), &json!("senha-do-github-v2")]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn automatic_backups_rotate_verify_remind_and_restore_with_the_kit() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let Setup { mut c, daemon, personal, account_id, data } = account(&s, &dir.path().join("a")).await;
    let bk = dir.path().join("backups");
    let mut settings = c.call("settings", json!(null)).await.unwrap();
    settings["backup_dir"] = json!("relativo/nao");
    assert_eq!(code(c.call("settings.set", settings.clone()).await), codes::INVALID_PARAMS);
    settings["backup_dir"] = json!(bk);
    c.call("settings.set", settings).await.unwrap();
    let note = json!({ "title": "Senha do portão", "notes": "1234#", "data": { "type": "secure_note" } });
    c.call("item.save", json!({ "vault": personal, "item": note })).await.unwrap();
    let account_dir = bk.join(&account_id);
    let count = || backups::files(&account_dir).len();

    // Semanal: roda quando vence, e não antes.
    let now = accounts::now_ms();
    assert!(backups::run_if_due(&daemon, now).await);
    assert_eq!(count(), 1);
    assert!(!backups::run_if_due(&daemon, now + 1000).await);
    assert!(backups::run_if_due(&daemon, now + 7 * DAY).await);
    assert_eq!(count(), 2);
    // O arquivo "da semana que vem" tem data futura no nome; fora daqui.
    std::fs::remove_file(backups::files(&account_dir).pop().unwrap()).unwrap();
    c.call("backups.run", json!(null)).await.unwrap();
    let st = c.call("backups.status", json!(null)).await.unwrap();
    assert_eq!(st["dir"], json!(bk));
    assert_eq!(st["accounts"][0]["copies"], json!(2));
    assert_eq!(st["verify_reminder"], json!(false));

    // Só as 8 mais recentes ficam.
    for _ in 0..9 {
        c.call("backups.run", json!(null)).await.unwrap();
    }
    assert_eq!(count(), 8);

    // Verificar: decifra o mais recente em memória.
    let v = c.call("backups.verify", json!(null)).await.unwrap();
    assert_eq!(v[0]["ok"], json!(true), "{v}");
    assert_eq!(v[0]["items"], json!(1));
    let latest = backups::files(&account_dir).pop().unwrap();
    let good = std::fs::read(&latest).unwrap();
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    std::fs::write(&latest, &bad).unwrap();
    let v = c.call("backups.verify", json!(null)).await.unwrap();
    assert_eq!(v[0]["ok"], json!(false));
    std::fs::write(&latest, &good).unwrap();

    // Lembrete: 90 dias sem verificar.
    let cache = Cache::open(&accounts::account_dir(&data, &account_id).join("cache.db")).unwrap();
    cache.set_meta("backup_verified", &(accounts::now_ms() - 91 * DAY).to_le_bytes()).unwrap();
    assert_eq!(c.call("backups.status", json!(null)).await.unwrap()["verify_reminder"], json!(true));

    // Vencido com o cofre travado: roda no próximo desbloqueio.
    cache.set_meta("backup_last", &(accounts::now_ms() - 8 * DAY).to_le_bytes()).unwrap();
    c.call("lock", json!(null)).await.unwrap();
    c.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    let mut waited = 0;
    while backups::files(&account_dir).last() == Some(&latest) && waited < 100 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        waited += 1;
    }
    assert_ne!(backups::files(&account_dir).last(), Some(&latest), "o desbloqueio não fez o backup vencido");
    assert_eq!(count(), 8);

    // Servidor perdido: só o arquivo, a senha mestra e a Secret Key do Kit.
    let kit = c.call("account.kit", json!({ "password": PASSWORD })).await.unwrap();
    let secret_key = SecretKey::parse(kit["secret_key"].as_str().unwrap()).unwrap();
    let file = std::fs::read(backups::files(&account_dir).pop().unwrap()).unwrap();
    assert_eq!(backup::kind(&file).unwrap(), backup::Kind::Kit { account_id: account_id.clone() });
    let master = SecretString::from(PASSWORD);
    let plain = backup::open(&file, Secret::Kit { password: &master, secret_key: &secret_key }).unwrap();
    let contents = backup::unpack(&plain).unwrap();
    assert_eq!(contents.manifest.accounts[0].vaults[0].items[0].item.title, "Senha do portão");
    let other = SecretString::from("outra senha");
    assert!(backup::open(&file, Secret::Kit { password: &other, secret_key: &secret_key }).is_err());

    // Ou só localmente, pelo terminal, sem servidor nem daemon.
    let out = dir.path().join("recuperado.json");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_omapasswd"))
        .args(["backup", "decrypt"])
        .arg(backups::files(&account_dir).pop().unwrap())
        .arg("--out")
        .arg(&out)
        .env("OMAPASSWD_DATA_DIR", dir.path().join("nenhum"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{PASSWORD}\n{}\n", kit["secret_key"].as_str().unwrap()).as_bytes())
        .unwrap();
    let done = child.wait_with_output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let doc: Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(doc["accounts"][0]["vaults"][0]["items"][0]["item"]["title"], json!("Senha do portão"));

    // E num servidor novo, pela GUI: senha mestra e Secret Key, sem outra senha.
    let s2 = support::start().await;
    let Setup { c: mut c2, personal: p2, .. } = account(&s2, &dir.path().join("b")).await;
    let path = backups::files(&account_dir).pop().unwrap();
    let r = c2
        .call("backup.restore", json!({ "path": path, "master_password": PASSWORD, "secret_key": "OP1-errada" }))
        .await;
    assert_eq!(code(r), codes::INVALID_PARAMS);
    let r = c2
        .call("backup.restore", json!({ "path": path, "master_password": PASSWORD, "secret_key": kit["secret_key"] }))
        .await
        .unwrap();
    assert_eq!(r["items"], json!(1));
    let list = c2.call("list", json!(null)).await.unwrap();
    assert!(list.as_array().unwrap().iter().any(|i| i["title"] == json!("Senha do portão") && i["vault_id"] == p2));
}
