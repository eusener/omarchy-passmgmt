//! Chaves de segurança FIDO2: desbloqueio pelo `hmac-secret` e segundo fator
//! WebAuthn no servidor.
//!
//! A mesma credencial serve aos dois usos. Ela é criada com o RP ID igual ao
//! host do servidor, `hmac-secret` e verificação do usuário obrigatória:
//!
//! ```text
//! hmac-secret(salt da conta) ─HKDF─▶ KEK ─▶ embrulha a chave de conta
//! assinatura sobre clientDataJSON (origem https://<host>) ─▶ segundo fator
//! ```
//!
//! O acesso ao dispositivo fica atrás de [`Authenticator`]: o daemon usa a
//! libfido2, e os testes usam um autenticador em software.

use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::SymmetricKey;

/// Prefixo do id dos métodos de desbloqueio FIDO2 no `AccountKeyRecord`.
pub const METHOD_PREFIX: &str = "fido2:";

/// Dados públicos de uma chave cadastrada, sincronizados com o registro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fido2Method {
    #[serde(with = "omapasswd_proto::b64")]
    pub credential_id: Vec<u8>,
    /// Host do servidor, usado como RP ID na criação.
    pub rp_id: String,
    /// Nome dado pelo usuário ("YubiKey azul").
    pub name: String,
    pub created_at: i64,
}

impl Fido2Method {
    /// Id estável do método, derivado do id da credencial.
    pub fn method_id(&self) -> String {
        method_id(&self.credential_id)
    }
}

pub fn method_id(credential_id: &[u8]) -> String {
    let digest = Sha256::digest(credential_id);
    format!("{METHOD_PREFIX}{}", digest[..16].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Salt do `hmac-secret`, o mesmo para todas as chaves de uma conta: assim uma
/// só asserção, com todas as credenciais permitidas, serve a qualquer chave
/// conectada. O segredo está na chave (CredRandom), não no salt.
pub fn hmac_salt(account_id: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"omapasswd/v1/fido2-hmac-salt");
    h.update(account_id.as_bytes());
    h.finalize().into()
}

/// KEK do método a partir da saída do `hmac-secret`.
pub fn kek(hmac_output: &[u8], account_id: &str, method_id: &str) -> SymmetricKey {
    let hk = Hkdf::<Sha256>::new(Some(account_id.as_bytes()), hmac_output);
    let mut out = Zeroizing::new([0u8; 32]);
    let info = format!("omapasswd/v1/fido2-kek/{method_id}");
    hk.expand(info.as_bytes(), out.as_mut()).expect("tamanho fixo");
    SymmetricKey::from_bytes(*out)
}

/// RP ID e origem sintética para um servidor: o host, sem porta.
pub fn relying_party(server_url: &str) -> Option<(String, String)> {
    let url = reqwest::Url::parse(server_url).ok()?;
    let host = url.host_str()?.to_owned();
    Some((host.clone(), format!("https://{host}")))
}

/// `clientDataJSON` montado pelo cliente nativo (`webauthn.create` ou
/// `webauthn.get`), com o desafio em base64url como veio do servidor.
pub fn client_data_json(kind: &str, challenge_b64url: &str, origin: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "type": kind,
        "challenge": challenge_b64url,
        "origin": origin,
        "crossOrigin": false,
    }))
    .expect("serializa")
}

/// `attestationObject` sem atestação (`fmt: "none"`): o servidor não exige
/// saber o modelo da chave, só a chave pública dentro do `authData`.
pub fn attestation_object_none(auth_data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    cbor::map(&mut out, 3);
    cbor::text(&mut out, "fmt");
    cbor::text(&mut out, "none");
    cbor::text(&mut out, "attStmt");
    cbor::map(&mut out, 0);
    cbor::text(&mut out, "authData");
    cbor::bytes(&mut out, auth_data);
    out
}

