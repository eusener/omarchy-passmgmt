//! Desbloqueio por biometria: o envelope persistente da chave de conta.

use omapasswd_core::app::biometric::{self, PASSWORD_MAX_AGE_MS};
use omapasswd_core::app::enroll::{self, FirstAccess};
use omapasswd_core::app::{
    AccountError, DeviceFile, OpenAccount, PlainSealer, after_sync, now_ms, unlock_with_password,
};
use omapasswd_core::crypto::SymmetricKey;
use omapasswd_core::crypto::account::{PASSWORD_METHOD, rotate_account_key, sign_key_record};
use omapasswd_core::crypto::kdf::{self, SecretKey};
use omapasswd_proto::api::KeyRecordUpdate;
use omapasswd_test_support::{self as support, PASSWORD, TestServer};
use secrecy::SecretString;

async fn enter(s: &TestServer, email: &str, sk: &str, kind: &str) -> (tempfile::TempDir, DeviceFile, OpenAccount) {
    let dir = tempfile::tempdir().unwrap();
    let password = SecretString::from(PASSWORD);
    let req = |fp| FirstAccess {
        server_url: &s.url,
        email,
        password: &password,
        secret_key: sk,
        confirmed_fingerprint: fp,
        device_name: kind,
        device_kind: kind,
        second_factor: None,
    };
    let fp = match enroll::first_access(dir.path(), &PlainSealer, req(None)).await {
        Err(AccountError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => panic!("{:?}", other.err()),
    };
    let (device, ..) = enroll::first_access(dir.path(), &PlainSealer, req(Some(&fp))).await.unwrap();
    let mut acc = unlock_with_password(dir.path(), &PlainSealer, &device, &password).unwrap();
    acc.sync().await.unwrap();
    (dir, device, acc)
}

fn required(r: Result<OpenAccount, AccountError>) -> bool {
    matches!(r, Err(AccountError::PasswordRequired(_)))
}

fn reload(dir: &std::path::Path, account_id: &str) -> DeviceFile {
    omapasswd_core::app::device::load(&omapasswd_core::app::device::account_dir(dir, account_id), &PlainSealer).unwrap()
}

#[tokio::test]
async fn ativar_destravar_kek_errada_e_quatorze_dias() {
    let s = support::start().await;
    let new = support::register(&s, "bio@exemplo.com").await;
    let (dir, device, mut acc) = enter(&s, "bio@exemplo.com", new.secret_key.to_display().as_ref(), "mobile").await;
    let id = device.account_id.clone();

    assert!(!biometric::is_enabled(dir.path(), &id));
    assert!(required(biometric::unlock_with_kek(dir.path(), &device, &SymmetricKey::generate().unwrap())));
    assert!(matches!(
        biometric::enable(dir.path(), &PlainSealer, &mut acc, &SecretString::from("errada")),
        Err(AccountError::BadCredentials)
    ));
    let kek = biometric::enable(dir.path(), &PlainSealer, &mut acc, &SecretString::from(PASSWORD)).unwrap();
    assert!(biometric::is_enabled(dir.path(), &id));
    let vault = acc.store.vault_ids()[0].clone();
    drop(acc);

    // Destrava sem rede e sem a senha, e lê o cofre.
    let device = reload(dir.path(), &id);
    let acc = biometric::unlock_with_kek(dir.path(), &device, &kek).unwrap();
    assert!(acc.store.vault_ids().contains(&vault));
    assert_eq!(acc.unlocked.account_id, id);
    drop(acc);

    assert!(
        required(biometric::unlock_with_kek(dir.path(), &device, &SymmetricKey::generate().unwrap())),
        "KEK errada"
    );

    // 14 dias sem a senha: recusa; a senha de novo volta a liberar.
    let mut old = device.clone();
    old.password_used_at = now_ms() - PASSWORD_MAX_AGE_MS;
    assert!(biometric::password_expired(&old, now_ms()));
    assert!(required(biometric::unlock_with_kek(dir.path(), &old, &kek)));
    let mut future = device.clone();
    future.password_used_at = now_ms() + 60_000;
    assert!(required(biometric::unlock_with_kek(dir.path(), &future, &kek)), "relógio para trás");
    let mut fresh = old.clone();
    fresh.password_used_at = now_ms() - PASSWORD_MAX_AGE_MS + 60_000;
    assert!(biometric::unlock_with_kek(dir.path(), &fresh, &kek).is_ok());

    biometric::disable(dir.path(), &id).unwrap();
    biometric::disable(dir.path(), &id).unwrap();
    assert!(required(biometric::unlock_with_kek(dir.path(), &device, &kek)));
}

#[tokio::test]
async fn chave_de_conta_trocada_em_outro_dispositivo() {
    let s = support::start().await;
    let new = support::register(&s, "troca@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, _, desktop) = enter(&s, "troca@exemplo.com", &sk, "desktop").await;
    let (dir, device, mut phone) = enter(&s, "troca@exemplo.com", &sk, "mobile").await;
    let id = device.account_id.clone();
    let kek = biometric::enable(dir.path(), &PlainSealer, &mut phone, &SecretString::from(PASSWORD)).unwrap();
    drop(phone);

    // O desktop troca a chave de conta (como ao trocar a senha) e publica o registro.
    let record = desktop.device.key_record.clone();
    let derived = kdf::derive(
        &SecretString::from(PASSWORD),
        &SecretKey::parse(&sk).unwrap(),
        &record.kdf_salt,
        &record.kdf_params,
        id.as_bytes(),
    )
    .unwrap();
    let (next, _) = rotate_account_key(&record, &desktop.unlocked, &[(PASSWORD_METHOD, &derived.auk)]).unwrap();
    let bytes = serde_json::to_vec(&next).unwrap();
    let signature = sign_key_record(&bytes, &desktop.unlocked.private.sign).unwrap();
    let (client, token) = desktop.ctx().unwrap().client().await.unwrap();
    client
        .http()
        .post(client.url("/v1/account/key-record"))
        .bearer_auth(&token)
        .json(&KeyRecordUpdate { key_record: bytes, signature })
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    // Offline, o envelope ainda abre a chave antiga.
    let device = reload(dir.path(), &id);
    let mut phone = biometric::unlock_with_kek(dir.path(), &device, &kek).unwrap();
    // No primeiro sync, o celular nota a troca e apaga o envelope.
    let _ = phone.sync().await;
    let out = after_sync(dir.path(), &PlainSealer, &mut phone).unwrap();
    assert!(out.key_rotated && out.unlock_changed, "{out:?}");
    assert!(!biometric::is_enabled(dir.path(), &id));
    assert!(required(biometric::unlock_with_kek(dir.path(), &reload(dir.path(), &id), &kek)));
    // Com a senha, o celular abre a chave nova.
    let acc = unlock_with_password(dir.path(), &PlainSealer, &reload(dir.path(), &id), &SecretString::from(PASSWORD))
        .unwrap();
    assert_eq!(acc.device.key_record, next);

    // Um sync sem mudança no registro não mexe na biometria.
    let mut acc = acc;
    biometric::enable(dir.path(), &PlainSealer, &mut acc, &SecretString::from(PASSWORD)).unwrap();
    acc.sync().await.unwrap();
    assert_eq!(after_sync(dir.path(), &PlainSealer, &mut acc).unwrap(), Default::default());
    assert!(biometric::is_enabled(dir.path(), &id));
}
