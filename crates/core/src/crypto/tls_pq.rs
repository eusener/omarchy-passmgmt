//! Troca de chaves híbrida pós-quântica no TLS 1.3: X25519MLKEM768
//! (draft-ietf-tls-ecdhe-mlkem, código 0x11EC), a mesma que o Caddy e os
//! navegadores negociam por padrão.
//!
//! O provedor `ring` do rustls só traz X25519 e curvas P. Este grupo junta o
//! ML-KEM-768 do libcrux (o mesmo do X-Wing) ao X25519 e vai na frente da
//! lista, de modo que um servidor sem suporte pede X25519 de novo (HRR) e a
//! conexão segue clássica, e um servidor com suporte fecha a troca híbrida.
//!
//! - Parte do cliente: chave de encapsulamento ML-KEM (1184 bytes) || X25519 (32).
//! - Parte do servidor: texto cifrado ML-KEM (1088 bytes) || X25519 (32).
//! - Segredo: segredo ML-KEM (32) || segredo X25519 (32).

use std::sync::Arc;

use libcrux_ml_kem::mlkem768;
use rustls::crypto::{ActiveKeyExchange, CompletedKeyExchange, CryptoProvider, SharedSecret, SupportedKxGroup};
use rustls::{Error, NamedGroup, PeerMisbehaved, ProtocolVersion};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use super::random_array;

const MLKEM_PK: usize = 1184;
const MLKEM_CT: usize = 1088;
const X_LEN: usize = 32;

#[derive(Debug)]
struct X25519MlKem768;

/// O grupo, para pôr na lista de um `CryptoProvider`.
pub static X25519MLKEM768: &dyn SupportedKxGroup = &X25519MlKem768;

fn rng_error() -> Error {
    Error::General("gerador de números aleatórios indisponível".into())
}

fn invalid() -> Error {
    Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare)
}

/// X25519 com recusa de pontos de ordem baixa (segredo todo zero).
fn x25519(secret: &StaticSecret, peer: &[u8]) -> Result<Zeroizing<[u8; 32]>, Error> {
    let peer: [u8; X_LEN] = peer.try_into().map_err(|_| invalid())?;
    let shared = secret.diffie_hellman(&PublicKey::from(peer));
    if !shared.was_contributory() {
        return Err(invalid());
    }
    Ok(Zeroizing::new(*shared.as_bytes()))
}

