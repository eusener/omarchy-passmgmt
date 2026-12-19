//! Watchtower, compartilhamento, dispositivos, Emergency Kit e integridade
//! pelo FFI.

mod common;

use common::{Phone, desktop, enter_kit, fake_hibp};
use omapasswd_core::app::enroll::KitQr;
use omapasswd_ffi::{FfiError, ItemData, ItemRecord, Permission, ShareOutcome};
use omapasswd_test_support::{self as support, PASSWORD};

fn login(vault_id: &str, title: &str, password: &str) -> ItemRecord {
    ItemRecord {
        vault_id: vault_id.into(),
        id: String::new(),
        title: title.into(),
        notes: String::new(),
        favorite: false,
        tags: vec![],
        fields: vec![],
        attachments: vec![],
        created_at: 0,
        updated_at: 0,
        conflict_resolved: false,
        pending: false,
        data: ItemData::Login {
            username: "ana".into(),
            password: password.into(),
            urls: vec![],
            totp: None,
            recovery_codes: vec![],
        },
    }
}

async fn signed_in(s: &support::TestServer, email: &str) -> (Phone, String, String) {
    let new = support::register(s, email).await;
    let sk = new.secret_key.to_display().to_string();
    let p = Phone::new();
    enter_kit(&p, s, email, &sk).await;
    p.client.sync_now().await.unwrap();
    let vault = p.client.vaults().await.unwrap()[0].vault_id.clone();
    (p, vault, sk)
}

#[tokio::test(flavor = "multi_thread")]
async fn watchtower_relatorio_checagem_conferencia_e_ignorar() {
    // SAFETY: só este teste do arquivo lê a variável.
    unsafe { std::env::set_var("OMAPASSWD_HIBP_URL", fake_hibp().await) };
    let s = support::start().await;
    let (p, vault, _) = signed_in(&s, "wt@exemplo.com").await;
    let c = &p.client;
    let banco = c.save_item(login(&vault, "Banco", "senha123")).await.unwrap();
    c.save_item(login(&vault, "Loja", "senha123")).await.unwrap();

    let r = c.watchtower_report(true).await.unwrap();
    assert!(r.breached.is_empty() && r.unchecked == 2 && r.check_due && r.last_check.is_none());
    assert_eq!(r.reused.len(), 1);
    assert_eq!(r.reused[0].items.len(), 2);
    assert_eq!(r.no_2fa.len(), 0, "sem site, não há como saber se tem 2FA");
    assert!(!r.weak.is_empty());

    let r = c.watchtower_check(false).await.unwrap();
    assert_eq!(r.breached.len(), 2);
    assert!(r.breached.iter().all(|b| b.count == 42));
    assert!(r.error.is_none() && r.last_check.is_some() && !r.check_due && r.unchecked == 0);
    assert!(c.watchtower_report(false).await.unwrap().breached.is_empty(), "checagem desligada");

    assert_eq!(c.check_password("senha123".into()).await.unwrap(), 42);
    assert_eq!(c.check_password("uma senha longa e só minha".into()).await.unwrap(), 0);

    c.watchtower_ignore(vault.clone(), banco.id.clone(), true).await.unwrap();
    let r = c.watchtower_report(true).await.unwrap();
    assert!(r.ignored.iter().any(|i| i.id == banco.id));
    assert!(!r.breached.iter().any(|b| b.item.id == banco.id));
    c.watchtower_ignore(vault.clone(), banco.id.clone(), false).await.unwrap();
    assert!(c.watchtower_report(true).await.unwrap().breached.iter().any(|b| b.item.id == banco.id));
}

