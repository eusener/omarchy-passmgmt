//! Operações de itens do `omapasswd_core::app` numa conta de verdade:
//! salvar, lixeira e desfazer, revisões, anexos (com a fila offline) e
//! chaves SSH.

use omapasswd_core::app::enroll::{self, FirstAccess};
use omapasswd_core::app::items::{generate_ssh_key, import_ssh_key};
use omapasswd_core::app::{AccountError, Error, OpenAccount, PlainSealer, unlock_with_password};
use omapasswd_core::vault::item::{Item, ItemData, Login, SshKey};
use omapasswd_core::vault::ssh::KeyType;
use omapasswd_core::vault::store::MAX_ATTACHMENT_BYTES;
use omapasswd_test_support::{self as support, PASSWORD, TestServer};
use secrecy::SecretString;

/// Conta registrada no servidor, aberta e sincronizada neste "aparelho".
async fn open(s: &TestServer, email: &str) -> (tempfile::TempDir, OpenAccount, String) {
    let new = support::register(s, email).await;
    let dir = tempfile::tempdir().unwrap();
    let sk = new.secret_key.to_display().to_string();
    let password = SecretString::from(PASSWORD);
    let req = |fp| FirstAccess {
        server_url: &s.url,
        email,
        password: &password,
        secret_key: &sk,
        confirmed_fingerprint: fp,
        device_name: "teste",
        device_kind: "mobile",
        second_factor: None,
    };
    let fp = match enroll::first_access(dir.path(), &PlainSealer, req(None)).await {
        Err(AccountError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => panic!("{:?}", other.err()),
    };
    let (device, ..) = enroll::first_access(dir.path(), &PlainSealer, req(Some(&fp))).await.unwrap();
    let mut acc = unlock_with_password(dir.path(), &PlainSealer, &device, &password).unwrap();
    acc.sync().await.unwrap();
    let vault = acc.store.vault_ids().into_iter().next().expect("cofre Pessoal");
    (dir, acc, vault)
}

fn login(title: &str, password: &str) -> Item {
    Item::new(
        String::new(),
        title.into(),
        ItemData::Login(Login { username: "ana".into(), password: password.into(), ..Default::default() }),
        0,
    )
}

fn pending(acc: &OpenAccount) -> usize {
    acc.store.cache().outbox().unwrap().len()
}

#[tokio::test]
async fn salvar_editar_apagar_desfazer_e_revisao() {
    let s = support::start().await;
    let (_d, mut acc, vault) = open(&s, "itens@exemplo.com").await;

    let saved = acc.save_item(&vault, login("Banco", "senha-1")).unwrap();
    assert!(!saved.id.is_empty() && saved.created_at > 0, "item novo ganha id e data");
    let mut edited = saved.clone();
    edited.title = "Banco do Brasil".into();
    let edited = acc.save_item(&vault, edited).unwrap();
    assert_eq!(edited.id, saved.id);
    assert_eq!(acc.store.get_item(&vault, &saved.id).unwrap().title, "Banco do Brasil");

    assert!(matches!(acc.save_item(&vault, login("  ", "x")), Err(Error::Invalid(_))), "título vazio");
    let mut bad = login("2FA", "x");
    if let ItemData::Login(l) = &mut bad.data {
        l.totp = Some("isto não é otpauth".into());
    }
    assert!(matches!(acc.save_item(&vault, bad), Err(Error::Invalid(_))), "TOTP inválido");

    acc.trash_item(&vault, &saved.id).unwrap();
    assert!(acc.store.get_item(&vault, &saved.id).is_err(), "some da lista");
    assert_eq!(acc.store.trash(&vault).unwrap().len(), 1);
    acc.restore_item(&vault, &saved.id).unwrap(); // "Desfazer"
    assert!(acc.store.get_item(&vault, &saved.id).is_ok());
    assert!(acc.store.trash(&vault).unwrap().is_empty());

    let first_rev = acc.store.history(&vault, &saved.id).unwrap().iter().map(|r| r.rev).min().unwrap();
    acc.restore_revision(&vault, &saved.id, first_rev).unwrap();
    assert_eq!(acc.store.get_item(&vault, &saved.id).unwrap().title, "Banco");

    // Tudo foi para a fila e sobe no sync.
    assert!(pending(&acc) > 0);
    acc.sync().await.unwrap();
    assert_eq!(pending(&acc), 0);
}

#[tokio::test]
async fn anexos_offline_na_fila_ler_remover_e_limite() {
    let s = support::start().await;
    let (_d, mut acc, vault) = open(&s, "anexos@exemplo.com").await;
    let item = acc.save_item(&vault, login("Contrato", "x")).unwrap();
    acc.sync().await.unwrap();
    assert_eq!(pending(&acc), 0);

    // Sem sync no meio: o anexo fica cifrado no aparelho e na fila.
    let r = acc.add_attachment(&vault, &item.id, "contrato.pdf", b"%PDF conteudo").unwrap();
    assert_eq!((r.file_name.as_str(), r.mime_type.as_str(), r.size), ("contrato.pdf", "application/pdf", 13));
    assert!(pending(&acc) > 0, "anexo offline fica na fila");
    let (reference, bytes) = acc.read_attachment(&vault, &item.id, &r.id).unwrap();
    assert_eq!((reference.id.as_str(), bytes.as_slice()), (r.id.as_str(), &b"%PDF conteudo"[..]));
    acc.sync().await.unwrap();
    assert_eq!(pending(&acc), 0, "sobe no próximo sync");

    let too_big = vec![0u8; MAX_ATTACHMENT_BYTES as usize + 1];
    assert!(matches!(acc.add_attachment(&vault, &item.id, "grande.bin", &too_big), Err(Error::Invalid(_))));

    acc.remove_attachment(&vault, &item.id, &r.id).unwrap();
    assert!(acc.store.get_item(&vault, &item.id).unwrap().attachments.is_empty());
    assert!(matches!(acc.read_attachment(&vault, &item.id, &r.id), Err(Error::NotFound(_))));
    assert!(matches!(acc.remove_attachment(&vault, &item.id, &r.id), Err(Error::NotFound(_))));
}

#[tokio::test]
async fn chave_ssh_gerada_e_importada() {
    let s = support::start().await;
    let (_d, mut acc, vault) = open(&s, "ssh@exemplo.com").await;

    let key = generate_ssh_key(KeyType::Ed25519, "ana@notebook".into()).await.unwrap();
    assert!(key.public_key.starts_with("ssh-ed25519 "));
    let generated = acc.save_ssh_key(&vault, None, key.clone()).unwrap();
    assert_eq!(generated.title, "ana@notebook", "sem título, usa o comentário");

    let imported = import_ssh_key(key.private_key.clone(), None).await.unwrap();
    assert_eq!(imported.fingerprint, key.fingerprint);
    let item = acc.save_ssh_key(&vault, Some("Servidor".into()), imported).unwrap();
    let ItemData::SshKey(SshKey { fingerprint, .. }) = &acc.store.get_item(&vault, &item.id).unwrap().data else {
        panic!("tipo errado");
    };
    assert_eq!(fingerprint, &key.fingerprint);

    assert!(matches!(import_ssh_key("não é chave".into(), None).await, Err(Error::Invalid(_))));
}

/// Chave Ed25519 protegida pela senha "segredo" (gerada com `ssh-keygen -N segredo`).
const ENCRYPTED: &str = include_str!("data/ssh-ed25519-encrypted");

#[tokio::test]
async fn chave_ssh_com_senha() {
    assert!(matches!(import_ssh_key(ENCRYPTED.into(), None).await, Err(Error::NeedsPassphrase(_))));
    assert!(matches!(import_ssh_key(ENCRYPTED.into(), Some("errada".into())).await, Err(Error::WrongPassphrase(_))));
    assert!(import_ssh_key(ENCRYPTED.into(), Some("segredo".into())).await.is_ok());
}

/// Cada campo de texto tem o próprio botão de copiar nas telas.
#[tokio::test]
async fn every_text_field_has_a_name_to_copy() {
    let s = support::start().await;
    let (_dir, mut acc, vault) = open(&s, "campos@exemplo.com").await;
    let mut item = login("GitHub", "s3nha");
    item.notes = "uma nota".into();
    if let ItemData::Login(l) = &mut item.data {
        for url in ["github.com", "gist.github.com"] {
            l.urls.push(serde_json::from_value(serde_json::json!({ "url": url })).unwrap());
        }
    }
    let id = acc.save_item(&vault, item).unwrap().id.clone();
    let copy = |acc: &OpenAccount, id: &str, field: &str| acc.field(&vault, id, field).ok();
    assert_eq!(copy(&acc, &id, "url").as_deref(), Some("github.com"));
    assert_eq!(copy(&acc, &id, "url.1").as_deref(), Some("gist.github.com"));
    assert_eq!(copy(&acc, &id, "notes").as_deref(), Some("uma nota"));
    for missing in ["url.2", "url.x", "pin", "nada"] {
        assert_eq!(copy(&acc, &id, missing), None, "{missing}");
    }
    let identity = serde_json::json!({ "type": "identity", "full_name": "Ana", "city": "Recife", "phone": "" });
    let mut item = Item::new(String::new(), "Ana".into(), serde_json::from_value(identity).unwrap(), 0);
    item.notes = String::new();
    let id = acc.save_item(&vault, item).unwrap().id.clone();
    assert_eq!(copy(&acc, &id, "city").as_deref(), Some("Recife"));
    assert_eq!(copy(&acc, &id, "phone"), None, "vazio é o mesmo que ausente");
    assert_eq!(copy(&acc, &id, "notes"), None);
}