/// O conteúdo de uma byte string CBOR (a libfido2 devolve o `authData`
/// embrulhado assim).
pub fn unwrap_cbor_bytes(data: &[u8]) -> Option<&[u8]> {
    let (&first, rest) = data.split_first()?;
    if first >> 5 != 2 {
        return None;
    }
    let (len, rest) = match first & 0x1f {
        n @ 0..=23 => (n as usize, rest),
        24 => (*rest.first()? as usize, rest.get(1..)?),
        25 => (u16::from_be_bytes(rest.get(..2)?.try_into().ok()?) as usize, rest.get(2..)?),
        26 => (u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize, rest.get(4..)?),
        _ => return None,
    };
    rest.get(..len)
}

/// Pedido de criação de credencial.
#[derive(Debug, Clone)]
pub struct MakeCredential {
    pub rp_id: String,
    pub user_id: Vec<u8>,
    pub user_name: String,
    pub client_data_hash: [u8; 32],
    pub pin: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewCredential {
    pub credential_id: Vec<u8>,
    /// `authData` cru (com a credencial atestada e a extensão `hmac-secret`).
    pub auth_data: Vec<u8>,
}

/// Pedido de asserção, sempre com verificação do usuário.
#[derive(Debug, Clone)]
pub struct GetAssertion {
    pub rp_id: String,
    pub client_data_hash: [u8; 32],
    pub allow: Vec<Vec<u8>>,
    /// Com salt, a chave devolve o `hmac-secret`.
    pub hmac_salt: Option<[u8; 32]>,
    pub pin: Option<String>,
}

pub struct Assertion {
    pub credential_id: Vec<u8>,
    pub auth_data: Vec<u8>,
    /// ECDSA em DER (ES256).
    pub signature: Vec<u8>,
    pub hmac_secret: Option<Zeroizing<Vec<u8>>>,
    pub user_id: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FidoError {
    #[error("a biblioteca libfido2 não está instalada: instale o pacote libfido2")]
    Unavailable,
    #[error("nenhuma chave de segurança conectada: conecte a chave e tente de novo")]
    NoDevice,
    #[error(
        "esta chave não suporta a extensão hmac-secret, necessária para destravar o cofre; use uma chave FIDO2 mais recente"
    )]
    NoHmacSecret,
    #[error("a chave pede o PIN")]
    PinRequired,
    #[error("PIN incorreto")]
    PinInvalid,
    #[error("PIN bloqueado depois de tentativas erradas: desconecte e conecte a chave, ou redefina o PIN")]
    PinBlocked,
    #[error("defina um PIN na chave antes de cadastrá-la (por exemplo, ykman fido access change-pin)")]
    PinNotSet,
    #[error("esta chave não está cadastrada nesta conta")]
    NoCredential,
    #[error("a chave não foi tocada a tempo")]
    Timeout,
    #[error("operação cancelada na chave")]
    Denied,
    #[error("chave de segurança: {0}")]
    Other(String),
}

/// Acesso a uma chave FIDO2 conectada. As chamadas bloqueiam até o toque.
pub trait Authenticator: Send + Sync {
    /// Quantas chaves estão conectadas (`Unavailable` sem a biblioteca).
    fn devices(&self) -> Result<usize, FidoError>;
    fn make_credential(&self, req: &MakeCredential) -> Result<NewCredential, FidoError>;
    fn get_assertion(&self, req: &GetAssertion) -> Result<Assertion, FidoError>;
}

/// Cadastra a chave no servidor como segundo fator: responde às opções de
/// criação (`{"publicKey": …}` do `webauthn-rs`) com uma credencial nova, que
/// também tem `hmac-secret` para destravar o cofre.
pub fn register_credential(
    auth: &dyn Authenticator,
    options: &serde_json::Value,
    origin: &str,
    pin: Option<String>,
) -> Result<(NewCredential, String, serde_json::Value), FidoError> {
    let pk = &options["publicKey"];
    let bad = || FidoError::Other("opções de cadastro inválidas do servidor".into());
    let challenge = pk["challenge"].as_str().ok_or_else(bad)?;
    let rp_id = pk["rp"]["id"].as_str().ok_or_else(bad)?.to_owned();
    let user_id = pk["user"]["id"].as_str().and_then(|u| omapasswd_proto::b64::decode(u).ok()).ok_or_else(bad)?;
    let user_name = pk["user"]["name"].as_str().unwrap_or_default().to_owned();
    let client_data = client_data_json("webauthn.create", challenge, origin);
    let cred = auth.make_credential(&MakeCredential {
        rp_id: rp_id.clone(),
        user_id,
        user_name,
        client_data_hash: Sha256::digest(&client_data).into(),
        pin,
    })?;
    let id = omapasswd_proto::b64::encode(&cred.credential_id);
    let response = serde_json::json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "response": {
            "attestationObject": omapasswd_proto::b64::encode(&attestation_object_none(&cred.auth_data)),
            "clientDataJSON": omapasswd_proto::b64::encode(&client_data),
        },
        "extensions": {},
    });
    Ok((cred, rp_id, response))
}

