//! Segundo fator para registrar dispositivos: cadastro da chave pelo cliente
//! nativo (clientDataJSON com origem sintética), login recusado sem a
//! asserção e aceito com ela. Também o registro de chaves assinado.

mod common;

use common::{client, register};
use omapasswd_core::crypto::account::{AccountKeyRecord, add_fido2_method, sign_key_record};
use omapasswd_core::crypto::fido::{self, Fido2Method, soft::SoftAuthenticator};
use omapasswd_proto::api::{
    AccountResponse, DeviceInfo, KeyRecordUpdate, LoginRequest, SecondFactorAnswer, SecondFactorChallenge,
    SecondFactorRequire, SecondFactorRequired, SecondFactorStart,
};

const HOST: &str = "senhas.exemplo.com";
const ORIGIN: &str = "https://senhas.exemplo.com";

fn login(email: &str, auth: &[u8], answer: Option<SecondFactorAnswer>) -> LoginRequest {
    LoginRequest {
        email: email.into(),
        auth_secret: auth.to_vec(),
        device: DeviceInfo { name: "notebook novo".into(), kind: "desktop".into() },
        second_factor: answer,
    }
}

#[tokio::test]
async fn new_device_needs_the_security_key_when_required() {
    let s = common::start_with(|mut st| {
        st.public_host = Some(HOST.into());
        st
    })
    .await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let token = &session.session_token;
    let key = SoftAuthenticator::new(Some("1234"));
    let http = client();

    // Cadastro da chave.
    let start: SecondFactorChallenge = http
        .post(format!("{}/v1/account/second-factor/register", s.base))
        .bearer_auth(token)
        .json(&SecondFactorStart { name: "YubiKey".into() })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let (_, rp_id, credential) = fido::register_credential(&key, &start.options, ORIGIN, Some("1234".into())).unwrap();
    assert_eq!(rp_id, HOST);
    let r = http
        .post(format!("{}/v1/account/second-factor/register/finish", s.base))
        .bearer_auth(token)
        .json(&SecondFactorAnswer { challenge_id: start.challenge_id.clone(), credential: credential.clone() })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    // O mesmo desafio não vale de novo.
    let again = http
        .post(format!("{}/v1/account/second-factor/register/finish", s.base))
        .bearer_auth(token)
        .json(&SecondFactorAnswer { challenge_id: start.challenge_id, credential })
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 401);

    let me: AccountResponse =
        http.get(format!("{}/v1/account", s.base)).bearer_auth(token).send().await.unwrap().json().await.unwrap();
    assert_eq!(me.second_factors.len(), 1);
    assert_eq!(me.second_factors[0].name, "YubiKey");
    assert!(!me.require_second_factor);

    let r = http
        .post(format!("{}/v1/account/second-factor/require", s.base))
        .bearer_auth(token)
        .json(&SecondFactorRequire { required: true })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    // Senha e Secret Key certas, sem a chave: recusado, com o desafio.
    let auth = new.auth.expose().to_vec();
    let url = format!("{}/v1/login", s.base);
    let r = http.post(&url).json(&login("eu@exemplo.com", &auth, None)).send().await.unwrap();
    assert_eq!(r.status(), 401);
    let challenge: SecondFactorRequired = r.json().await.unwrap();
    assert_eq!(challenge.error, "second_factor_required");

    // Asserção de outra origem (phishing) ou de outra chave: recusada.
    let wrong_origin =
        fido::answer_challenge(&key, &challenge.options, "https://outro.exemplo.com", Some("1234".into())).unwrap();
    let answer = SecondFactorAnswer { challenge_id: challenge.challenge_id.clone(), credential: wrong_origin };
    let r = http.post(&url).json(&login("eu@exemplo.com", &auth, Some(answer))).send().await.unwrap();
    assert_eq!(r.status(), 401);

    // Com a chave certa: aceito.
    let r = http.post(&url).json(&login("eu@exemplo.com", &auth, None)).send().await.unwrap();
    let challenge: SecondFactorRequired = r.json().await.unwrap();
    let ok = fido::answer_challenge(&key, &challenge.options, ORIGIN, Some("1234".into())).unwrap();
    let answer = SecondFactorAnswer { challenge_id: challenge.challenge_id, credential: ok };
    let r = http.post(&url).json(&login("eu@exemplo.com", &auth, Some(answer))).send().await.unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());

    // Sem chaves, a exigência cai sozinha.
    let id = omapasswd_proto::b64::encode(&me.second_factors[0].credential_id);
    let r = http.delete(format!("{}/v1/account/second-factor/{id}", s.base)).bearer_auth(token).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let r = http.post(&url).json(&login("eu@exemplo.com", &auth, None)).send().await.unwrap();
    assert_eq!(r.status(), 200);
}

#[tokio::test]
async fn key_record_updates_must_be_signed_and_move_forward() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let http = client();
    let url = format!("{}/v1/account/key-record", s.base);
    let method = Fido2Method { credential_id: vec![1; 32], rp_id: HOST.into(), name: "Chave".into(), created_at: 1 };
    let kek = fido::kek(&[9; 32], &new.record.account_id, &method.method_id());
    let next = add_fido2_method(&new.record, &new.unlocked, method, &kek).unwrap();
    let bytes = serde_json::to_vec(&next).unwrap();
    let signature = sign_key_record(&bytes, &new.unlocked.private.sign).unwrap();

    // Assinatura de outros bytes: recusada.
    let forged = KeyRecordUpdate { key_record: serde_json::to_vec(&new.record).unwrap(), signature: signature.clone() };
    let r = http.post(&url).bearer_auth(&session.session_token).json(&forged).send().await.unwrap();
    assert_eq!(r.status(), 400);

    let ok = KeyRecordUpdate { key_record: bytes.clone(), signature: signature.clone() };
    let r = http.post(&url).bearer_auth(&session.session_token).json(&ok).send().await.unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    let me: AccountResponse = http
        .get(format!("{}/v1/account", s.base))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(me.key_record, bytes);
    assert_eq!(me.key_record_signature, Some(signature));

    // Voltar a uma geração anterior não passa, mesmo assinado.
    let mut newer: AccountKeyRecord = next.clone();
    newer.account_key_generation = 5;
    let b = serde_json::to_vec(&newer).unwrap();
    let sig = sign_key_record(&b, &new.unlocked.private.sign).unwrap();
    http.post(&url)
        .bearer_auth(&session.session_token)
        .json(&KeyRecordUpdate { key_record: b, signature: sig })
        .send()
        .await
        .unwrap();
    let older = KeyRecordUpdate {
        key_record: bytes,
        signature: sign_key_record(&serde_json::to_vec(&next).unwrap(), &new.unlocked.private.sign).unwrap(),
    };
    let r = http.post(&url).bearer_auth(&session.session_token).json(&older).send().await.unwrap();
    assert_eq!(r.status(), 409);
}
