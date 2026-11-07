//! Chave de identidade do servidor e atestação dos certificados TLS.
//!
//! A chave fica em `IDENTITY_PATH` (padrão `/data/identity.key`, modo 0600),
//! com as rotações em `<IDENTITY_PATH>.rotations.json`. A cada 10 minutos o
//! servidor se conecta ao proxy (`ATTEST_TLS_ADDR`, com SNI do `PUBLIC_URL`),
//! lê o certificado folha apresentado e assina a lista de certificados vistos
//! nos últimos 30 dias. Rotações feitas por `admin identity rotate` são
//! recarregadas nesse mesmo ciclo.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use omapasswd_core::crypto::server_identity::{
    CertAttestation, IdentityDocument, KeyRotation, ServerIdentity, cert_hash, display_fingerprint,
};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};

/// Certificados vistos há mais que isto saem da atestação.
const KEEP_CERT_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const MAX_CERTS: usize = 5;

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("arquivo de identidade: {0}")]
    Io(#[from] std::io::Error),
    #[error("arquivo de identidade inválido: {0}")]
    Invalid(String),
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn rotations_path(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".rotations.json");
    PathBuf::from(p)
}

/// Lê a chave, ou cria uma nova se o arquivo não existir.
pub fn load_or_create(path: &Path) -> Result<(ServerIdentity, Vec<KeyRotation>), IdentityError> {
    let identity = match std::fs::read(path) {
        Ok(bytes) => {
            let hex = String::from_utf8(bytes)
                .map_err(|_| IdentityError::Invalid("não é texto".into()))?;
            let raw = hex::decode(hex.trim())
                .map_err(|_| IdentityError::Invalid("não é hexadecimal".into()))?;
            let arr: [u8; 64] = raw
                .try_into()
                .map_err(|_| IdentityError::Invalid("tamanho errado".into()))?;
            ServerIdentity::from_bytes(arr)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let id =
                ServerIdentity::generate().map_err(|e| IdentityError::Invalid(e.to_string()))?;
            write_secret(path, &hex::encode(id.secret_bytes()))?;
            tracing::info!(fingerprint = %display_fingerprint(&id.public_key()), "chave de identidade criada");
            id
        }
        Err(e) => return Err(e.into()),
    };
    let rotations = match std::fs::read(rotations_path(path)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| IdentityError::Invalid(e.to_string()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    Ok((identity, rotations))
}

/// Grava de forma atômica, com permissão só para o dono.
fn write_secret(path: &Path, content: &str) -> Result<(), IdentityError> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(content.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// `admin identity rotate`: gera a nova chave, guarda a rotação assinada.
pub fn rotate(path: &Path) -> Result<String, IdentityError> {
    let (current, mut rotations) = load_or_create(path)?;
    let (next, rotation) = current
        .rotate(now_ms())
        .map_err(|e| IdentityError::Invalid(e.to_string()))?;
    rotations.push(rotation);
    let json = serde_json::to_string_pretty(&rotations)
        .map_err(|e| IdentityError::Invalid(e.to_string()))?;
    write_secret(&rotations_path(path), &json)?;
    write_secret(path, &hex::encode(next.secret_bytes()))?;
    Ok(display_fingerprint(&next.public_key()))
}

struct Inner {
    identity: ServerIdentity,
    rotations: Vec<KeyRotation>,
    /// (hash do certificado, visto pela última vez em)
    certs: Vec<([u8; 32], i64)>,
    attestation: Option<CertAttestation>,
}

/// Estado da identidade compartilhado pelas rotas.
#[derive(Clone)]
pub struct Identity {
    inner: Arc<RwLock<Inner>>,
    path: Option<PathBuf>,
}

impl Identity {
    pub fn new(
        identity: ServerIdentity,
        rotations: Vec<KeyRotation>,
        path: Option<PathBuf>,
    ) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner {
                identity,
                rotations,
                certs: Vec::new(),
                attestation: None,
            })),
            path,
        }
    }

    /// Identidade efêmera (testes e servidor sem `IDENTITY_PATH`).
    pub fn ephemeral() -> Self {
        Self::new(
            ServerIdentity::generate().expect("gerador do sistema"),
            Vec::new(),
            None,
        )
    }

    pub fn fingerprint(&self) -> String {
        display_fingerprint(&self.inner.read().expect("lock").identity.public_key())
    }

    /// Registra um certificado visto agora e assina a atestação de novo.
    pub fn observe(&self, cert_der: &[u8]) {
        self.observe_hash(cert_hash(cert_der), now_ms());
    }

    pub fn observe_hash(&self, hash: [u8; 32], now: i64) {
        let mut inner = self.inner.write().expect("lock");
        inner
            .certs
            .retain(|(h, seen)| *h != hash && now - seen < KEEP_CERT_MS);
        inner.certs.insert(0, (hash, now));
        inner.certs.truncate(MAX_CERTS);
        let hashes: Vec<[u8; 32]> = inner.certs.iter().map(|(h, _)| *h).collect();
        inner.attestation = inner.identity.attest(&hashes, now).ok();
    }

    /// Recarrega a chave do disco (depois de `admin identity rotate`).
    pub fn reload(&self) {
        let Some(path) = &self.path else { return };
        match load_or_create(path) {
            Ok((identity, rotations)) => {
                let mut inner = self.inner.write().expect("lock");
                if identity.public_key() != inner.identity.public_key() {
                    tracing::info!(fingerprint = %display_fingerprint(&identity.public_key()), "nova chave de identidade carregada");
                }
                inner.identity = identity;
                inner.rotations = rotations;
                let hashes: Vec<[u8; 32]> = inner.certs.iter().map(|(h, _)| *h).collect();
                inner.attestation = if hashes.is_empty() {
                    None
                } else {
                    inner.identity.attest(&hashes, now_ms()).ok()
                };
            }
            Err(e) => tracing::error!(%e, "não foi possível recarregar a identidade"),
        }
    }

    /// Assina a cabeça de um log de cofre.
    pub fn sign_head(
        &self,
        vault_id: &str,
        log: &str,
        seq: u64,
        hash: &[u8],
    ) -> Option<omapasswd_core::crypto::server_identity::SignedHead> {
        self.inner
            .read()
            .expect("lock")
            .identity
            .sign_head(vault_id, log, seq, hash, now_ms())
            .ok()
    }

    pub fn document(&self) -> Option<IdentityDocument> {
        let inner = self.inner.read().expect("lock");
        // Sem certificado atestado o documento não serve para nada: 503.
        if inner.certs.is_empty() {
            return None;
        }
        Some(IdentityDocument {
            public_key: inner.identity.public_key().as_bytes().to_vec(),
            rotations: inner.rotations.clone(),
            attestation: inner.attestation.clone()?,
        })
    }
}

