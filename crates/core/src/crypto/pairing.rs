//! Inclusão de dispositivo por QR code.
//!
//! O dispositivo já logado (L) mostra um QR; o dispositivo novo (N) lê e
//! recebe a Secret Key e o endereço do servidor por um canal cifrado de ponta
//! a ponta, e depois só precisa da senha mestra. O servidor apenas repassa
//! mensagens.
//!
//! ```text
//! L: sk_e (X-Wing efêmera), link_secret (32 bytes) — o servidor nunca vê o link_secret
//! L → servidor: pk_e                     → pairing_id
//! QR: servidor | pairing_id | SHA-256(pk_e) | link_secret
//! N: baixa pk_e do servidor e confere o hash do QR
//! N: (ct, ss) = Encaps(pk_e)
//!    k = HKDF(salt = link_secret, ikm = ss, info = "omapasswd/v1/device-link" | pairing_id | ct)
//!    mac = HMAC(link_secret, "request" | pairing_id | ct)
//! N → servidor → L: ct, mac
//! L: confere o mac (só quem viu o QR o produz), Decaps, deriva k
//! L → servidor → N: Envelope(k, device-link, [pairing_id], carga com a Secret Key)
//! ```
//!
//! Um servidor que troque `ct` pelo seu falha no `mac`; um servidor que tente
//! ler a resposta não tem o `link_secret` para derivar `k`.

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::envelope::Padding;
use super::kem::{CIPHERTEXT_SIZE, XWingCiphertext, XWingPublicKey, XWingSecretKey};
use super::{CryptoError, Envelope, Purpose, Result, SymmetricKey, random_array};

const QR_PREFIX: &str = "omapasswd-pair:1:";

/// O que o QR carrega.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct QrData {
    pub server_url: String,
    pub pairing_id: String,
    pub offer_hash: [u8; 32],
    link_secret: [u8; 32],
}

impl std::fmt::Debug for QrData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QrData")
            .field("server_url", &self.server_url)
            .field("pairing_id", &self.pairing_id)
            .finish_non_exhaustive()
    }
}

impl QrData {
    /// Texto do QR: `omapasswd-pair:1:<servidor>|<id>|<hash b64url>|<link_secret b64url>`.
    pub fn encode(&self) -> Zeroizing<String> {
        Zeroizing::new(format!(
            "{QR_PREFIX}{}|{}|{}|{}",
            self.server_url,
            self.pairing_id,
            b64(&self.offer_hash),
            b64(&self.link_secret)
        ))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let body = text
            .trim()
            .strip_prefix(QR_PREFIX)
            .ok_or(CryptoError::Input(
                "QR que não é de pareamento do omapasswd",
            ))?;
        let parts: Vec<&str> = body.split('|').collect();
        let [server_url, pairing_id, hash, secret] = parts.as_slice() else {
            return Err(CryptoError::Input("QR de pareamento malformado"));
        };
        let decode32 = |s: &str| -> Result<[u8; 32]> {
            unb64(s)
                .and_then(|v| v.try_into().ok())
                .ok_or(CryptoError::Input("QR de pareamento malformado"))
        };
        if !server_url.starts_with("https://")
            && !server_url.starts_with("http://localhost")
            && !server_url.starts_with("http://127.0.0.1")
        {
            return Err(CryptoError::Input("o servidor do QR precisa usar HTTPS"));
        }
        Ok(Self {
            server_url: (*server_url).to_owned(),
            pairing_id: (*pairing_id).to_owned(),
            offer_hash: decode32(hash)?,
            link_secret: decode32(secret)?,
        })
    }
}

/// Lado do dispositivo logado.
pub struct Offer {
    secret: XWingSecretKey,
    link_secret: Zeroizing<[u8; 32]>,
}

impl Offer {
    pub fn create() -> Result<Self> {
        Ok(Self {
            secret: XWingSecretKey::generate()?,
            link_secret: Zeroizing::new(random_array()?),
        })
    }

    /// Chave pública efêmera, enviada ao servidor.
    pub fn public_key(&self) -> XWingPublicKey {
        self.secret.public_key()
    }

