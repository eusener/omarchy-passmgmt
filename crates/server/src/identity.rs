//! Chave de identidade do servidor e atestação dos certificados TLS.
//!
//! A chave fica em `IDENTITY_PATH` (padrão `/data/identity.key`, modo 0600),
//! com as rotações em `<IDENTITY_PATH>.rotations.json`. O servidor se conecta
//! ao proxy (`ATTEST_TLS_ADDR`, com SNI do host do `PUBLIC_URL`), lê o
//! certificado folha apresentado e assina a lista de certificados vistos nos
//! últimos 30 dias.
//!
//! Só entra na atestação o certificado válido para o host público, conferido
//! pelo SAN (nome DNS ou IP, com curinga; o CN não conta). Um certificado com
//! outro nome, como o padrão do Traefik quando o `DOMAIN` está errado, é
//! descartado e vira um erro no log e um 503 `attestation_name_mismatch` em
//! `/v1/identity`.
//!
//! Depois de uma leitura que atestou, a próxima vem em 10 minutos. Sem isso
//! (proxy inacessível ou nome divergente), vem em 15 s nos primeiros 5 minutos
//! e em 45 s depois. Rotações feitas por `admin identity rotate` são
//! recarregadas a cada leitura.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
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

/// Host do endereço público, normalizado: sem esquema, caminho nem porta, em
/// minúsculas e sem o ponto final; IPv6 sem os colchetes. É o SNI e o nome
/// conferido na atestação, e o RP ID do segundo fator.
pub fn public_host(url: &str) -> Result<String, String> {
    let rest = url.trim();
    let rest = match rest.find("://") {
        Some(i) => &rest[i + 3..],
        None => rest,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err(format!("PUBLIC_URL sem host: {url:?}"));
    }
    server_name(&host)?;
    Ok(host)
}

/// O host como `ServerName` (nome DNS ou IP).
pub fn server_name(host: &str) -> Result<ServerName<'static>, String> {
    ServerName::try_from(host.to_owned()).map_err(|_| format!("host inválido: {host:?}"))
}

/// Dados de um certificado, só para exibir (log e `admin identity check`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertSummary {
    pub subject: String,
    pub issuer: String,
    pub sans: Vec<String>,
    pub not_before: String,
    pub not_after: String,
    pub sha256: String,
}

pub fn cert_summary(der: &[u8]) -> CertSummary {
    use x509_parser::extensions::GeneralName;
    let sha256 = hex::encode(cert_hash(der));
    let Ok((_, cert)) = x509_parser::parse_x509_certificate(der) else {
        let unknown = || "(ilegível)".to_owned();
        return CertSummary {
            subject: unknown(),
            issuer: unknown(),
            sans: Vec::new(),
            not_before: unknown(),
            not_after: unknown(),
            sha256,
        };
    };
    let mut sans = Vec::new();
    if let Ok(Some(ext)) = cert.subject_alternative_name() {
        for name in &ext.value.general_names {
            match name {
                GeneralName::DNSName(d) => sans.push((*d).to_owned()),
                GeneralName::IPAddress(b) => match b.len() {
                    4 => sans.push(std::net::Ipv4Addr::from(<[u8; 4]>::try_from(*b).expect("4")).to_string()),
                    16 => sans.push(std::net::Ipv6Addr::from(<[u8; 16]>::try_from(*b).expect("16")).to_string()),
                    _ => {}
                },
                _ => {}
            }
        }
    }
    CertSummary {
        subject: cert.subject().to_string(),
        issuer: cert.issuer().to_string(),
        sans,
        not_before: cert.validity().not_before.to_string(),
        not_after: cert.validity().not_after.to_string(),
        sha256,
    }
}

/// O certificado vale para `name` pelo SAN (DNS, IP ou curinga)? O CN não conta.
pub fn cert_valid_for(der: &[u8], name: &ServerName<'_>) -> Result<(), String> {
    let der = CertificateDer::from(der);
    let cert = webpki::EndEntityCert::try_from(&der).map_err(|e| format!("certificado ilegível: {e}"))?;
    cert.verify_is_valid_for_subject_name(name).map_err(|e| format!("{e:?}"))
}

/// Por que não há certificado válido atestado agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttestProblem {
    /// Não foi possível ler o certificado do proxy.
    Unreachable { addr: String, error: String },
    /// O proxy apresentou um certificado que não vale para o host público.
    NameMismatch { requested: String, subject: String, sans: Vec<String>, sha256: String },
}