/// Lê o certificado folha que `addr` apresenta para `server_name`.
pub async fn fetch_certificate(addr: &str, server_name: &str) -> Result<Vec<u8>, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(ObserveOnly(provider)))
        .with_no_client_auth();
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    let name = ServerName::try_from(server_name.to_owned()).map_err(|e| e.to_string())?;
    let tcp = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::net::TcpStream::connect(addr),
    )
    .await
    .map_err(|_| "tempo esgotado".to_owned())?
    .map_err(|e| e.to_string())?;
    let tls = tokio::time::timeout(Duration::from_secs(10), connector.connect(name, tcp))
        .await
        .map_err(|_| "tempo esgotado no TLS".to_owned())?
        .map_err(|e| e.to_string())?;
    let certs = tls
        .get_ref()
        .1
        .peer_certificates()
        .ok_or("sem certificado")?;
    Ok(certs.first().ok_or("sem certificado")?.as_ref().to_vec())
}

/// Atesta periodicamente o certificado servido pelo proxy.
pub fn spawn_attestor(identity: Identity, addr: String, server_name: String) {
    tokio::spawn(async move {
        loop {
            identity.reload();
            let wait = match fetch_certificate(&addr, &server_name).await {
                Ok(der) => {
                    identity.observe(&der);
                    Duration::from_secs(600)
                }
                Err(e) => {
                    // Na subida o proxy pode ainda não ter o certificado.
                    tracing::warn!(%addr, %e, "não foi possível ler o certificado do proxy para atestar");
                    Duration::from_secs(15)
                }
            };
            tokio::time::sleep(wait).await;
        }
    });
}

/// Aceita qualquer certificado: aqui o servidor só *observa* o que o próprio
/// proxy apresenta, para atestar; a confiança é decidida pelo cliente.
#[derive(Debug)]
struct ObserveOnly(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for ObserveOnly {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}