    /// Dados do QR, depois que o servidor devolveu o `pairing_id`.
    pub fn qr(&self, server_url: &str, pairing_id: &str) -> QrData {
        QrData {
            server_url: server_url.trim_end_matches('/').to_owned(),
            pairing_id: pairing_id.to_owned(),
            offer_hash: Sha256::digest(self.public_key().as_bytes()).into(),
            link_secret: *self.link_secret,
        }
    }

    /// Confere o pedido do dispositivo novo e deriva a chave do canal.
    pub fn accept(&self, pairing_id: &str, request: &[u8]) -> Result<SymmetricKey> {
        let (ct, mac) = split_request(request)?;
        let expected = request_mac(&self.link_secret, pairing_id, ct.as_bytes());
        if !constant_time_eq(&expected, mac) {
            return Err(CryptoError::Signature);
        }
        let ss = self.secret.decapsulate(&ct);
        derive_link_key(&self.link_secret, ss.expose(), pairing_id, &ct)
    }

    /// Cifra a carga (Secret Key, e-mail, conta) para o dispositivo novo.
    pub fn seal_payload(
        key: &SymmetricKey,
        pairing_id: &str,
        payload: &PairingPayload,
    ) -> Result<Vec<u8>> {
        let json =
            Zeroizing::new(serde_json::to_vec(payload).map_err(|_| CryptoError::Format("carga"))?);
        Ok(Envelope::seal(
            key,
            Purpose::DeviceLink,
            &[pairing_id.as_bytes()],
            &json,
            Padding::Bucket256,
        )?
        .into_bytes())
    }
}

/// Carga entregue ao dispositivo novo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct PairingPayload {
    pub server_url: String,
    pub email: String,
    pub account_id: String,
    /// Secret Key no formato de exibição (`OP1-…`).
    pub secret_key: String,
    /// Impressão digital da chave de identidade do servidor, para fixar sem perguntar.
    pub server_identity: Option<String>,
}

/// Lado do dispositivo novo, depois de enviar o pedido.
pub struct NewDevice {
    key: SymmetricKey,
    pairing_id: String,
}

impl NewDevice {
    /// Confere a chave pública baixada contra o hash do QR e monta o pedido.
    pub fn request(qr: &QrData, offer_public_key: &[u8]) -> Result<(Vec<u8>, NewDevice)> {
        let hash: [u8; 32] = Sha256::digest(offer_public_key).into();
        if !constant_time_eq(&hash, &qr.offer_hash) {
            return Err(CryptoError::Signature);
        }
        let pk = XWingPublicKey::from_bytes(offer_public_key)?;
        let (ct, ss) = pk.encapsulate()?;
        let key = derive_link_key(&qr.link_secret, ss.expose(), &qr.pairing_id, &ct)?;
        let mac = request_mac(&qr.link_secret, &qr.pairing_id, ct.as_bytes());
        let mut request = ct.as_bytes().to_vec();
        request.extend_from_slice(&mac);
        Ok((
            request,
            NewDevice {
                key,
                pairing_id: qr.pairing_id.clone(),
            },
        ))
    }

    pub fn open_payload(&self, response: &[u8]) -> Result<PairingPayload> {
        let plain = Envelope::from_bytes(response.to_vec()).open(
            &self.key,
            Purpose::DeviceLink,
            &[self.pairing_id.as_bytes()],
        )?;
        serde_json::from_slice(&plain)
            .map_err(|_| CryptoError::Format("carga de pareamento inválida"))
    }
}

fn split_request(request: &[u8]) -> Result<(XWingCiphertext, &[u8])> {
    if request.len() != CIPHERTEXT_SIZE + 32 {
        return Err(CryptoError::Format(
            "pedido de pareamento com tamanho errado",
        ));
    }
    Ok((
        XWingCiphertext::from_bytes(&request[..CIPHERTEXT_SIZE])?,
        &request[CIPHERTEXT_SIZE..],
    ))
}

