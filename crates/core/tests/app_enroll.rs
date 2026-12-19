//! Entrada de um dispositivo pelo `omapasswd_core::app`, contra o servidor
//! real em processo: pareamento por QR, Emergency Kit, convite e a entrada
//! atômica do celular pela pasta `.pending`.

use std::path::Path;

use omapasswd_core::app::enroll::{
    self, Committed, FirstAccess, KitQr, Register, account_folders, clean_pending, commit_pending, pending_dir,
};
use omapasswd_core::app::{AccountError, DeviceFile, Error, PlainSealer, device};
use omapasswd_core::crypto::account::{NewAccount, UnlockedAccount};
use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_core::crypto::pairing::{Offer, PairingPayload};
use omapasswd_core::net::SecureClient;
use omapasswd_proto::api::{
    DeviceSummary, PairingCreateRequest, PairingCreateResponse, PairingResponseBody, PairingStatus,
};
use omapasswd_test_support::{self as support, PASSWORD, TestServer};
use secrecy::SecretString;

fn pw(s: &str) -> SecretString {
    SecretString::from(s.to_owned())
}

/// Primeiro acesso com a Secret Key, confirmando a impressão digital como o usuário faria.
async fn enter(
    dir: &Path,
    s: &TestServer,
    email: &str,
    password: &str,
    secret_key: &str,
    kind: &str,
) -> Result<(DeviceFile, UnlockedAccount, SecureClient), AccountError> {
    let req = |fp| FirstAccess {
        server_url: &s.url,
        email,
        password: Box::leak(Box::new(pw(password))),
        secret_key,
        confirmed_fingerprint: fp,
        device_name: "aparelho de teste",
        device_kind: kind,
        second_factor: None,
    };
    let fingerprint = match enroll::first_access(dir, &PlainSealer, req(None)).await {
        Err(AccountError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => return other,
    };
    enroll::first_access(dir, &PlainSealer, req(Some(&fingerprint))).await
}

async fn devices(device: &DeviceFile, unlocked: &UnlockedAccount, client: &SecureClient) -> Vec<DeviceSummary> {
    client
        .http()
        .get(client.url("/v1/devices"))
        .bearer_auth(device.session_token(unlocked).unwrap())
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

/// Um "desktop" já logado na conta.
async fn desktop(s: &TestServer, email: &str, new: &NewAccount) -> (DeviceFile, UnlockedAccount, SecureClient) {
    let dir = tempfile::tempdir().unwrap().keep();
    enter(&dir, s, email, PASSWORD, new.secret_key.to_display().as_ref(), "desktop").await.unwrap()
}

/// O lado logado do pareamento (no produto, o `pair.start` do daemon): cria a
/// oferta, espera o pedido do aparelho novo e responde com a carga.
async fn offer_pairing(device: &DeviceFile, unlocked: &UnlockedAccount, client: SecureClient) -> String {
    let token = device.session_token(unlocked).unwrap();
    let offer = Offer::create().unwrap();
    let created: PairingCreateResponse = client
        .http()
        .post(client.url("/v1/pairings"))
        .bearer_auth(&token)
        .json(&PairingCreateRequest { offer: offer.public_key().as_bytes().to_vec() })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let qr = offer.qr(&device.server_url, &created.pairing_id).encode().to_string();
    let payload = PairingPayload {
        server_url: device.server_url.clone(),
        email: device.email.clone(),
        account_id: device.account_id.clone(),
        secret_key: device.secret_key.clone(),
        server_identity: Some(device.server_identity.clone()),
    };
    let id = created.pairing_id;
    tokio::spawn(async move {
        let request = loop {
            let st: PairingStatus = client
                .http()
                .get(client.url(&format!("/v1/pairings/{id}")))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(r) = st.request {
                break r;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        };
        let key = offer.accept(&id, &request).unwrap();
        let sealed = Offer::seal_payload(&key, &id, &payload).unwrap();
        client
            .http()
            .post(client.url(&format!("/v1/pairings/{id}/response")))
            .bearer_auth(&token)
            .json(&PairingResponseBody { response: sealed })
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    });
    qr
}

#[tokio::test]
async fn pareamento_por_qr_entra_so_com_a_senha_e_registra_como_celular() {
    let s = support::start().await;
    let new = support::register(&s, "ana@exemplo.com").await;
    let (d, u, c) = desktop(&s, "ana@exemplo.com", &new).await;
    let qr = offer_pairing(&d, &u, c.clone()).await;

    let payload = enroll::pair_join(&qr).await.unwrap();
    assert_eq!(payload.email, "ana@exemplo.com");
    // A impressão digital vem do outro dispositivo: o usuário não confere nada.
    let fingerprint = enroll::payload_fingerprint(&payload).unwrap();
    let phone = tempfile::tempdir().unwrap();
    let (pd, _, _) = enroll::first_access(
        phone.path(),
        &PlainSealer,
        FirstAccess {
            server_url: &payload.server_url,
            email: &payload.email,
            password: &pw(PASSWORD),
            secret_key: &payload.secret_key,
            confirmed_fingerprint: Some(&fingerprint),
            device_name: "Pixel",
            device_kind: "mobile",
            second_factor: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(pd.server_identity, d.server_identity, "a chave fixada é a que o desktop conhece");
    let list = devices(&d, &u, &c).await;
    let phone_entry = list.iter().find(|x| x.device_id == pd.device_id).unwrap();
    assert_eq!((phone_entry.name.as_str(), phone_entry.kind.as_str()), ("Pixel", "mobile"));
}

#[tokio::test]
async fn qr_de_pareamento_expirado_ou_inexistente() {
    let s = support::start().await;
    let new = support::register(&s, "bia@exemplo.com").await;
    let (d, ..) = desktop(&s, "bia@exemplo.com", &new).await;
    // Um QR bem formado para um pareamento que o servidor não conhece (expirou ou foi usado).
    let qr = Offer::create().unwrap().qr(&d.server_url, "pareamento-que-nao-existe").encode().to_string();
    let e = enroll::pair_join(&qr).await.unwrap_err();
    assert!(matches!(e, Error::NotFound(ref m) if m.contains("expirado")), "{e:?}");
    assert!(matches!(enroll::pair_join("qualquer coisa").await, Err(Error::Invalid(_))));
}

#[tokio::test]
async fn emergency_kit_entra_e_senha_errada_nao_registra_dispositivo() {
    let s = support::start().await;
    let new = support::register(&s, "caio@exemplo.com").await;
    let (d, u, c) = desktop(&s, "caio@exemplo.com", &new).await;
    let kit = KitQr::parse(
        &KitQr { server_url: s.url.clone(), email: "caio@exemplo.com".into(), secret_key: d.secret_key.clone() }
            .encode(),
    )
    .unwrap();
    let before = devices(&d, &u, &c).await.len();

    let phone = tempfile::tempdir().unwrap();
    let wrong = enter(phone.path(), &s, &kit.email, "senha errada", &kit.secret_key, "mobile").await;
    assert!(matches!(wrong, Err(AccountError::BadCredentials)), "{:?}", wrong.err());
    assert_eq!(devices(&d, &u, &c).await.len(), before, "senha errada não registra dispositivo");
    assert!(account_folders(phone.path()).is_empty(), "nada é gravado");

    let (pd, ..) = enter(phone.path(), &s, &kit.email, PASSWORD, &kit.secret_key, "mobile").await.unwrap();
    let list = devices(&d, &u, &c).await;
    assert_eq!(list.len(), before + 1);
    assert_eq!(list.iter().find(|x| x.device_id == pd.device_id).unwrap().kind, "mobile");
}

#[test]
fn qr_do_kit_invalido() {
    for bad in
        ["", "omapasswd-kit:1:", "omapasswd-kit:1:a|b", "omapasswd-kit:2:a|b|c", "omapasswd-kit:1:s|e|não-é-chave"]
    {
        assert!(matches!(KitQr::parse(bad), Err(Error::Invalid(_))), "{bad}");
    }
}

#[tokio::test]
async fn convite_cria_conta_pelo_celular_e_convite_invalido_e_recusado() {
    let s = support::start().await;
    let invite = support::invite(&s).await;
    let phone = tempfile::tempdir().unwrap();
    let req = |invite, fp| Register {
        server_url: &s.url,
        invite,
        email: "duda@exemplo.com",
        password: Box::leak(Box::new(pw(PASSWORD))),
        confirmed_fingerprint: fp,
        device_name: "Pixel",
        device_kind: "mobile",
        kdf: KdfParams::FLOOR,
    };
    let fp = match enroll::register(phone.path(), &PlainSealer, req(&invite, None)).await {
        Err(AccountError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => panic!("{:?}", other.err()),
    };
    let bad = enroll::register(phone.path(), &PlainSealer, req("OPI-convite-falso", Some(&fp))).await;
    assert!(matches!(bad, Err(AccountError::InviteRejected)), "{:?}", bad.err());

    let (d, u, c) = enroll::register(phone.path(), &PlainSealer, req(&invite, Some(&fp))).await.unwrap();
    let list = devices(&d, &u, &c).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].kind, "mobile");
}

/// A entrada do celular: tudo em `.pending`, renomeado só no fim.
#[tokio::test]
async fn entrada_atomica_reaproveita_a_mesma_conta_e_troca_outra() {
    let s = support::start().await;
    let ana = support::register(&s, "eva@exemplo.com").await;
    let root = tempfile::tempdir().unwrap();
    let root = root.path();

    // Sobra de uma entrada interrompida: some ao abrir.
    std::fs::create_dir_all(pending_dir(root).join("lixo")).unwrap();
    clean_pending(root).unwrap();
    assert!(!pending_dir(root).exists());

    // Primeira entrada.
    let sk = ana.secret_key.to_display().to_string();
    let (d1, ..) = enter(&pending_dir(root), &s, "eva@exemplo.com", PASSWORD, &sk, "mobile").await.unwrap();
    assert!(account_folders(root).is_empty(), "antes da renomeação, nenhuma conta aparece");
    assert!(device::load_all(root, &PlainSealer).is_empty());
    assert_eq!(commit_pending(root, &d1.account_id, false).unwrap(), Committed::default());
    assert_eq!(account_folders(root), vec![d1.account_id.clone()]);
    assert!(!pending_dir(root).exists());

    // O cofre local ganha dados (o cache.db que precisa sobreviver).
    let cache = root.join(&d1.account_id).join("cache.db");
    std::fs::write(&cache, b"itens cifrados").unwrap();

    // Selagem perdida: nova entrada na mesma conta mantém o cache.db.
    let (d2, ..) = enter(&pending_dir(root), &s, "eva@exemplo.com", PASSWORD, &sk, "mobile").await.unwrap();
    assert_ne!(d2.device_id, d1.device_id, "o servidor registra um dispositivo novo");
    let c = commit_pending(root, &d2.account_id, false).unwrap();
    assert!(c.reused_cache);
    assert_eq!(std::fs::read(&cache).unwrap(), b"itens cifrados");
    assert_eq!(device::load(&root.join(&d2.account_id), &PlainSealer).unwrap().device_id, d2.device_id);

    // Outra conta: sem confirmação nada muda; com confirmação, a antiga some.
    let leo = support::register(&s, "leo@exemplo.com").await;
    let lsk = leo.secret_key.to_display().to_string();
    let (d3, ..) = enter(&pending_dir(root), &s, "leo@exemplo.com", PASSWORD, &lsk, "mobile").await.unwrap();
    assert!(matches!(commit_pending(root, &d3.account_id, false), Err(Error::Invalid(_))));
    assert_eq!(account_folders(root), vec![d1.account_id.clone()]);
    let c = commit_pending(root, &d3.account_id, true).unwrap();
    assert_eq!(c.removed_accounts, vec![d1.account_id.clone()]);
    assert!(!c.reused_cache);
    assert_eq!(account_folders(root), vec![d3.account_id.clone()]);
    assert!(!cache.exists());
}