#[tokio::test(flavor = "multi_thread")]
async fn compartilhar_conferir_aceitar_permissoes_e_remover() {
    let s = support::start().await;
    let (ana, _, _) = signed_in(&s, "ana@exemplo.com").await;
    let (bia, _, _) = signed_in(&s, "bia@exemplo.com").await;

    let familia = ana.client.create_vault("Família".into()).await.unwrap();
    ana.client.rename_vault(familia.clone(), "Casa".into()).await.unwrap();
    ana.client.save_item(login(&familia, "Netflix", "x")).await.unwrap();
    ana.client.sync_now().await.unwrap();
    let fp = match ana.client.share_vault(familia.clone(), "bia@exemplo.com".into(), Permission::Write, None).await {
        Ok(ShareOutcome::NeedsConfirmation { fingerprint, .. }) => fingerprint,
        other => panic!("{other:?}"),
    };
    assert_eq!(fp, bia.client.own_fingerprint().await.unwrap());
    let out =
        ana.client.share_vault(familia.clone(), "bia@exemplo.com".into(), Permission::Write, Some(fp)).await.unwrap();
    assert_eq!(out, ShareOutcome::Shared { email: "bia@exemplo.com".into(), permission: Permission::Write });

    // Bia confere a impressão digital de Ana e aceita.
    bia.client.sync_now().await.unwrap();
    let pending = bia.client.pending_shares().await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].email, "ana@exemplo.com");
    assert!(!pending[0].key_changed);
    assert_eq!(pending[0].fingerprint, ana.client.own_fingerprint().await.unwrap());
    assert!(matches!(
        bia.client.accept_share(familia.clone(), "errada".into()).await,
        Err(FfiError::Invalid { .. } | FfiError::KeyChanged { .. })
    ));
    bia.client.accept_share(familia.clone(), pending[0].fingerprint.clone()).await.unwrap();
    bia.client.sync_now().await.unwrap();
    let v = bia.client.vaults().await.unwrap().into_iter().find(|v| v.vault_id == familia).unwrap();
    assert_eq!(v.name, "Casa");
    assert!(v.shared && !v.read_only);
    assert!(!bia.client.list_items(Some(familia.clone()), "netflix".into(), vec![]).await.unwrap().is_empty());

    // Só leitura: o celular não grava.
    let members = ana.client.vault_members(familia.clone()).await.unwrap();
    assert!(members.can_manage);
    let bia_id = members.members.iter().find(|m| m.email == "bia@exemplo.com").unwrap().account_id.clone();
    ana.client.set_member_permission(familia.clone(), bia_id.clone(), Permission::Read).await.unwrap();
    bia.client.sync_now().await.unwrap();
    assert!(bia.client.vaults().await.unwrap().iter().any(|v| v.vault_id == familia && v.read_only));
    assert!(matches!(bia.client.save_item(login(&familia, "Não pode", "x")).await, Err(FfiError::ReadOnly { .. })));

    ana.client.remove_member(familia.clone(), bia_id).await.unwrap();
    let members = ana.client.vault_members(familia.clone()).await.unwrap();
    assert_eq!(members.members.len(), 1);
    assert!(members.members[0].you && members.members[0].creator);
    assert!(ana.client.promotions().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn dispositivos_kit_e_integridade() {
    let s = support::start().await;
    let (p, _, sk) = signed_in(&s, "dev@exemplo.com").await;
    let (_dd, mut desk) = desktop(&s, "dev@exemplo.com", &sk).await;
    p.client.sync_now().await.unwrap();

    let list = p.client.devices().await.unwrap();
    assert_eq!(list.len(), 3, "quem cadastrou, o desktop e o celular");
    let me = list.iter().find(|d| d.current).unwrap();
    assert_eq!((me.kind.as_str(), me.name.as_str()), ("mobile", "Pixel de teste"));
    assert!(matches!(p.client.revoke_device(me.device_id.clone(), false).await, Err(FfiError::Invalid { .. })));
    let other = desk.device.device_id.clone();
    assert!(list.iter().any(|d| d.device_id == other && d.kind == "desktop"));
    assert!(
        p.client.revoke_device(other.clone(), true).await.unwrap(),
        "perdido: oferece o fluxo de conta comprometida"
    );
    assert!(!p.client.devices().await.unwrap().iter().any(|d| d.device_id == other));
    assert!(desk.sync().await.unwrap_err().revoked);

    // Emergency Kit, só com a senha.
    assert!(matches!(p.client.emergency_kit("errada".into()).await, Err(FfiError::BadCredentials)));
    let kit = p.client.emergency_kit(PASSWORD.into()).await.unwrap();
    assert_eq!((kit.email.as_str(), kit.secret_key.as_str()), ("dev@exemplo.com", sk.as_str()));
    assert_eq!(KitQr::parse(&kit.qr).unwrap().secret_key, sk);
    assert!(!kit.server_fingerprint.is_empty());

    // Integridade: o mesmo código nos dois aparelhos da conta.
    let info = p.client.integrity().await.unwrap();
    assert_eq!(info.vaults.len(), 1);
    let v = &info.vaults[0];
    assert_eq!(v.code.len(), 19);
    assert!(v.fork.is_none() && !v.frozen && v.last_compared.is_none() && v.needs_comparison);
    let desk_codes = omapasswd_core::app::integrity::vaults(&desk, omapasswd_core::app::now_ms());
    assert_eq!(desk_codes[0].code, v.code);
    p.client.lock().await;
    assert!(matches!(p.client.integrity().await, Err(FfiError::Locked)));
}