fn request_mac(link_secret: &[u8; 32], pairing_id: &str, ct: &[u8]) -> [u8; 32] {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(link_secret).expect("HMAC aceita qualquer chave");
    mac.update(b"omapasswd/v1/device-link/request");
    mac.update(&(pairing_id.len() as u32).to_be_bytes());
    mac.update(pairing_id.as_bytes());
    mac.update(ct);
    mac.finalize().into_bytes().into()
}

fn derive_link_key(
    link_secret: &[u8; 32],
    ss: &[u8; 32],
    pairing_id: &str,
    ct: &XWingCiphertext,
) -> Result<SymmetricKey> {
    let hk = Hkdf::<Sha256>::new(Some(link_secret), ss);
    let mut k = Zeroizing::new([0u8; 32]);
    hk.expand_multi_info(
        &[
            b"omapasswd/v1/device-link",
            pairing_id.as_bytes(),
            ct.as_bytes(),
        ],
        k.as_mut(),
    )
    .map_err(|_| CryptoError::Format("hkdf"))?;
    Ok(SymmetricKey::from_bytes(*k))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(s: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(s)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> PairingPayload {
        PairingPayload {
            server_url: "https://senhas.exemplo.com".into(),
            email: "eu@exemplo.com".into(),
            account_id: "a".repeat(32),
            secret_key: "OP1-AAAAA-BBBBB-CCCCC-DDDDD-EEEEE-FFF".into(),
            server_identity: None,
        }
    }

    #[test]
    fn full_exchange() {
        let offer = Offer::create().unwrap();
        let qr = offer.qr("https://senhas.exemplo.com/", "p1");
        let text = qr.encode();
        let scanned = QrData::parse(&text).unwrap();
        assert_eq!(scanned, qr);
        // O QR é pequeno o bastante para ler com a câmera.
        assert!(text.len() < 200, "{}", text.len());

        let (request, new_device) =
            NewDevice::request(&scanned, offer.public_key().as_bytes()).unwrap();
        let key = offer.accept("p1", &request).unwrap();
        let response = Offer::seal_payload(&key, "p1", &payload()).unwrap();
        assert_eq!(new_device.open_payload(&response).unwrap(), payload());
    }

    #[test]
    fn server_substituting_the_offer_is_caught_by_the_hash() {
        let offer = Offer::create().unwrap();
        let qr = offer.qr("https://s.exemplo.com", "p1");
        let fake = XWingSecretKey::generate().unwrap().public_key();
        assert_eq!(
            NewDevice::request(&qr, fake.as_bytes()).err(),
            Some(CryptoError::Signature)
        );
    }

    #[test]
    fn server_injecting_its_own_request_is_rejected() {
        let offer = Offer::create().unwrap();
        // O servidor conhece pk_e, mas não o link_secret.
        let (ct, _) = offer.public_key().encapsulate().unwrap();
        let mut forged = ct.as_bytes().to_vec();
        forged.extend_from_slice(&[0u8; 32]);
        assert_eq!(
            offer.accept("p1", &forged).err(),
            Some(CryptoError::Signature)
        );
    }

    #[test]
    fn response_is_bound_to_the_pairing_and_the_link_secret() {
        let offer = Offer::create().unwrap();
        let qr = offer.qr("https://s.exemplo.com", "p1");
        let (request, new_device) = NewDevice::request(&qr, offer.public_key().as_bytes()).unwrap();
        let key = offer.accept("p1", &request).unwrap();
        // Pedido reaproveitado para outro pareamento: o MAC não confere.
        assert!(offer.accept("p2", &request).is_err());
        let other = Offer::seal_payload(&key, "p2", &payload()).unwrap();
        assert!(new_device.open_payload(&other).is_err());
    }

    #[test]
    fn qr_must_point_to_https() {
        let offer = Offer::create().unwrap();
        let qr = offer.qr("http://senhas.exemplo.com", "p1");
        assert!(QrData::parse(&qr.encode()).is_err());
        assert!(QrData::parse("https://outra-coisa").is_err());
    }
}
