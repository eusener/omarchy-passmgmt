//! Chave de segurança física pela libfido2, o mesmo caminho do daemon:
//! cadastro com `hmac-secret` e PIN, segredo estável entre asserções e
//! diferente por conta, verificação do usuário na asserção e KEK que abre o
//! que ela mesma fechou. Ignorado por padrão: precisa de uma chave conectada,
//! do PIN e de três toques. A credencial não é residente (nada fica gravado na
//! chave). Rode num terminal, sem o PIN passar pelo histórico:
//!
//! ```sh
//! read -rsp 'PIN: ' OMAPASSWD_TEST_FIDO_PIN; echo; export OMAPASSWD_TEST_FIDO_PIN
//! cargo test -p omapasswd --test yubikey -- --ignored --nocapture
//! unset OMAPASSWD_TEST_FIDO_PIN
//! ```

use omapasswd::daemon::libfido2::Libfido2;
use omapasswd_core::crypto::envelope::Padding;
use omapasswd_core::crypto::fido::{self, Authenticator, Fido2Method};
use omapasswd_core::crypto::{Envelope, Purpose};
use serde_json::json;

const RP_ID: &str = "omapasswd.test";
const ACCOUNT: &str = "conta-de-teste-da-chave";

/// Flags do `authData` (byte 32): UP, UV e dados de extensão.
const UP: u8 = 0x01;
const UV: u8 = 0x04;
const ED: u8 = 0x80;

#[test]
#[ignore = "precisa de uma chave FIDO2 física, do PIN e de toques"]
fn physical_key_registers_and_derives_a_stable_kek() {
    let pin = std::env::var("OMAPASSWD_TEST_FIDO_PIN").ok().filter(|p| !p.is_empty());
    let auth = Libfido2::default();
    let n = auth.devices().expect("libfido2");
    assert!(n > 0, "nenhuma chave conectada");
    println!("{n} chave(s) conectada(s); PIN {}", if pin.is_some() { "informado" } else { "ausente (UV na chave)" });

    println!("1/3 toque a chave: cadastro");
    let options = json!({ "publicKey": {
        "challenge": omapasswd_proto::b64::encode(b"desafio-do-teste-da-yubikey"),
        "rp": { "id": RP_ID, "name": "omapasswd" },
        "user": { "id": omapasswd_proto::b64::encode(b"usuario-de-teste"), "name": "teste@omapasswd.test" },
    }});
    let (cred, rp_id, _) =
        fido::register_credential(&auth, &options, &format!("https://{RP_ID}"), pin.clone()).expect("cadastro");
    assert_eq!(rp_id, RP_ID);
    let flags = cred.auth_data[32];
    assert!(flags & UP != 0, "cadastro sem presença do usuário: {flags:#04x}");
    assert!(flags & UV != 0, "cadastro sem verificação do usuário: {flags:#04x}");
    assert!(flags & ED != 0, "cadastro sem a extensão hmac-secret no authData: {flags:#04x}");
    println!("   credencial de {} bytes, flags {flags:#04x}", cred.credential_id.len());

    let method =
        Fido2Method { credential_id: cred.credential_id.clone(), rp_id, name: "Chave de teste".into(), created_at: 0 };
    let methods = [method.clone()];

    println!("2/3 toque a chave: primeiro hmac-secret");
    let (m1, s1) = fido::hmac_secret(&auth, ACCOUNT, &methods, pin.clone()).expect("primeira asserção");
    assert_eq!(m1, method);
    assert_eq!(s1.len(), 32, "hmac-secret com um salt devolve 32 bytes");

    // A segunda asserção vai direto à chave, para conferir as flags.
    println!("3/3 toque a chave: segundo hmac-secret");
    let a = auth
        .get_assertion(&fido::GetAssertion {
            rp_id: RP_ID.into(),
            client_data_hash: [7; 32],
            allow: vec![cred.credential_id.clone()],
            hmac_salt: Some(fido::hmac_salt(ACCOUNT)),
            pin: pin.clone(),
        })
        .expect("segunda asserção");
    let flags = a.auth_data[32];
    assert!(flags & UP != 0 && flags & UV != 0, "asserção sem presença e verificação do usuário: {flags:#04x}");
    assert_eq!(a.credential_id, cred.credential_id);
    let s2 = a.hmac_secret.expect("a asserção com salt devolve o hmac-secret");
    assert_eq!(*s1, *s2, "o mesmo salt na mesma credencial tem de dar o mesmo segredo");
    assert_ne!(fido::hmac_salt(ACCOUNT), fido::hmac_salt("outra-conta"));

    // A KEK de uma asserção abre o que a da outra fechou: é o que destrava o
    // cofre depois de travar.
    let id = method.method_id();
    let sealed = Envelope::seal(
        &fido::kek(&s1, ACCOUNT, &id),
        Purpose::UnlockMethod,
        &[ACCOUNT.as_bytes(), id.as_bytes()],
        b"chave de conta de teste",
        Padding::None,
    )
    .unwrap();
    let opened = sealed
        .open(&fido::kek(&s2, ACCOUNT, &id), Purpose::UnlockMethod, &[ACCOUNT.as_bytes(), id.as_bytes()])
        .expect("a KEK da segunda asserção abre o envelope da primeira");
    assert_eq!(&opened[..], b"chave de conta de teste");
    // E a de outra conta, não.
    assert!(
        sealed
            .open(&fido::kek(&s1, "outra-conta", &id), Purpose::UnlockMethod, &[ACCOUNT.as_bytes(), id.as_bytes()])
            .is_err()
    );
    println!("ok: hmac-secret estável, KEK abre o envelope, outra conta não abre");
}
