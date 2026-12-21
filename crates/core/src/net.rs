//! Cliente HTTPS que confia no servidor pela chave de identidade fixada.
//!
//! 1. **Sondagem:** uma conexão que aceita qualquer certificado, guarda o
//!    SHA-256 do certificado folha e baixa só `GET /v1/identity` (sem
//!    credenciais).
//! 2. **Conferência:** o documento precisa vir da chave fixada (ou de uma
//!    cadeia de rotações assinada a partir dela) e atestar exatamente o
//!    certificado capturado. No primeiro acesso, o usuário confere a
//!    impressão digital antes de fixar.
//! 3. **Sessão:** o cliente usado para tudo o mais só aceita, já no
//!    handshake TLS, certificados presentes na atestação conferida. Um
//!    intermediário é cortado antes de qualquer credencial ser enviada.
//!
//! A validação por CA não é exigida: a atestação pela chave fixada é mais
//! forte que ela e permite certificados autoassinados no homelab.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, RwLock};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};

use crate::crypto::server_identity::{self, IdentityDocument, IdentityError, Verified, cert_hash};
use crate::crypto::sign::SigningPublicKey;

/// Erros de conexão com o servidor.
#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("rede: {0}")]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Identity(#[from] IdentityError),
    #[error("TLS: {0}")]
    Tls(String),
    #[error("o servidor ainda não publicou a atestação do certificado; tente de novo em instantes")]
    NotReady,
    /// O servidor avisou (por um canal ainda não verificado) que o certificado
    /// do proxy não vale para o domínio dele. Só muda a mensagem.
    #[error(
        "o servidor está mal configurado: o certificado dele não vale para o domínio configurado. Avise o administrador do servidor."
    )]
    ServerMisconfigured,
}

/// Maior corpo de 503 que o cliente lê para achar o código.
const MAX_ERROR_BODY: usize = 4096;

/// Lê só o código (`error`) do corpo de um 503 de `/v1/identity`. O texto do
/// servidor nunca é usado: o canal ainda não foi verificado.
async fn unavailable_reason(mut response: reqwest::Response) -> NetError {
    let mut body = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_ERROR_BODY {
            return NetError::NotReady;
        }
    }
    match serde_json::from_slice::<omapasswd_proto::api::ErrorBody>(&body) {
        Ok(b) if b.error == omapasswd_proto::api::ERROR_ATTESTATION_NAME_MISMATCH => NetError::ServerMisconfigured,
        _ => NetError::NotReady,
    }
}

#[derive(Debug)]
struct Verifier {
    provider: Arc<rustls::crypto::CryptoProvider>,
    /// `None`: sondagem, aceita tudo. `Some`: só os hashes atestados.
    allowed: Option<Arc<RwLock<HashSet<[u8; 32]>>>>,
    seen: Arc<Mutex<Option<[u8; 32]>>>,
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let hash = cert_hash(end_entity.as_ref());
        *self.seen.lock().expect("mutex") = Some(hash);
        match &self.allowed {
            None => Ok(ServerCertVerified::assertion()),
            Some(set) if set.read().expect("lock").contains(&hash) => Ok(ServerCertVerified::assertion()),
            Some(_) => Err(rustls::Error::General("certificado não atestado pela chave do servidor".into())),
        }
    }

    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

fn http_client(verifier: Verifier) -> Result<reqwest::Client, NetError> {
    let provider = verifier.provider.clone();
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| NetError::Tls(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(config)
        .https_only(true)
        // Servidor fora do ar desiste logo; a resposta pode demorar mais.
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(30))
        .build()?)
}

/// Instala o provedor de criptografia (ring) como padrão do processo, para
/// qualquer cliente HTTP criado sem configuração própria. Idempotente.
pub fn install_crypto_provider() {
    let _ = crate::crypto::tls_pq::provider().install_default();
}

/// `ring` com a troca híbrida X25519MLKEM768 na frente (ver `crypto::tls_pq`).
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    crate::crypto::tls_pq::provider_arc()
}

/// Sondagem: baixa o documento de identidade e o hash do certificado servido.
pub async fn probe(base_url: &str) -> Result<(IdentityDocument, [u8; 32]), NetError> {
    let seen = Arc::new(Mutex::new(None));
    let client = http_client(Verifier { provider: provider(), allowed: None, seen: seen.clone() })?;
    let response = client.get(format!("{}/v1/identity", base_url.trim_end_matches('/'))).send().await?;
    if response.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE {
        return Err(unavailable_reason(response).await);
    }
    let doc: IdentityDocument = response.error_for_status()?.json().await?;
    let hash = seen.lock().expect("mutex").ok_or_else(|| NetError::Tls("sem certificado".into()))?;
    Ok((doc, hash))
}

/// Primeiro acesso: devolve a chave e a impressão digital para o usuário
/// conferir. Só depois da confirmação a chave deve ser fixada.
pub async fn first_contact(base_url: &str, now: i64) -> Result<(SigningPublicKey, String), NetError> {
    let (doc, hash) = probe(base_url).await?;
    Ok(server_identity::first_contact(&doc, &hash, now)?)
}

/// Cliente da sessão, preso aos certificados atestados.
#[derive(Clone)]
pub struct SecureClient {
    http: reqwest::Client,
    base: String,
    allowed: Arc<RwLock<HashSet<[u8; 32]>>>,
}

impl SecureClient {
    /// Confere a identidade contra a chave fixada e monta o cliente da sessão.
    /// Se houve rotação válida, `Verified::current` traz a chave nova para fixar.
    pub async fn connect(
        base_url: &str,
        pinned: &SigningPublicKey,
        now: i64,
    ) -> Result<(SecureClient, Verified), NetError> {
        let (doc, hash) = probe(base_url).await?;
        let verified = server_identity::verify(pinned, &doc, &hash, now)?;
        let allowed: HashSet<[u8; 32]> =
            doc.attestation.cert_sha256.iter().filter_map(|h| <[u8; 32]>::try_from(h.as_slice()).ok()).collect();
        let allowed = Arc::new(RwLock::new(allowed));
        let http = http_client(Verifier {
            provider: provider(),
            allowed: Some(allowed.clone()),
            seen: Arc::new(Mutex::new(None)),
        })?;
        Ok((SecureClient { http, base: base_url.trim_end_matches('/').to_owned(), allowed }, verified))
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// Quantos certificados a sessão aceita (para diagnóstico).
    pub fn attested_count(&self) -> usize {
        self.allowed.read().expect("lock").len()
    }
}
