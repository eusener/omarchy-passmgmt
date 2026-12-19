//! O `Client` do FFI contra o servidor real em processo, com um `SecretStore`
//! em memória no lugar do Keystore.

mod common;

use std::sync::atomic::Ordering;

use common::{MARK, Phone, done_email, enter_kit, kit};
use omapasswd_core::app::enroll::{self, FirstAccess};
use omapasswd_core::app::{AccountError, PlainSealer};
use omapasswd_ffi::{EnterOutcome, FfiError, RegisterRequest, SyncStatus};
use omapasswd_test_support::{self as support, PASSWORD, offer_pairing};
use secrecy::SecretString;

#[tokio::test]
async fn entrar_pelo_kit_selar_travar_e_contar_falhas_entre_aberturas() {
    let s = support::start().await;
    let new = support::register(&s, "kit@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let mut p = Phone::new();
    assert_eq!(p.client.account().unwrap(), None);

    // O QR do Kit e a confirmação da impressão digital.
    let qr = enroll::KitQr { server_url: s.url.clone(), email: "kit@exemplo.com".into(), secret_key: sk.clone() };
    let info = p.client.read_kit_qr(qr.encode()).unwrap();
    assert_eq!((info.email.as_str(), info.secret_key.as_str()), ("kit@exemplo.com", sk.as_str()));
    assert!(matches!(p.client.read_kit_qr("lixo".into()), Err(FfiError::Invalid { .. })));
    let fp = match p.client.clone().enter(kit(&s, "kit@exemplo.com", &sk, PASSWORD, None)).await {
        Err(FfiError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => panic!("{other:?}"),
    };
    assert_eq!(fp, p.client.probe_server(s.url.clone()).await.unwrap());
    assert!(matches!(
        p.client.clone().enter(kit(&s, "kit@exemplo.com", &sk, "errada", Some(fp.clone()))).await,
        Err(FfiError::BadCredentials)
    ));
    assert_eq!(p.client.account().unwrap(), None, "senha errada não grava nada");

    let out = p.client.clone().enter(kit(&s, "kit@exemplo.com", &sk, PASSWORD, Some(fp))).await.unwrap();
    assert_eq!(done_email(&out), "kit@exemplo.com");
    assert!(p.client.is_unlocked().await);
    let account = p.client.account().unwrap().unwrap();
    let stored = std::fs::read(p.dir.path().join("accounts").join(&account.account_id).join("device.json")).unwrap();
    assert!(stored.starts_with(MARK), "o device.json vai selado pelo SecretStore");
    assert!(!String::from_utf8_lossy(&stored).contains(&sk));

    p.client.lock().await;
    assert!(!p.client.is_unlocked().await);
    assert_eq!(p.events.states.lock().unwrap().last(), Some(&SyncStatus::Locked));

    // Três senhas erradas: a quarta espera, mesmo com o app reaberto.
    for _ in 0..3 {
        assert!(matches!(p.client.clone().unlock("errada".into()).await, Err(FfiError::BadCredentials)));
    }
    p.reopen();
    assert!(p.client.unlock_wait_ms().unwrap() > 0);
    assert!(matches!(p.client.clone().unlock(PASSWORD.into()).await, Err(FfiError::TooSoon { .. })));
    tokio::time::sleep(std::time::Duration::from_millis(p.client.unlock_wait_ms().unwrap() + 50)).await;
    assert!(matches!(p.client.clone().unlock("errada".into()).await, Err(FfiError::BadCredentials)));
    let wait = p.client.unlock_wait_ms().unwrap();
    assert!(wait > 1_000, "a espera dobra: {wait}");
    tokio::time::sleep(std::time::Duration::from_millis(wait + 50)).await;
    assert_eq!(p.client.clone().unlock(PASSWORD.into()).await.unwrap(), account);
    assert_eq!(p.client.unlock_wait_ms().unwrap(), 0, "o acerto zera a contagem");

    // Chave do Keystore perdida: o device.json fica ilegível.
    p.client.lock().await;
    p.store.lost.store(true, Ordering::SeqCst);
    assert!(matches!(p.client.account(), Err(FfiError::DeviceUnreadable)));
    assert!(matches!(p.client.clone().unlock(PASSWORD.into()).await, Err(FfiError::DeviceUnreadable)));
    // Entrar de novo pelo Kit reaproveita o cache da mesma conta.
    p.store.lost.store(false, Ordering::SeqCst);
    let out = enter_kit(&p, &s, "kit@exemplo.com", &sk).await;
    assert!(matches!(out, EnterOutcome::Done { reused_cache: true, .. }), "{out:?}");

    p.client.sign_out().await.unwrap();
    assert_eq!(p.client.account().unwrap(), None);
    assert!(!p.client.is_unlocked().await);
}

#[tokio::test]
async fn pareamento_convite_e_troca_de_conta_com_confirmacao() {
    let s = support::start().await;
    let new = support::register(&s, "ana@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();

    // O "desktop" logado mostra o QR; o celular só digita a senha.
    let dir = tempfile::tempdir().unwrap();
    let pw = SecretString::from(PASSWORD);
    let req = |fp| FirstAccess {
        server_url: &s.url,
        email: "ana@exemplo.com",
        password: &pw,
        secret_key: &sk,
        confirmed_fingerprint: fp,
        device_name: "desktop",
        device_kind: "desktop",
        second_factor: None,
    };
    let fp = match enroll::first_access(dir.path(), &PlainSealer, req(None)).await {
        Err(AccountError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => panic!("{:?}", other.err()),
    };
    let (d, u, c) = enroll::first_access(dir.path(), &PlainSealer, req(Some(&fp))).await.unwrap();
    let qr = offer_pairing(&d, &u, c, Vec::new()).await;

    let p = Phone::new();
    let offer = p.client.pair_join(qr).await.unwrap();
    assert_eq!((offer.email.as_str(), offer.fingerprint.as_str()), ("ana@exemplo.com", fp.as_str()));
    assert!(matches!(
        p.client.clone().enter_paired("errada".into(), "Pixel".into()).await,
        Err(FfiError::BadCredentials)
    ));
    let out = p.client.clone().enter_paired(PASSWORD.into(), "Pixel".into()).await.unwrap();
    assert_eq!(done_email(&out), "ana@exemplo.com");
    assert!(matches!(
        p.client.clone().enter_paired(PASSWORD.into(), "Pixel".into()).await,
        Err(FfiError::NotFound { .. })
    ));

    // Convite: outra pessoa no mesmo aparelho pede confirmação.
    // SAFETY: os testes deste arquivo só leem a variável.
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let reg = |invite: String, fingerprint| RegisterRequest {
        server_url: s.url.clone(),
        invite,
        email: "bia@exemplo.com".into(),
        password: PASSWORD.into(),
        fingerprint,
        device_name: "Pixel".into(),
    };
    assert!(matches!(
        p.client.clone().register(reg(support::invite(&s).await, None)).await,
        Err(FfiError::NeedsConfirmation { .. })
    ));
    assert!(matches!(
        p.client.clone().register(reg("convite-falso".into(), Some(fp.clone()))).await,
        Err(FfiError::InviteRejected)
    ));
    let out = p.client.clone().register(reg(support::invite(&s).await, Some(fp.clone()))).await.unwrap();
    assert_eq!(out, EnterOutcome::ReplaceOther { current_email: Some("ana@exemplo.com".into()) });
    assert!(!p.client.is_unlocked().await);
    assert!(matches!(p.client.clone().finish_enter(false).await, Err(FfiError::Invalid { .. })));
    assert_eq!(p.client.account().unwrap().unwrap().email, "ana@exemplo.com", "nada foi apagado");

    // Ana entra de novo pelo Kit (já é dela) e depois Leo substitui com confirmação.
    let leo = support::register(&s, "leo@exemplo.com").await;
    let lsk = leo.secret_key.to_display().to_string();
    let out = enter_kit(&p, &s, "leo@exemplo.com", &lsk).await;
    assert!(matches!(out, EnterOutcome::ReplaceOther { .. }));
    let ana_id = p.client.account().unwrap().unwrap().account_id;
    match p.client.clone().finish_enter(true).await.unwrap() {
        EnterOutcome::Done { account, removed_accounts, reused_cache } => {
            assert_eq!(account.email, "leo@exemplo.com");
            assert_eq!(removed_accounts, vec![ana_id]);
            assert!(!reused_cache);
        }
        other => panic!("{other:?}"),
    }
    assert!(p.client.is_unlocked().await);
    assert_eq!(p.client.account().unwrap().unwrap().email, "leo@exemplo.com");
}

#[tokio::test]
async fn biometria_ativar_destravar_e_desativar() {
    let s = support::start().await;
    let new = support::register(&s, "bio@exemplo.com").await;
    let p = Phone::new();
    enter_kit(&p, &s, "bio@exemplo.com", new.secret_key.to_display().as_ref()).await;

    let st = p.client.biometric_status().unwrap();
    assert!(!st.enabled && !st.password_expired);
    assert!(matches!(p.client.enable_biometric("errada".into()).await, Err(FfiError::BadCredentials)));
    let kek = p.client.enable_biometric(PASSWORD.into()).await.unwrap();
    assert_eq!(kek.len(), 32);
    assert!(p.client.biometric_status().unwrap().enabled);

    p.client.lock().await;
    assert!(matches!(p.client.enable_biometric(PASSWORD.into()).await, Err(FfiError::Locked)));
    assert!(matches!(p.client.clone().unlock_with_kek(vec![0; 3]).await, Err(FfiError::Invalid { .. })));
    assert!(matches!(p.client.clone().unlock_with_kek(vec![7; 32]).await, Err(FfiError::PasswordRequired { .. })));
    p.client.clone().unlock_with_kek(kek.clone()).await.unwrap();
    assert!(p.client.is_unlocked().await);

    p.client.disable_biometric().unwrap();
    p.client.lock().await;
    assert!(matches!(p.client.clone().unlock_with_kek(kek).await, Err(FfiError::PasswordRequired { .. })));
}
