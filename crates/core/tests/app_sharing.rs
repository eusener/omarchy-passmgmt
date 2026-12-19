//! Compartilhamento pelo `omapasswd_core::app`, os cenários de "Compartilhar
//! cofre no celular": convidar com conferência da impressão digital, aceitar
//! o recebido, permissão de leitura, mudar permissão, remover membro e a chave
//! do convidado trocada.

use omapasswd_core::app::enroll::{self, FirstAccess};
use omapasswd_core::app::sharing::{self, ShareOutcome};
use omapasswd_core::app::{AccountError, Error, OpenAccount, PlainSealer, unlock_with_password};
use omapasswd_core::crypto::account::{create_account, new_id};
use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_core::sync::{load_contacts, save_contacts};
use omapasswd_core::vault::item::{Item, ItemData};
use omapasswd_core::vault::members::Permission;
use omapasswd_test_support::{self as support, PASSWORD, TestServer};
use secrecy::SecretString;

async fn open(s: &TestServer, email: &str) -> (tempfile::TempDir, OpenAccount) {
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
    (dir, acc)
}

fn note(title: &str) -> Item {
    Item::new(String::new(), title.into(), ItemData::SecureNote, 0)
}

async fn invite(ana: &mut OpenAccount, vault: &str, email: &str, permission: Permission) {
    let fp = match sharing::share(ana, vault, email, permission, None).await.unwrap() {
        ShareOutcome::NeedsConfirmation { fingerprint, .. } => fingerprint,
        other => panic!("primeira vez pede conferência: {other:?}"),
    };
    let out = sharing::share(ana, vault, email, permission, Some(&fp)).await.unwrap();
    assert_eq!(out, ShareOutcome::Shared { email: email.into(), permission });
}

#[tokio::test]
async fn convidar_aceitar_ler_mudar_permissao_e_remover() {
    let s = support::start().await;
    let (_a, mut ana) = open(&s, "ana@exemplo.com").await;
    let (_b, mut bia) = open(&s, "bia@exemplo.com").await;
    let familia = sharing::create_vault(&mut ana, "Família").await.unwrap();

    // Impressão digital errada não compartilha.
    let r = sharing::share(&mut ana, &familia, "bia@exemplo.com", Permission::Read, Some("errada")).await.unwrap();
    assert!(matches!(r, ShareOutcome::NeedsConfirmation { .. }));
    assert!(matches!(
        sharing::share(&mut ana, &familia, "ana@exemplo.com", Permission::Read, None).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        sharing::share(&mut ana, &familia, "ninguem@exemplo.com", Permission::Read, None).await,
        Err(Error::NotFound(_))
    ));
    invite(&mut ana, &familia, "bia@exemplo.com", Permission::Read).await;

    // Bia recebe: o cofre fica pendente até ela conferir quem criou.
    bia.sync().await.unwrap();
    let pending = sharing::pending(&mut bia).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].email, "ana@exemplo.com");
    assert_eq!(pending[0].fingerprint, sharing::own_fingerprint(&ana));
    assert!(matches!(sharing::accept(&mut bia, &familia, "errada").await, Err(Error::Invalid(_))));
    assert_eq!(sharing::accept(&mut bia, &familia, &pending[0].fingerprint).await.unwrap(), 0);
    assert!(bia.store.vault_ids().contains(&familia));

    // Somente leitura: não grava nem localmente.
    assert!(matches!(bia.save_item(&familia, note("x")), Err(Error::ReadOnly(_))));

    let m = sharing::members(&mut ana, &familia).await.unwrap();
    assert!(m.can_manage);
    let emails: Vec<_> = m.members.iter().map(|x| (x.email.as_str(), x.permission)).collect();
    assert_eq!(emails, [("ana@exemplo.com", Permission::Manage), ("bia@exemplo.com", Permission::Read)]);
    let bia_id = m.members[1].account_id.clone();

    sharing::set_permission(&mut ana, &familia, &bia_id, Permission::Write).await.unwrap();
    bia.sync().await.unwrap();
    bia.save_item(&familia, note("Wi-Fi de casa")).unwrap();
    bia.sync().await.unwrap();
    ana.sync().await.unwrap();
    assert!(ana.store.list_items(&familia).unwrap().iter().any(|i| i.title == "Wi-Fi de casa"));
    assert!(!sharing::members(&mut bia, &familia).await.unwrap().can_manage);

    let ana_id = ana.unlocked.account_id.clone();
    assert!(matches!(sharing::remove_member(&mut ana, &familia, &ana_id).await, Err(Error::Invalid(_))));
    sharing::remove_member(&mut ana, &familia, &bia_id).await.unwrap();
    assert_eq!(sharing::members(&mut ana, &familia).await.unwrap().members.len(), 1);
}

#[tokio::test]
async fn chave_do_convidado_trocada_bloqueia_o_compartilhamento() {
    let s = support::start().await;
    let (_a, mut ana) = open(&s, "ana2@exemplo.com").await;
    let (_c, caio) = open(&s, "caio@exemplo.com").await;
    let v1 = sharing::create_vault(&mut ana, "Casa").await.unwrap();
    invite(&mut ana, &v1, "caio@exemplo.com", Permission::Write).await;

    // Ana tinha conferido outra chave para o Caio (o servidor passou a mostrar outra).
    let other = create_account(&new_id().unwrap(), &SecretString::from("x"), KdfParams::FLOOR).unwrap();
    let mut contacts = load_contacts(&ana.store);
    contacts.pin(&caio.unlocked.account_id, "caio@exemplo.com", &other.record.public_keys, 1);
    save_contacts(&ana.store, &contacts).unwrap();

    let v2 = sharing::create_vault(&mut ana, "Viagem").await.unwrap();
    let r = sharing::share(&mut ana, &v2, "caio@exemplo.com", Permission::Write, None).await;
    assert!(matches!(r, Err(Error::KeyChanged(ref m)) if m.contains("mudou")), "{r:?}");
    assert_eq!(sharing::members(&mut ana, &v2).await.unwrap().members.len(), 1, "nada foi compartilhado");
}