impl std::fmt::Display for AttestProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AttestProblem::Unreachable { addr, error } => {
                write!(f, "não foi possível ler o certificado do proxy em {addr}: {error}")
            }
            AttestProblem::NameMismatch { requested, subject, sans, sha256 } => {
                let sans = if sans.is_empty() {
                    "nenhum (o nome só no CN não vale; o certificado precisa do host no SAN)".to_owned()
                } else {
                    sans.join(", ")
                };
                write!(
                    f,
                    "o certificado que o proxy apresenta não vale para {requested} (sujeito: {subject}; SANs: {sans}; \
                     SHA-256: {sha256}). Confira se DOMAIN/PUBLIC_URL é o mesmo domínio cadastrado no proxy"
                )
            }
        }
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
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
            let hex = String::from_utf8(bytes).map_err(|_| IdentityError::Invalid("não é texto".into()))?;
            let raw = hex::decode(hex.trim()).map_err(|_| IdentityError::Invalid("não é hexadecimal".into()))?;
            let arr: [u8; 64] = raw.try_into().map_err(|_| IdentityError::Invalid("tamanho errado".into()))?;
            ServerIdentity::from_bytes(arr)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let id = ServerIdentity::generate().map_err(|e| IdentityError::Invalid(e.to_string()))?;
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
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(content.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// `admin identity rotate`: gera a nova chave, guarda a rotação assinada.
pub fn rotate(path: &Path) -> Result<String, IdentityError> {
    let (current, mut rotations) = load_or_create(path)?;
    let (next, rotation) = current.rotate(now_ms()).map_err(|e| IdentityError::Invalid(e.to_string()))?;
    rotations.push(rotation);
    let json = serde_json::to_string_pretty(&rotations).map_err(|e| IdentityError::Invalid(e.to_string()))?;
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
    /// O problema da última leitura do proxy, se ela não atestou.
    last_problem: Option<AttestProblem>,
}

/// Estado da identidade compartilhado pelas rotas.
#[derive(Clone)]
pub struct Identity {
    inner: Arc<RwLock<Inner>>,
    path: Option<PathBuf>,
}

impl Identity {
    pub fn new(identity: ServerIdentity, rotations: Vec<KeyRotation>, path: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner {
                identity,
                rotations,
                certs: Vec::new(),
                attestation: None,
                last_problem: None,
            })),
            path,
        }
    }

    /// Identidade efêmera (testes e servidor sem `IDENTITY_PATH`).
    pub fn ephemeral() -> Self {
        Self::new(ServerIdentity::generate().expect("gerador do sistema"), Vec::new(), None)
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
        inner.last_problem = None;
        inner.certs.retain(|(h, seen)| *h != hash && now - seen < KEEP_CERT_MS);
        inner.certs.insert(0, (hash, now));
        inner.certs.truncate(MAX_CERTS);
        let hashes: Vec<[u8; 32]> = inner.certs.iter().map(|(h, _)| *h).collect();
        inner.attestation = inner.identity.attest(&hashes, now).ok();
    }

    /// Registra que a última leitura do proxy não atestou. A atestação já
    /// publicada continua valendo.
    pub fn record_problem(&self, problem: AttestProblem) {
        self.inner.write().expect("lock").last_problem = Some(problem);
    }

    /// O problema da última leitura, se ela não atestou.
    pub fn problem(&self) -> Option<AttestProblem> {
        self.inner.read().expect("lock").last_problem.clone()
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
                inner.attestation =
                    if hashes.is_empty() { None } else { inner.identity.attest(&hashes, now_ms()).ok() };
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
        self.inner.read().expect("lock").identity.sign_head(vault_id, log, seq, hash, now_ms()).ok()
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

/// Resultado de `admin identity check`: o texto e o código de saída
/// (0 vale, 1 não vale, 2 falta configuração ou o proxy não respondeu).
pub async fn check(public_url: Option<&str>, attest_addr: Option<&str>) -> (u8, String) {
    use std::fmt::Write;
    let mut out = String::new();
    let Some(url) = public_url.filter(|u| !u.trim().is_empty()) else {
        return (2, "PUBLIC_URL não definido: ele vem do compose do servidor (https://${DOMAIN}).\n".into());
    };
    let Some(addr) = attest_addr.filter(|a| !a.trim().is_empty()) else {
        return (
            2,
            "ATTEST_TLS_ADDR não definido: ele vem do compose do servidor (caddy:443, dokploy-traefik:443).\n".into(),
        );
    };
    let host = match public_host(url) {
        Ok(h) => h,
        Err(e) => return (2, format!("{e}\n")),
    };
    let _ = writeln!(out, "PUBLIC_URL        {url}   (host: {host})");
    let _ = writeln!(out, "ATTEST_TLS_ADDR   {addr}");
    let der = match fetch_certificate(addr, &host).await {
        Ok(d) => d,
        Err(e) => {
            let _ = writeln!(out, "Resultado         não foi possível ler o certificado de {addr}: {e}");
            return (2, out);
        }
    };
    let c = cert_summary(&der);
    let _ = writeln!(out, "Certificado       {}  (emissor: {})", c.subject, c.issuer);
    let _ = writeln!(out, "SANs              {}", if c.sans.is_empty() { "-".to_owned() } else { c.sans.join(", ") });
    let _ = writeln!(out, "Validade          {} → {}", c.not_before, c.not_after);
    let _ = writeln!(out, "SHA-256           {}", c.sha256);
    let name = server_name(&host).expect("public_host já validou");
    if cert_valid_for(&der, &name).is_ok() {
        let _ = writeln!(out, "Resultado         vale para {host}");
        (0, out)
    } else {
        let _ = writeln!(out, "Resultado         NÃO vale para {host}");
        if c.sans.is_empty() {
            let _ = writeln!(out, "O certificado não tem SAN: o nome só no CN não vale.");
        }
        let _ = writeln!(out, "Confira se DOMAIN (PUBLIC_URL) é o mesmo domínio cadastrado no proxy.");
        (1, out)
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
    let tcp = tokio::time::timeout(Duration::from_secs(10), tokio::net::TcpStream::connect(addr))
        .await
        .map_err(|_| "tempo esgotado".to_owned())?
        .map_err(|e| e.to_string())?;
    let tls = tokio::time::timeout(Duration::from_secs(10), connector.connect(name, tcp))
        .await
        .map_err(|_| "tempo esgotado no TLS".to_owned())?
        .map_err(|e| e.to_string())?;
    let certs = tls.get_ref().1.peer_certificates().ok_or("sem certificado")?;
    Ok(certs.first().ok_or("sem certificado")?.as_ref().to_vec())
}

/// Intervalos entre as leituras do certificado do proxy.
#[derive(Debug, Clone, Copy)]
pub struct AttestIntervals {
    /// Depois de uma leitura que atestou.
    pub ok: Duration,
    /// Sem atestação, durante os primeiros `fast_window` do problema.
    pub fast: Duration,
    /// Sem atestação, depois de `fast_window`.
    pub slow: Duration,
    pub fast_window: Duration,
}

impl Default for AttestIntervals {
    fn default() -> Self {
        Self {
            ok: Duration::from_secs(600),
            fast: Duration::from_secs(15),
            slow: Duration::from_secs(45),
            fast_window: Duration::from_secs(300),
        }
    }
}

/// De onde vem o certificado do proxy (nos testes, uma fonte controlada).
pub type CertSource = Box<dyn FnMut() -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send>> + Send>;

/// Atesta periodicamente o certificado servido pelo proxy, se ele valer para
/// `host` (o host normalizado do `PUBLIC_URL`).
pub fn spawn_attestor(identity: Identity, addr: String, host: String) {
    let source: CertSource = {
        let (addr, host) = (addr.clone(), host.clone());
        Box::new(move || {
            let (addr, host) = (addr.clone(), host.clone());
            Box::pin(async move { fetch_certificate(&addr, &host).await })
        })
    };
    tokio::spawn(run_attestor(identity, addr, host, source, AttestIntervals::default()));
}

/// O laço do atestador. Não termina.
pub async fn run_attestor(
    identity: Identity,
    addr: String,
    host: String,
    mut source: CertSource,
    intervals: AttestIntervals,
) {
    let name = match server_name(&host) {
        Ok(n) => n,
        Err(e) => {
            tracing::error!(%e, "PUBLIC_URL inválido: a atestação do certificado não vai rodar");
            return;
        }
    };
    let mut problem_since: Option<tokio::time::Instant> = None;
    let mut logged: Option<AttestProblem> = None;
    loop {
        identity.reload();
        let outcome = match source().await {
            Ok(der) => match cert_valid_for(&der, &name) {
                Ok(()) => Ok(der),
                Err(_) => {
                    let c = cert_summary(&der);
                    Err(AttestProblem::NameMismatch {
                        requested: host.clone(),
                        subject: c.subject,
                        sans: c.sans,
                        sha256: c.sha256,
                    })
                }
            },
            Err(error) => Err(AttestProblem::Unreachable { addr: addr.clone(), error }),
        };
        let wait = match outcome {
            Ok(der) => {
                identity.observe(&der);
                if logged.take().is_some() {
                    tracing::info!(%host, "atestação do certificado restabelecida");
                }
                problem_since = None;
                intervals.ok
            }
            Err(problem) => {
                if logged.as_ref() != Some(&problem) {
                    tracing::error!(problem = %problem, "certificado do proxy não atestado");
                } else {
                    tracing::debug!(problem = %problem, "certificado do proxy ainda não atestado");
                }
                identity.record_problem(problem.clone());
                logged = Some(problem);
                let since = *problem_since.get_or_insert_with(tokio::time::Instant::now);
                if since.elapsed() < intervals.fast_window { intervals.fast } else { intervals.slow }
            }
        };
        tokio::time::sleep(wait).await;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn cert(sans: &[&str]) -> Vec<u8> {
        rcgen::generate_simple_self_signed(sans.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
            .unwrap()
            .cert
            .der()
            .to_vec()
    }

    fn cn_only(cn: &str) -> Vec<u8> {
        let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        params.distinguished_name.push(rcgen::DnType::CommonName, cn);
        params.self_signed(&rcgen::KeyPair::generate().unwrap()).unwrap().der().to_vec()
    }

    fn valid(der: &[u8], host: &str) -> bool {
        cert_valid_for(der, &server_name(host).unwrap()).is_ok()
    }

    #[test]
    fn public_host_is_normalized() {
        assert_eq!(public_host("https://senhas.exemplo.com").unwrap(), "senhas.exemplo.com");
        assert_eq!(public_host("https://senhas.exemplo.com/").unwrap(), "senhas.exemplo.com");
        assert_eq!(public_host("https://senhas.exemplo.com:8443").unwrap(), "senhas.exemplo.com");
        assert_eq!(public_host("https://Host.Example.").unwrap(), "host.example");
        assert_eq!(public_host("https://Passwd.Castilho.dev.br:8443/").unwrap(), "passwd.castilho.dev.br");
        assert_eq!(public_host("https://[::1]:443").unwrap(), "::1");
        assert_eq!(public_host("https://10.0.0.5").unwrap(), "10.0.0.5");
        assert!(public_host("https://").is_err());
        assert!(public_host("").is_err());
    }

    #[test]
    fn public_host_keeps_the_rp_id_of_common_urls() {
        // O RP ID antigo: `trim_start_matches("https://").split(['/', ':'])`.
        for url in ["https://senhas.exemplo.com", "https://senhas.exemplo.com/", "https://senhas.exemplo.com:8443"] {
            let old = url.trim_start_matches("https://").split(['/', ':']).next().unwrap();
            assert_eq!(public_host(url).unwrap(), old);
        }
    }

    #[test]
    fn name_is_checked_by_san() {
        let exact = cert(&["passwd.castilho.dev.br"]);
        assert!(valid(&exact, "passwd.castilho.dev.br"));
        assert!(!valid(&exact, "castilho.dev.br"), "o caso do DOMAIN errado");

        let wildcard = cert(&["*.castilho.dev.br"]);
        assert!(valid(&wildcard, "passwd.castilho.dev.br"));
        assert!(!valid(&wildcard, "castilho.dev.br"));

        let ip = cert(&["10.0.0.5"]);
        assert!(valid(&ip, "10.0.0.5"));
        assert!(!valid(&ip, "10.0.0.6"));

        let cn = cn_only("senhas.exemplo.com");
        assert!(!valid(&cn, "senhas.exemplo.com"), "só CN não vale");
        assert!(cert_summary(&cn).sans.is_empty());
    }

    #[test]
    fn summary_shows_names_and_hash() {
        let der = cert(&["senhas.exemplo.com", "10.0.0.5"]);
        let s = cert_summary(&der);
        assert_eq!(s.sans, vec!["senhas.exemplo.com".to_owned(), "10.0.0.5".to_owned()]);
        assert_eq!(s.sha256, hex::encode(cert_hash(&der)));
        assert!(s.subject.contains("rcgen"), "{}", s.subject);
        assert!(!s.not_after.is_empty());
        assert_eq!(cert_summary(b"lixo").subject, "(ilegível)");
    }

    #[test]
    fn mismatch_message_points_to_the_fix() {
        let p = AttestProblem::NameMismatch {
            requested: "castilho.dev.br".into(),
            subject: "CN=TRAEFIK DEFAULT CERT".into(),
            sans: vec![],
            sha256: "2fba".into(),
        };
        let m = p.to_string();
        assert!(m.contains("castilho.dev.br") && m.contains("TRAEFIK DEFAULT CERT"));
        assert!(m.contains("DOMAIN/PUBLIC_URL") && m.contains("SAN"));
    }
}