/// Responde a um desafio de login (`{"publicKey": …}`) com uma asserção.
pub fn answer_challenge(
    auth: &dyn Authenticator,
    options: &serde_json::Value,
    origin: &str,
    pin: Option<String>,
) -> Result<serde_json::Value, FidoError> {
    let pk = &options["publicKey"];
    let bad = || FidoError::Other("desafio inválido do servidor".into());
    let challenge = pk["challenge"].as_str().ok_or_else(bad)?;
    let rp_id = pk["rpId"].as_str().ok_or_else(bad)?.to_owned();
    let allow = pk["allowCredentials"]
        .as_array()
        .map(|a| {
            a.iter().filter_map(|c| c["id"].as_str()).filter_map(|i| omapasswd_proto::b64::decode(i).ok()).collect()
        })
        .unwrap_or_default();
    let client_data = client_data_json("webauthn.get", challenge, origin);
    let a = auth.get_assertion(&GetAssertion {
        rp_id,
        client_data_hash: Sha256::digest(&client_data).into(),
        allow,
        hmac_salt: None,
        pin,
    })?;
    let id = omapasswd_proto::b64::encode(&a.credential_id);
    Ok(serde_json::json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "response": {
            "authenticatorData": omapasswd_proto::b64::encode(&a.auth_data),
            "clientDataJSON": omapasswd_proto::b64::encode(&client_data),
            "signature": omapasswd_proto::b64::encode(&a.signature),
            "userHandle": a.user_id.as_deref().map(omapasswd_proto::b64::encode),
        },
        "extensions": {},
    }))
}

/// O `hmac-secret` de uma das chaves cadastradas, com verificação do usuário.
pub fn hmac_secret(
    auth: &dyn Authenticator,
    account_id: &str,
    methods: &[Fido2Method],
    pin: Option<String>,
) -> Result<(Fido2Method, Zeroizing<Vec<u8>>), FidoError> {
    let rp_id = methods.first().ok_or(FidoError::NoCredential)?.rp_id.clone();
    let a = auth.get_assertion(&GetAssertion {
        rp_id,
        // Sem servidor no meio: o hash do clientData só precisa ser novo.
        client_data_hash: Sha256::digest(super::random_array::<32>().map_err(|e| FidoError::Other(e.to_string()))?)
            .into(),
        allow: methods.iter().map(|m| m.credential_id.clone()).collect(),
        hmac_salt: Some(hmac_salt(account_id)),
        pin,
    })?;
    let method = methods.iter().find(|m| m.credential_id == a.credential_id).ok_or(FidoError::NoCredential)?.clone();
    let secret = a.hmac_secret.ok_or(FidoError::NoHmacSecret)?;
    Ok((method, secret))
}

