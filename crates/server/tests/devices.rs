//! Chaves de dispositivo certificadas pela conta e revogação sincronizada.

mod common;

use common::{PASSWORD, client, register};
use omapasswd_core::crypto::device::{DeviceCertificate, DeviceRevocation};
use omapasswd_core::crypto::kdf;
use omapasswd_core::crypto::sign::SigningSecretKey;
use omapasswd_proto::api::{
    DeviceCertificateBody, DeviceInfo, DeviceSummary, LoginRequest, RevocationList,
    RevokeDeviceRequest, SessionResponse,
};
use secrecy::SecretString;

#[tokio::test]
async fn revoked_device_key_is_no_longer_accepted_by_the_others() {
    let s = common::start().await;
    let (home, new) = register(&s, "eu@exemplo.com").await;
    let derived = kdf::derive(
        &SecretString::from(PASSWORD),
        &new.secret_key,
        &new.record.kdf_salt,
        &new.record.kdf_params,
        new.record.account_id.as_bytes(),
    )
    .unwrap();
    let laptop: SessionResponse = client()
        .post(format!("{}/v1/login", s.base))
        .json(&LoginRequest {
            email: "eu@exemplo.com".into(),
            auth_secret: derived.auth.expose().to_vec(),
            device: DeviceInfo {
                name: "notebook".into(),
                kind: "desktop".into(),
            },
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let account_id = new.record.account_id.clone();
    let account_sign = &new.unlocked.private.sign;
    let account_pub = new.unlocked.public.sign.clone();

    // Cada dispositivo gera a sua chave e publica o certificado emitido pela conta.
    let mut keys = Vec::new();
    for session in [&home, &laptop] {
        let device_key = SigningSecretKey::generate().unwrap();
        let cert = DeviceCertificate::issue(
            account_sign,
            &account_id,
            &session.device_id,
            &device_key.public_key(),
            1,
        )
        .unwrap();
        let r = client()
            .put(format!(
                "{}/v1/devices/{}/certificate",
                s.base, session.device_id
            ))
            .bearer_auth(&session.session_token)
            .json(&DeviceCertificateBody {
                certificate: serde_json::to_vec(&cert).unwrap(),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        keys.push(device_key);
    }
    // Um dispositivo não publica certificado em nome de outro.
    let r = client()
        .put(format!(
            "{}/v1/devices/{}/certificate",
            s.base, laptop.device_id
        ))
        .bearer_auth(&home.session_token)
        .json(&DeviceCertificateBody {
            certificate: vec![],
        })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);

    let list = |token: String| {
        let url = format!("{}/v1/devices", s.base);
        async move {
            client()
                .get(url)
                .bearer_auth(token)
                .send()
                .await
                .unwrap()
                .json::<Vec<DeviceSummary>>()
                .await
                .unwrap()
        }
    };
    let devices = list(home.session_token.clone()).await;
    let laptop_cert: DeviceCertificate = serde_json::from_slice(
        devices
            .iter()
            .find(|d| d.device_id == laptop.device_id)
            .unwrap()
            .certificate
            .as_ref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        laptop_cert.verify(&account_pub, &account_id, &[]).unwrap(),
        keys[1].public_key()
    );

    // A casa revoga o notebook com uma revogação assinada pela conta.
    let revocation =
        DeviceRevocation::issue(account_sign, &account_id, &laptop.device_id, 2).unwrap();
    let r = client()
        .post(format!("{}/v1/devices/{}/revoke", s.base, laptop.device_id))
        .bearer_auth(&home.session_token)
        .json(&RevokeDeviceRequest {
            lost_or_stolen: false,
            revocation: Some(serde_json::to_vec(&revocation).unwrap()),
        })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    let revs: RevocationList = client()
        .get(format!("{}/v1/devices/revocations", s.base))
        .bearer_auth(&home.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let revs: Vec<DeviceRevocation> = revs
        .revocations
        .iter()
        .map(|b| serde_json::from_slice(b).unwrap())
        .collect();
    assert_eq!(revs.len(), 1, "revogação sincronizada");
    assert!(revs[0].verify(&account_pub).is_ok());
    assert!(
        laptop_cert
            .verify(&account_pub, &account_id, &revs)
            .is_err(),
        "chave revogada recusada"
    );
}