impl SupportedKxGroup for X25519MlKem768 {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let seed: Zeroizing<[u8; 64]> = Zeroizing::new(random_array().map_err(|_| rng_error())?);
        let pair = mlkem768::generate_key_pair(*seed);
        let x_seed: Zeroizing<[u8; 32]> = Zeroizing::new(random_array().map_err(|_| rng_error())?);
        let x_secret = StaticSecret::from(*x_seed);
        let mut share = Vec::with_capacity(MLKEM_PK + X_LEN);
        share.extend_from_slice(pair.public_key().as_slice());
        share.extend_from_slice(PublicKey::from(&x_secret).as_bytes());
        Ok(Box::new(Active { pair, x_secret, share }))
    }

    /// Lado do servidor: encapsula para a chave do cliente.
    fn start_and_complete(&self, client_share: &[u8]) -> Result<CompletedKeyExchange, Error> {
        if client_share.len() != MLKEM_PK + X_LEN {
            return Err(invalid());
        }
        let pk: [u8; MLKEM_PK] = client_share[..MLKEM_PK].try_into().expect("tamanho conferido");
        let pk = mlkem768::MlKem768PublicKey::from(pk);
        if !mlkem768::validate_public_key(&pk) {
            return Err(invalid());
        }
        let rand: Zeroizing<[u8; 32]> = Zeroizing::new(random_array().map_err(|_| rng_error())?);
        let (ct, ss_m) = mlkem768::encapsulate(&pk, *rand);
        let x_seed: Zeroizing<[u8; 32]> = Zeroizing::new(random_array().map_err(|_| rng_error())?);
        let x_secret = StaticSecret::from(*x_seed);
        let ss_x = x25519(&x_secret, &client_share[MLKEM_PK..])?;
        let mut pub_key = Vec::with_capacity(MLKEM_CT + X_LEN);
        pub_key.extend_from_slice(ct.as_slice());
        pub_key.extend_from_slice(PublicKey::from(&x_secret).as_bytes());
        let mut secret = Zeroizing::new(Vec::with_capacity(64));
        secret.extend_from_slice(ss_m.as_slice());
        secret.extend_from_slice(ss_x.as_ref());
        Ok(CompletedKeyExchange { group: self.name(), pub_key, secret: SharedSecret::from(secret.as_slice()) })
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

struct Active {
    pair: mlkem768::MlKem768KeyPair,
    x_secret: StaticSecret,
    share: Vec<u8>,
}

impl ActiveKeyExchange for Active {
    /// Lado do cliente: decapsula a resposta do servidor.
    fn complete(self: Box<Self>, server_share: &[u8]) -> Result<SharedSecret, Error> {
        if server_share.len() != MLKEM_CT + X_LEN {
            return Err(invalid());
        }
        let ct: [u8; MLKEM_CT] = server_share[..MLKEM_CT].try_into().expect("tamanho conferido");
        let ss_m = mlkem768::decapsulate(self.pair.private_key(), &mlkem768::MlKem768Ciphertext::from(ct));
        let ss_x = x25519(&self.x_secret, &server_share[MLKEM_CT..])?;
        let mut secret = Zeroizing::new(Vec::with_capacity(64));
        secret.extend_from_slice(ss_m.as_slice());
        secret.extend_from_slice(ss_x.as_ref());
        Ok(SharedSecret::from(secret.as_slice()))
    }

    fn pub_key(&self) -> &[u8] {
        &self.share
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}

/// O provedor `ring` com X25519MLKEM768 na frente dos grupos clássicos.
pub fn provider() -> CryptoProvider {
    let mut p = rustls::crypto::ring::default_provider();
    p.kx_groups.insert(0, X25519MLKEM768);
    p
}

pub fn provider_arc() -> Arc<CryptoProvider> {
    Arc::new(provider())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
    use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection};

    fn configs(client_groups: Option<Vec<&'static dyn SupportedKxGroup>>) -> (ClientConfig, ServerConfig) {
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let der = CertificateDer::from(cert.cert.der().to_vec());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()));
        let server = ServerConfig::builder_with_provider(provider_arc())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![der.clone()], key)
            .unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(der).unwrap();
        let mut cp = provider();
        if let Some(g) = client_groups {
            cp.kx_groups = g;
        }
        let client = ClientConfig::builder_with_provider(Arc::new(cp))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        (client, server)
    }

    fn handshake(client: ClientConfig, server: ServerConfig) -> (ClientConnection, ServerConnection) {
        let mut c = ClientConnection::new(Arc::new(client), ServerName::try_from("localhost").unwrap()).unwrap();
        let mut s = ServerConnection::new(Arc::new(server)).unwrap();
        for _ in 0..10 {
            let mut buf = Vec::new();
            c.write_tls(&mut buf).unwrap();
            s.read_tls(&mut buf.as_slice()).unwrap();
            s.process_new_packets().unwrap();
            let mut buf = Vec::new();
            s.write_tls(&mut buf).unwrap();
            c.read_tls(&mut buf.as_slice()).unwrap();
            c.process_new_packets().unwrap();
            if !c.is_handshaking() && !s.is_handshaking() {
                break;
            }
        }
        assert!(!c.is_handshaking());
        (c, s)
    }

    #[test]
    fn negotiates_x25519mlkem768() {
        let (client, server) = configs(None);
        let (c, s) = handshake(client, server);
        assert_eq!(c.negotiated_key_exchange_group().unwrap().name(), NamedGroup::X25519MLKEM768);
        assert_eq!(s.negotiated_key_exchange_group().unwrap().name(), NamedGroup::X25519MLKEM768);
    }

    #[test]
    fn falls_back_to_x25519_with_a_classical_peer() {
        // Cliente só clássico contra o nosso servidor: X25519, sem erro.
        let (client, server) = configs(Some(rustls::crypto::ring::DEFAULT_KX_GROUPS.to_vec()));
        let (c, _) = handshake(client, server);
        assert_eq!(c.negotiated_key_exchange_group().unwrap().name(), NamedGroup::X25519);
    }

    /// Interoperabilidade com uma implementação independente (Cloudflare,
    /// que serve a API de senhas vazadas): `cargo test -p omapasswd-core
    /// interop -- --ignored`.
    #[test]
    #[ignore = "conecta a api.pwnedpasswords.com"]
    fn interop_with_cloudflare() {
        use std::io::{Read, Write};
        let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let config = ClientConfig::builder_with_provider(provider_arc())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let host = "api.pwnedpasswords.com";
        let conn = ClientConnection::new(Arc::new(config), ServerName::try_from(host).unwrap()).unwrap();
        let mut tls = rustls::StreamOwned::new(conn, std::net::TcpStream::connect((host, 443)).unwrap());
        tls.write_all(b"GET /range/5BAA6 HTTP/1.1\r\nHost: api.pwnedpasswords.com\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut first = [0u8; 12];
        tls.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"HTTP/1.1 200");
        assert_eq!(tls.conn.negotiated_key_exchange_group().unwrap().name(), NamedGroup::X25519MLKEM768);
    }

    #[test]
    fn rejects_malformed_shares() {
        assert!(X25519MLKEM768.start_and_complete(&[0u8; 100]).is_err());
        let kx = X25519MLKEM768.start().unwrap();
        assert_eq!(kx.pub_key().len(), MLKEM_PK + X_LEN);
        assert!(kx.complete(&[1u8; MLKEM_CT]).is_err());
        // X25519 de ordem baixa (zero) é recusado.
        let kx = X25519MLKEM768.start().unwrap();
        let mut share = kx.pub_key().to_vec();
        share[MLKEM_PK..].fill(0);
        assert!(X25519MLKEM768.start_and_complete(&share).is_err());
    }
}
