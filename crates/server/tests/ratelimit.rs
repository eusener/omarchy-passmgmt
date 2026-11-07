//! Limite de tentativas por IP real e atraso (sem bloqueio) por conta.

mod common;

use std::time::Instant;

use common::{PASSWORD, client, register};
use omapasswd_core::crypto::kdf;
use omapasswd_proto::api::{DeviceInfo, LoginRequest};
use omapasswd_server::ratelimit::parse_trusted;
use secrecy::SecretString;

fn bad_login(email: &str) -> LoginRequest {
    LoginRequest {
        email: email.into(),
        auth_secret: vec![0; 32],
        device: DeviceInfo {
            name: "x".into(),
            kind: "cli".into(),
        },
    }
}

async fn login_from(s: &common::TestServer, from: &str, req: &LoginRequest) -> u16 {
    client()
        .post(format!("{}/v1/login", s.base))
        .header("x-forwarded-for", from)
        .json(req)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

#[tokio::test]
async fn twenty_failures_from_one_ip_get_429_and_others_still_pass() {
    // O teste conecta de 127.0.0.1, que faz o papel do proxy (Caddy).
    let s = common::start_with(|mut st| {
        st.trusted_proxies = parse_trusted("127.0.0.1");
        st
    })
    .await;
    for i in 0..20 {
        assert_eq!(
            login_from(&s, "198.51.100.1", &bad_login("ninguem@exemplo.com")).await,
            401,
            "tentativa {i}"
        );
    }
    assert_eq!(
        login_from(&s, "198.51.100.1", &bad_login("ninguem@exemplo.com")).await,
        429
    );
    assert_eq!(
        login_from(&s, "198.51.100.1", &bad_login("ninguem@exemplo.com")).await,
        429
    );
    // Outro cliente atrás do mesmo proxy continua sendo atendido.
    assert_eq!(
        login_from(&s, "198.51.100.2", &bad_login("ninguem@exemplo.com")).await,
        401
    );
}

#[tokio::test]
async fn forged_forwarded_for_does_not_escape_the_limit() {
    // Sem proxy confiável, o cabeçalho é ignorado: trocar o valor não ajuda.
    let s = common::start().await;
    for i in 0..20 {
        let from = format!("203.0.113.{i}");
        assert_eq!(
            login_from(&s, &from, &bad_login("ninguem@exemplo.com")).await,
            401
        );
    }
    assert_eq!(
        login_from(&s, "203.0.113.200", &bad_login("ninguem@exemplo.com")).await,
        429
    );
}

#[tokio::test]
async fn attacked_account_still_accepts_the_owner_with_only_a_delay() {
    let s = common::start_with(|mut st| {
        st.trusted_proxies = parse_trusted("127.0.0.1");
        st
    })
    .await;
    let (_, new) = register(&s, "dono@exemplo.com").await;
    // Atacantes em vários IPs erram a senha do dono.
    for i in 0..6 {
        let from = format!("192.0.2.{i}");
        assert_eq!(
            login_from(&s, &from, &bad_login("dono@exemplo.com")).await,
            401
        );
    }
    let derived = kdf::derive(
        &SecretString::from(PASSWORD),
        &new.secret_key,
        &new.record.kdf_salt,
        &new.record.kdf_params,
        new.record.account_id.as_bytes(),
    )
    .unwrap();
    let good = LoginRequest {
        email: "dono@exemplo.com".into(),
        auth_secret: derived.auth.expose().to_vec(),
        device: DeviceInfo {
            name: "casa".into(),
            kind: "desktop".into(),
        },
    };
    let start = Instant::now();
    assert_eq!(
        login_from(&s, "198.51.100.50", &good).await,
        200,
        "a conta nunca é bloqueada"
    );
    let waited = start.elapsed();
    // 6 falhas → 2 s de atraso, nunca mais de 5 s.
    assert!(
        waited.as_millis() >= 1900 && waited.as_secs() < 6,
        "{waited:?}"
    );
    // O sucesso zera o contador: o próximo login não espera.
    let start = Instant::now();
    assert_eq!(login_from(&s, "198.51.100.50", &good).await, 200);
    assert!(start.elapsed().as_millis() < 1500);
}