/// Codificação CBOR mínima para `authData` e `attestationObject`.
mod cbor {
    fn head(out: &mut Vec<u8>, major: u8, n: u64) {
        let m = major << 5;
        match n {
            0..=23 => out.push(m | n as u8),
            24..=0xff => out.extend([m | 24, n as u8]),
            0x100..=0xffff => {
                out.push(m | 25);
                out.extend((n as u16).to_be_bytes());
            }
            _ => {
                out.push(m | 26);
                out.extend((n as u32).to_be_bytes());
            }
        }
    }
    #[cfg_attr(not(feature = "soft-authenticator"), allow(dead_code))]
    pub fn int(out: &mut Vec<u8>, v: i64) {
        if v >= 0 { head(out, 0, v as u64) } else { head(out, 1, (-1 - v) as u64) }
    }
    pub fn bytes(out: &mut Vec<u8>, b: &[u8]) {
        head(out, 2, b.len() as u64);
        out.extend_from_slice(b);
    }
    pub fn text(out: &mut Vec<u8>, t: &str) {
        head(out, 3, t.len() as u64);
        out.extend_from_slice(t.as_bytes());
    }
    pub fn map(out: &mut Vec<u8>, n: u64) {
        head(out, 5, n);
    }
    #[cfg_attr(not(feature = "soft-authenticator"), allow(dead_code))]
    pub fn bool(out: &mut Vec<u8>, v: bool) {
        out.push(if v { 0xf5 } else { 0xf4 });
    }
}

/// Autenticador em software, para os testes: guarda as credenciais na
/// memória, assina com ES256 e calcula o `hmac-secret` como uma chave real
/// (HMAC-SHA-256 de um segredo por credencial).
#[cfg(feature = "soft-authenticator")]
pub mod soft {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use hmac::{Hmac, KeyInit, Mac};
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::{Signature, SigningKey};
    use sha2::{Digest, Sha256};
    use zeroize::Zeroizing;

    use super::*;

    struct Credential {
        id: Vec<u8>,
        rp_id: String,
        user_id: Vec<u8>,
        key: SigningKey,
        cred_random: [u8; 32],
        counter: u32,
    }

    pub struct SoftAuthenticator {
        pin: Option<String>,
        hmac_secret: bool,
        /// Conectada ou não.
        pub present: AtomicBool,
        credentials: Mutex<Vec<Credential>>,
    }

    fn random<const N: usize>() -> [u8; N] {
        let mut b = [0u8; N];
        getrandom::fill(&mut b).expect("aleatoriedade do sistema");
        b
    }

    impl SoftAuthenticator {
        pub fn new(pin: Option<&str>) -> Self {
            Self {
                pin: pin.map(str::to_owned),
                hmac_secret: true,
                present: AtomicBool::new(true),
                credentials: Mutex::new(Vec::new()),
            }
        }

        /// Uma chave antiga, só U2F/CTAP2 sem `hmac-secret`.
        pub fn without_hmac_secret(pin: Option<&str>) -> Self {
            Self { hmac_secret: false, ..Self::new(pin) }
        }

        fn check(&self, pin: &Option<String>) -> Result<(), FidoError> {
            if !self.present.load(Ordering::SeqCst) {
                return Err(FidoError::NoDevice);
            }
            match (&self.pin, pin) {
                (None, _) => Ok(()),
                (Some(_), None) => Err(FidoError::PinRequired),
                (Some(p), Some(given)) if p == given => Ok(()),
                _ => Err(FidoError::PinInvalid),
            }
        }
    }

    fn auth_data(rp_id: &str, counter: u32, attested: Option<(&[u8], &SigningKey)>, hmac_ext: bool) -> Vec<u8> {
        let mut out = Sha256::digest(rp_id.as_bytes()).to_vec();
        let mut flags = 0x01 | 0x04; // UP, UV
        if attested.is_some() {
            flags |= 0x40;
        }
        if hmac_ext {
            flags |= 0x80;
        }
        out.push(flags);
        out.extend(counter.to_be_bytes());
        if let Some((id, key)) = attested {
            out.extend([0u8; 16]);
            out.extend((id.len() as u16).to_be_bytes());
            out.extend_from_slice(id);
            let point = key.verifying_key().to_encoded_point(false);
            cbor::map(&mut out, 5);
            cbor::int(&mut out, 1);
            cbor::int(&mut out, 2);
            cbor::int(&mut out, 3);
            cbor::int(&mut out, -7);
            cbor::int(&mut out, -1);
            cbor::int(&mut out, 1);
            cbor::int(&mut out, -2);
            cbor::bytes(&mut out, point.x().expect("ponto"));
            cbor::int(&mut out, -3);
            cbor::bytes(&mut out, point.y().expect("ponto"));
        }
        if hmac_ext {
            cbor::map(&mut out, 1);
            cbor::text(&mut out, "hmac-secret");
            cbor::bool(&mut out, true);
        }
        out
    }

