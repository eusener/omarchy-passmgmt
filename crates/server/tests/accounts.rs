//! Cadastro por convite, pré-login, login, sessões e dispositivos.

mod common;

use common::{PASSWORD, client, invite, register, register_request};
use omapasswd_core::crypto::account::{AccountKeyRecord, unlock_with_password};
use omapasswd_core::crypto::kdf;
use omapasswd_proto::api::{
    AccountResponse, DeviceInfo, DeviceSummary, ErrorBody, LoginRequest, PreloginRequest,
    PreloginResponse, RevokeDeviceRequest, SessionResponse,
};
use secrecy::SecretString;

async fn post_register(
    s: &common::TestServer,
    req: &omapasswd_proto::api::RegisterRequest,
) -> reqwest::Response {
    client()
        .post(format!("{}/v1/accounts", s.base))
        .json(req)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn valid_invite_creates_account_once() {
    let s = common::start().await;
    let code = invite(&s, 3600).await;
    let (req, _) = register_request(&code, "Ana@Exemplo.com ");
    let r = post_register(&s, &req).await;
    assert_eq!(r.status(), 200);
    let session: SessionResponse = r.json().await.unwrap();
    assert_eq!(session.account_id, req.account_id);

    // O mesmo convite não serve duas vezes.
    let (again, _) = register_request(&code, "outra@exemplo.com");
    let r = post_register(&s, &again).await;
    assert_eq!(r.status(), 403);
    assert_eq!(r.json::<ErrorBody>().await.unwrap().error, "invalid_invite");
}

#[tokio::test]
async fn expired_or_revoked_invites_are_refused() {
    let s = common::start().await;
    let expired = invite(&s, 0).await;
    let (req, _) = register_request(&expired, "a@exemplo.com");
    assert_eq!(post_register(&s, &req).await.status(), 403);

    let revoked = invite(&s, 3600).await;
    let db = s.pool.get().await.unwrap();
    assert!(
        omapasswd_server::invites::revoke(&db, &revoked)
            .await
            .unwrap()
    );
    let (req, _) = register_request(&revoked, "b@exemplo.com");
    assert_eq!(post_register(&s, &req).await.status(), 403);

    let (req, _) = register_request("OPI-NAOEXISTE", "c@exemplo.com");
    assert_eq!(post_register(&s, &req).await.status(), 403);
}

#[tokio::test]
async fn registration_rejects_weak_kdf_and_duplicate_email() {
    let s = common::start().await;
    let code = invite(&s, 3600).await;
    let (mut req, _) = register_request(&code, "a@exemplo.com");
    req.kdf_params.memory_kib = 1024;
    assert_eq!(post_register(&s, &req).await.status(), 400);
    // O convite não foi consumido por um cadastro inválido.
    let (req, _) = register_request(&code, "a@exemplo.com");
    assert_eq!(post_register(&s, &req).await.status(), 200);

    let code = invite(&s, 3600).await;
    let (dup, _) = register_request(&code, "A@EXEMPLO.COM");
    assert_eq!(post_register(&s, &dup).await.status(), 409);
}

#[tokio::test]
async fn full_login_flow_derives_the_same_keys() {
    let s = common::start().await;
    let (_, new) = register(&s, "eu@exemplo.com").await;

    // Dispositivo novo: pré-login, derivação local, login.
    let pre: PreloginResponse = client()
        .post(format!("{}/v1/prelogin", s.base))
        .json(&PreloginRequest {
            email: "EU@exemplo.com".into(),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pre.account_id, new.record.account_id);
    let params = kdf::KdfParams {
        memory_kib: pre.kdf_params.memory_kib,
        iterations: pre.kdf_params.iterations,
        parallelism: pre.kdf_params.parallelism,
    };
    let salt = kdf::KdfSalt(pre.kdf_salt.clone().try_into().unwrap());
    let derived = kdf::derive(
        &SecretString::from(PASSWORD),
        &new.secret_key,
        &salt,
        &params,
        pre.account_id.as_bytes(),
    )
    .unwrap();

    let login = LoginRequest {
        email: "eu@exemplo.com".into(),
        auth_secret: derived.auth.expose().to_vec(),
        device: DeviceInfo {
            name: "notebook".into(),
            kind: "desktop".into(),
        },
    };
    let r = client()
        .post(format!("{}/v1/login", s.base))
        .json(&login)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let session: SessionResponse = r.json().await.unwrap();

    // Com a sessão, baixa o key_record e destrava localmente.
    let me: AccountResponse = client()
        .get(format!("{}/v1/account", s.base))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let record: AccountKeyRecord = serde_json::from_slice(&me.key_record).unwrap();
    let (unlocked, _) =
        unlock_with_password(&record, &SecretString::from(PASSWORD), &new.secret_key).unwrap();
    assert_eq!(unlocked.public, new.unlocked.public);
}

#[tokio::test]
async fn wrong_secret_and_unknown_email_look_the_same() {
    let s = common::start().await;
    register(&s, "eu@exemplo.com").await;
    let device = DeviceInfo {
        name: "x".into(),
        kind: "cli".into(),
    };
    let wrong = client()
        .post(format!("{}/v1/login", s.base))
        .json(&LoginRequest {
            email: "eu@exemplo.com".into(),
            auth_secret: vec![0; 32],
            device: device.clone(),
        })
        .send()
        .await
        .unwrap();
    let unknown = client()
        .post(format!("{}/v1/login", s.base))
        .json(&LoginRequest {
            email: "ninguem@exemplo.com".into(),
            auth_secret: vec![0; 32],
            device,
        })
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 401);
    assert_eq!(unknown.status(), 401);
    assert_eq!(wrong.text().await.unwrap(), unknown.text().await.unwrap());
}

#[tokio::test]
async fn prelogin_for_unknown_email_is_stable_and_plausible() {
    let s = common::start().await;
    let (_, new) = register(&s, "eu@exemplo.com").await;
    let get = |email: &str| {
        let url = format!("{}/v1/prelogin", s.base);
        let email = email.to_owned();
        async move {
            client()
                .post(url)
                .json(&PreloginRequest { email })
                .send()
                .await
                .unwrap()
                .json::<PreloginResponse>()
                .await
                .unwrap()
        }
    };
    let a = get("ninguem@exemplo.com").await;
    let b = get("ninguem@exemplo.com").await;
    assert_eq!(a, b, "estável entre chamadas");
    let c = get("outro@exemplo.com").await;
    assert_ne!(a.kdf_salt, c.kdf_salt);
    let real = get("eu@exemplo.com").await;
    // Mesmo formato de uma conta real.
    assert_eq!(a.kdf_salt.len(), real.kdf_salt.len());
    assert_eq!(a.account_id.len(), real.account_id.len());
    assert_eq!(real.account_id, new.record.account_id);
}

#[tokio::test]
async fn database_stores_no_secret_material() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let db = s.pool.get().await.unwrap();
    let verifier: String = db
        .query_one("SELECT auth_verifier FROM accounts", &[])
        .await
        .unwrap()
        .get(0);
    // O verificador não autentica: usá-lo como auth_secret falha.
    let r = client()
        .post(format!("{}/v1/login", s.base))
        .json(&LoginRequest {
            email: "eu@exemplo.com".into(),
            auth_secret: verifier.as_bytes().to_vec(),
            device: DeviceInfo {
                name: "x".into(),
                kind: "cli".into(),
            },
        })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    assert!(!verifier.contains(&omapasswd_proto::b64::encode(new.auth.expose())));
    // Tokens e convites só por hash.
    let token_hash: Vec<u8> = db
        .query_one("SELECT token_hash FROM sessions", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(
        token_hash,
        omapasswd_server::accounts::token_hash(&session.session_token)
    );
    let dump: String = db
        .query_one(
            "SELECT string_agg(encode(key_record, 'escape'), '') FROM accounts",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    assert!(!dump.contains(&*new.secret_key.to_display()));
}

#[tokio::test]
async fn session_rotation_and_logout() {
    let s = common::start().await;
    let (session, _) = register(&s, "eu@exemplo.com").await;
    let refreshed: SessionResponse = client()
        .post(format!("{}/v1/session/refresh", s.base))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(refreshed.session_token, session.session_token);
    let me = |t: String| {
        let url = format!("{}/v1/account", s.base);
        async move {
            client()
                .get(url)
                .bearer_auth(t)
                .send()
                .await
                .unwrap()
                .status()
        }
    };
    assert_eq!(
        me(session.session_token.clone()).await,
        401,
        "token antigo invalidado"
    );
    assert_eq!(me(refreshed.session_token.clone()).await, 200);
    client()
        .post(format!("{}/v1/session/logout", s.base))
        .bearer_auth(&refreshed.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(me(refreshed.session_token).await, 401);
    assert_eq!(
        client()
            .get(format!("{}/v1/account", s.base))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
}

#[tokio::test]
async fn revoked_device_loses_access_immediately() {
    let s = common::start().await;
    let (home, new) = register(&s, "eu@exemplo.com").await;
    // Segundo dispositivo.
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
                name: "notebook-trabalho".into(),
                kind: "desktop".into(),
            },
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let list: Vec<DeviceSummary> = client()
        .get(format!("{}/v1/devices", s.base))
        .bearer_auth(&home.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.len(), 2);
    assert!(
        list.iter()
            .any(|d| d.name == "notebook-trabalho" && !d.current)
    );

    let r = client()
        .post(format!("{}/v1/devices/{}/revoke", s.base, laptop.device_id))
        .bearer_auth(&home.session_token)
        .json(&RevokeDeviceRequest {
            lost_or_stolen: true,
            revocation: None,
        })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let after = client()
        .get(format!("{}/v1/account", s.base))
        .bearer_auth(&laptop.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(after.status(), 401);
    // A casa continua.
    let ok = client()
        .get(format!("{}/v1/account", s.base))
        .bearer_auth(&home.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), 200);
}