    impl Authenticator for SoftAuthenticator {
        fn devices(&self) -> Result<usize, FidoError> {
            Ok(usize::from(self.present.load(Ordering::SeqCst)))
        }

        fn make_credential(&self, req: &MakeCredential) -> Result<NewCredential, FidoError> {
            if !self.hmac_secret {
                return Err(FidoError::NoHmacSecret);
            }
            self.check(&req.pin)?;
            let id = random::<32>().to_vec();
            let key = SigningKey::from_bytes(&random::<32>().into()).map_err(|e| FidoError::Other(e.to_string()))?;
            let data = auth_data(&req.rp_id, 0, Some((&id, &key)), true);
            self.credentials.lock().unwrap().push(Credential {
                id: id.clone(),
                rp_id: req.rp_id.clone(),
                user_id: req.user_id.clone(),
                key,
                cred_random: random(),
                counter: 0,
            });
            Ok(NewCredential { credential_id: id, auth_data: data })
        }

        fn get_assertion(&self, req: &GetAssertion) -> Result<Assertion, FidoError> {
            self.check(&req.pin)?;
            let mut creds = self.credentials.lock().unwrap();
            let cred = creds
                .iter_mut()
                .find(|c| c.rp_id == req.rp_id && req.allow.contains(&c.id))
                .ok_or(FidoError::NoCredential)?;
            cred.counter += 1;
            let data = auth_data(&req.rp_id, cred.counter, None, false);
            let mut msg = data.clone();
            msg.extend_from_slice(&req.client_data_hash);
            let sig: Signature = cred.key.sign(&msg);
            let hmac_secret = req.hmac_salt.map(|salt| {
                let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&cred.cred_random).expect("chave HMAC");
                mac.update(&salt);
                Zeroizing::new(mac.finalize().into_bytes().to_vec())
            });
            Ok(Assertion {
                credential_id: cred.id.clone(),
                auth_data: data,
                signature: sig.to_der().as_bytes().to_vec(),
                hmac_secret,
                user_id: Some(cred.user_id.clone()),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_ids_salts_and_keks_are_stable_and_distinct() {
        let a = method_id(b"credencial-a");
        assert!(a.starts_with(METHOD_PREFIX));
        assert_eq!(a, method_id(b"credencial-a"));
        assert_ne!(a, method_id(b"credencial-b"));
        assert_ne!(hmac_salt("conta1"), hmac_salt("conta2"));
        let k1 = kek(&[7u8; 32], "conta1", &a);
        assert_eq!(k1.expose(), kek(&[7u8; 32], "conta1", &a).expose());
        assert_ne!(k1.expose(), kek(&[8u8; 32], "conta1", &a).expose());
        assert_ne!(k1.expose(), kek(&[7u8; 32], "conta2", &a).expose());
    }

    #[test]
    fn relying_party_is_the_host_without_port() {
        assert_eq!(
            relying_party("https://senhas.exemplo.com:8443/"),
            Some(("senhas.exemplo.com".into(), "https://senhas.exemplo.com".into()))
        );
        assert_eq!(relying_party("não é url"), None);
    }

    #[test]
    fn cbor_byte_strings_round_trip() {
        for len in [0usize, 5, 23, 24, 200, 300, 70_000] {
            let data = vec![0xabu8; len];
            let mut enc = Vec::new();
            cbor::bytes(&mut enc, &data);
            assert_eq!(unwrap_cbor_bytes(&enc), Some(data.as_slice()), "{len}");
        }
        assert_eq!(unwrap_cbor_bytes(&[0x61, b'a']), None, "texto não é byte string");
        let att = attestation_object_none(b"dados");
        assert_eq!(&att[..1], &[0xa3]);
    }
}
