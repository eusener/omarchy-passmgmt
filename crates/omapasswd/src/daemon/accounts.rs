//! Contas deste dispositivo: primeiro acesso, desbloqueio offline e o arquivo
//! `device.json` de cada conta.
//!
//! ```text
//! <data_dir>/<account_id>/device.json   servidor, e-mail, Secret Key, chave do servidor fixada,
//!                                        key_record em cache, token de sessão cifrado
//! <data_dir>/<account_id>/cache.db       cache local (só texto cifrado)
//! <data_dir>/CACHEDIR.TAG                para ferramentas de backup pularem a pasta
//! ```
//!
//! A Secret Key fica no dispositivo (modo 0600). Sozinha ela não decifra nada:
//! falta a senha mestra. O token de sessão e a chave do dispositivo ficam
//! cifrados com uma chave local derivada das chaves privadas da conta, então
//! só servem depois do desbloqueio, e continuam abrindo quando outro
//! dispositivo troca a chave de conta (remoção de um método de desbloqueio).

use std::path::{Path, PathBuf};

use omapasswd_core::crypto::account::{AccountKeyRecord, UnlockedAccount, unlock_with_password};
use omapasswd_core::crypto::envelope::Padding;
use omapasswd_core::crypto::kdf::{self, KdfParams, KdfSalt, SecretKey};
use omapasswd_core::crypto::sign::SigningPublicKey;
use omapasswd_core::crypto::{Envelope, Purpose};
use omapasswd_core::net::{self, SecureClient};
use omapasswd_proto::api::{
    AccountResponse, DeviceInfo, LoginRequest, PreloginRequest, PreloginResponse, SessionResponse,
};
use omapasswd_proto::b64;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};

/// O que o dispositivo guarda sobre uma conta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceFile {
    pub server_url: String,
    pub email: String,
    pub account_id: String,
    pub device_id: String,
    /// Secret Key no formato de exibição.
    pub secret_key: String,
    /// Chave de identidade do servidor fixada (base64url).
    pub server_identity: String,
    /// `AccountKeyRecord` em cache, para destravar sem rede.
    pub key_record: AccountKeyRecord,
    /// Token de sessão cifrado com a chave local da conta (base64url).
    pub session_token: String,
    /// Quando a senha mestra foi usada pela última vez (regra dos 14 dias).
    #[serde(default)]
    pub password_used_at: i64,
    /// Chave de assinatura deste dispositivo, cifrada com a chave local da conta (base64url).
    #[serde(default)]
    pub device_key: String,
    /// Certificado da chave do dispositivo, emitido pela conta.
    #[serde(default)]
    pub device_certificate: Option<omapasswd_core::crypto::device::DeviceCertificate>,
}

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    /// A mesma mensagem para senha errada, Secret Key errada e e-mail
    /// inexistente: não revela qual segredo falhou.
    #[error("e-mail, senha ou Secret Key incorretos")]
    BadCredentials,
    /// Parâmetros públicos (anteriores à autenticação): dizer o motivo não
    /// revela nada sobre a senha ou a Secret Key.
    #[error(
        "o servidor pediu parâmetros de derivação abaixo do mínimo seguro ({0}); isso pode ser um ataque para facilitar a quebra da senha"
    )]
    WeakKdf(String),
    #[error("Secret Key em formato inválido: {0}")]
    SecretKeyFormat(String),
    #[error("confirme a impressão digital do servidor: {fingerprint}")]
    NeedsConfirmation { fingerprint: String },
    #[error("a impressão digital confirmada não é a do servidor")]
    FingerprintMismatch,
    #[error("convite inválido, expirado ou já usado")]
    InviteRejected,
    #[error("já existe uma conta com esse e-mail")]
    EmailTaken,
    #[error(
        "esta conta exige a chave de segurança para registrar um dispositivo novo: conecte a chave e informe o PIN"
    )]
    SecondFactorRequired,
    #[error("{0}")]
    SecurityKey(omapasswd_core::crypto::fido::FidoError),
    #[error(transparent)]
    Net(#[from] net::NetError),
    #[error("rede: {0}")]
    Http(#[from] reqwest::Error),
    #[error("servidor respondeu {0}")]
    Server(u16),
    #[error("arquivo da conta: {0}")]
    Io(#[from] std::io::Error),
    #[error("arquivo da conta inválido: {0}")]
    Invalid(String),
}

/// Rótulo da chave local que sela o token e a chave do dispositivo.
const LOCAL_SEAL: &str = "device-file";

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Pasta de uma conta.
pub fn account_dir(data_dir: &Path, account_id: &str) -> PathBuf {
    data_dir.join(account_id)
}

/// Contas já configuradas neste dispositivo.
pub fn load_all(data_dir: &Path) -> Vec<DeviceFile> {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return Vec::new();
    };
    let mut out: Vec<DeviceFile> = entries
        .flatten()
        .filter_map(|e| std::fs::read(e.path().join("device.json")).ok())
        .filter_map(|b| serde_json::from_slice(&b).ok())
        .collect();
    out.sort_by(|a, b| a.email.cmp(&b.email));
    out
}

/// Grava o `device.json` de forma atômica, modo 0600, e o `CACHEDIR.TAG`.
pub fn save(data_dir: &Path, device: &DeviceFile) -> Result<(), AccountError> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    std::fs::create_dir_all(data_dir)?;
    std::fs::set_permissions(data_dir, std::fs::Permissions::from_mode(0o700))?;
    let tag = data_dir.join("CACHEDIR.TAG");
    if !tag.exists() {
        std::fs::write(
            &tag,
            "Signature: 8a477f597d28d172789f06886806bc55\n# omapasswd: cache cifrado e Secret Key deste dispositivo.\n# Não inclua esta pasta em backups do home: use o backup do próprio omapasswd.\n",
        )?;
    }
    let dir = account_dir(data_dir, &device.account_id);
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let path = dir.join("device.json");
    let tmp = dir.join("device.json.tmp");
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(device).map_err(|e| AccountError::Invalid(e.to_string()))?)?;
    f.sync_all()?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

impl DeviceFile {
    pub fn server_key(&self) -> Result<SigningPublicKey, AccountError> {
        let bytes =
            b64::decode(&self.server_identity).map_err(|_| AccountError::Invalid("chave do servidor".into()))?;
        SigningPublicKey::from_bytes(&bytes).map_err(|_| AccountError::Invalid("chave do servidor".into()))
    }

    /// Destrava offline com a senha mestra e a Secret Key guardada.
    pub fn unlock(&self, password: &SecretString) -> Result<UnlockedAccount, AccountError> {
        let sk = SecretKey::parse(&self.secret_key).map_err(|e| AccountError::SecretKeyFormat(e.to_string()))?;
        let (unlocked, _auth) =
            unlock_with_password(&self.key_record, password, &sk).map_err(|_| AccountError::BadCredentials)?;
        Ok(unlocked)
    }

    pub fn session_token(&self, unlocked: &UnlockedAccount) -> Result<String, AccountError> {
        let bytes = b64::decode(&self.session_token).map_err(|_| AccountError::Invalid("token".into()))?;
        let plain = Envelope::from_bytes(bytes)
            .open(&unlocked.local_key(LOCAL_SEAL), Purpose::LocalCache, &[self.account_id.as_bytes(), b"session"])
            .map_err(|_| AccountError::Invalid("token".into()))?;
        String::from_utf8(plain.to_vec()).map_err(|_| AccountError::Invalid("token".into()))
    }
}

fn seal_device_key(
    unlocked: &UnlockedAccount,
    key: &omapasswd_core::crypto::sign::SigningSecretKey,
) -> Result<String, AccountError> {
    let env = Envelope::seal(
        &unlocked.local_key(LOCAL_SEAL),
        Purpose::DeviceKey,
        &[unlocked.account_id.as_bytes(), b"device-key"],
        key.expose(),
        Padding::None,
    )
    .map_err(|e| AccountError::Invalid(e.to_string()))?;
    Ok(b64::encode(env.as_bytes()))
}

impl DeviceFile {
    /// A chave deste dispositivo, decifrada com a conta destravada.
    pub fn device_signing_key(
        &self,
        unlocked: &UnlockedAccount,
    ) -> Option<omapasswd_core::crypto::sign::SigningSecretKey> {
        let bytes = b64::decode(&self.device_key).ok()?;
        let plain = Envelope::from_bytes(bytes)
            .open(&unlocked.local_key(LOCAL_SEAL), Purpose::DeviceKey, &[self.account_id.as_bytes(), b"device-key"])
            .ok()?;
        Some(omapasswd_core::crypto::sign::SigningSecretKey::from_bytes(plain.as_slice().try_into().ok()?))
    }
}

fn seal_token(unlocked: &UnlockedAccount, token: &str) -> Result<String, AccountError> {
    let env = Envelope::seal(
        &unlocked.local_key(LOCAL_SEAL),
        Purpose::LocalCache,
        &[unlocked.account_id.as_bytes(), b"session"],
        token.as_bytes(),
        Padding::None,
    )
    .map_err(|e| AccountError::Invalid(e.to_string()))?;
    Ok(b64::encode(env.as_bytes()))
}

/// Pedido de primeiro acesso.
pub struct FirstAccess<'a> {
    pub server_url: &'a str,
    pub email: &'a str,
    pub password: &'a SecretString,
    pub secret_key: &'a str,
    /// Impressão digital que o usuário confirmou; `None` na primeira chamada.
    pub confirmed_fingerprint: Option<&'a str>,
    pub device_name: &'a str,
    /// Chave de segurança e PIN, para contas que exigem o segundo fator.
    pub second_factor: Option<(std::sync::Arc<dyn omapasswd_core::crypto::fido::Authenticator>, Option<String>)>,
}

/// Primeiro acesso em um dispositivo novo. Na primeira chamada (sem impressão
/// digital confirmada) só sonda o servidor e devolve `NeedsConfirmation`.
pub async fn first_access(
    data_dir: &Path,
    req: FirstAccess<'_>,
) -> Result<(DeviceFile, UnlockedAccount, SecureClient), AccountError> {
    let sk = SecretKey::parse(req.secret_key).map_err(|e| AccountError::SecretKeyFormat(e.to_string()))?;
    let (server_key, fingerprint) = net::first_contact(req.server_url, now_ms()).await?;
    match req.confirmed_fingerprint {
        None => return Err(AccountError::NeedsConfirmation { fingerprint }),
        Some(f) if f != fingerprint => return Err(AccountError::FingerprintMismatch),
        Some(_) => {}
    }
    let (client, _) = SecureClient::connect(req.server_url, &server_key, now_ms()).await?;
    let http = client.http();
    let pre: PreloginResponse = http
        .post(client.url("/v1/prelogin"))
        .json(&PreloginRequest { email: req.email.to_owned() })
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let params = KdfParams {
        memory_kib: pre.kdf_params.memory_kib,
        iterations: pre.kdf_params.iterations,
        parallelism: pre.kdf_params.parallelism,
    };
    let salt = KdfSalt(pre.kdf_salt.clone().try_into().map_err(|_| AccountError::BadCredentials)?);
    // O piso da KDF é conferido aqui: um servidor que rebaixa os parâmetros é recusado.
    if params.check().is_err() {
        return Err(AccountError::WeakKdf(format!("{} MiB, {} passadas", params.memory_kib / 1024, params.iterations)));
    }
    let derived = kdf::derive(req.password, &sk, &salt, &params, pre.account_id.as_bytes())
        .map_err(|_| AccountError::BadCredentials)?;
    let login = |second_factor| LoginRequest {
        email: req.email.to_owned(),
        auth_secret: derived.auth.expose().to_vec(),
        device: DeviceInfo { name: req.device_name.to_owned(), kind: "desktop".into() },
        second_factor,
    };
    let mut r = http.post(client.url("/v1/login")).json(&login(None)).send().await?;
    if r.status() == reqwest::StatusCode::UNAUTHORIZED {
        let body: serde_json::Value = r.json().await.unwrap_or_default();
        if body["error"] != "second_factor_required" {
            return Err(AccountError::BadCredentials);
        }
        // Senha e Secret Key certas; falta a chave. O cliente monta o
        // clientDataJSON com a origem sintética https://<host>.
        let Some((auth, pin)) = req.second_factor.clone() else {
            return Err(AccountError::SecondFactorRequired);
        };
        let challenge: omapasswd_proto::api::SecondFactorRequired =
            serde_json::from_value(body).map_err(|e| AccountError::Invalid(e.to_string()))?;
        let (_, origin) = omapasswd_core::crypto::fido::relying_party(req.server_url)
            .ok_or_else(|| AccountError::Invalid("endereço do servidor".into()))?;
        let options = challenge.options.clone();
        let credential = tokio::task::spawn_blocking(move || {
            omapasswd_core::crypto::fido::answer_challenge(&*auth, &options, &origin, pin)
        })
        .await
        .map_err(|e| AccountError::Invalid(e.to_string()))?
        .map_err(AccountError::SecurityKey)?;
        let answer = omapasswd_proto::api::SecondFactorAnswer { challenge_id: challenge.challenge_id, credential };
        r = http.post(client.url("/v1/login")).json(&login(Some(answer))).send().await?;
        if r.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AccountError::SecurityKey(omapasswd_core::crypto::fido::FidoError::Other(
                "o servidor recusou a chave de segurança".into(),
            )));
        }
    }
    if !r.status().is_success() {
        return Err(AccountError::Server(r.status().as_u16()));
    }
    let session: SessionResponse = r.json().await?;
    let me: AccountResponse = http
        .get(client.url("/v1/account"))
        .bearer_auth(&session.session_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let record: AccountKeyRecord =
        serde_json::from_slice(&me.key_record).map_err(|e| AccountError::Invalid(e.to_string()))?;
    let (unlocked, _) = unlock_with_password(&record, req.password, &sk).map_err(|_| AccountError::BadCredentials)?;
    let device = finish_device(
        data_dir,
        &client,
        NewDevice { server_url: req.server_url, email: req.email, sk: &sk, server_key: &server_key, record, session },
        &unlocked,
    )
    .await?;
    Ok((device, unlocked, client))
}

/// O que o dispositivo sabe ao terminar o primeiro acesso ou o cadastro.
struct NewDevice<'a> {
    server_url: &'a str,
    email: &'a str,
    sk: &'a SecretKey,
    server_key: &'a SigningPublicKey,
    record: AccountKeyRecord,
    session: SessionResponse,
}

/// Grava `device.json` e publica a chave do dispositivo, certificada pela
/// conta (os outros dispositivos a usam para autenticar a comparação na rede local).
async fn finish_device(
    data_dir: &Path,
    client: &SecureClient,
    n: NewDevice<'_>,
    unlocked: &UnlockedAccount,
) -> Result<DeviceFile, AccountError> {
    let http = client.http();
    let mut device = DeviceFile {
        server_url: n.server_url.trim_end_matches('/').to_owned(),
        email: n.email.trim().to_lowercase(),
        account_id: n.session.account_id.clone(),
        device_id: n.session.device_id.clone(),
        secret_key: n.sk.to_display().to_string(),
        server_identity: b64::encode(n.server_key.as_bytes()),
        key_record: n.record,
        session_token: seal_token(unlocked, &n.session.session_token)?,
        password_used_at: now_ms(),
        device_key: String::new(),
        device_certificate: None,
    };
    let device_key =
        omapasswd_core::crypto::sign::SigningSecretKey::generate().map_err(|e| AccountError::Invalid(e.to_string()))?;
    let cert = omapasswd_core::crypto::device::DeviceCertificate::issue(
        &unlocked.private.sign,
        &device.account_id,
        &device.device_id,
        &device_key.public_key(),
        now_ms(),
    )
    .map_err(|e| AccountError::Invalid(e.to_string()))?;
    http.put(client.url(&format!("/v1/devices/{}/certificate", device.device_id)))
        .bearer_auth(&n.session.session_token)
        .json(&omapasswd_proto::api::DeviceCertificateBody {
            certificate: serde_json::to_vec(&cert).expect("serializa"),
        })
        .send()
        .await?
        .error_for_status()?;
    device.device_key = seal_device_key(unlocked, &device_key)?;
    device.device_certificate = Some(cert);
    save(data_dir, &device)?;
    Ok(device)
}

/// Depois do fluxo de conta comprometida: o arquivo do dispositivo passa a
/// guardar a nova Secret Key e o novo registro, o token e a chave do
/// dispositivo são selados de novo com a chave de conta nova, e a conta nova
/// emite outro certificado para este dispositivo.
#[allow(clippy::too_many_arguments)]
pub async fn rekey_device(
    data_dir: &Path,
    client: &SecureClient,
    token: &str,
    device: &mut DeviceFile,
    old: &UnlockedAccount,
    new: &UnlockedAccount,
    record: AccountKeyRecord,
    secret_key: &SecretKey,
) -> Result<(), AccountError> {
    let device_key = match device.device_signing_key(old) {
        Some(k) => k,
        None => omapasswd_core::crypto::sign::SigningSecretKey::generate()
            .map_err(|e| AccountError::Invalid(e.to_string()))?,
    };
    let cert = omapasswd_core::crypto::device::DeviceCertificate::issue(
        &new.private.sign,
        &device.account_id,
        &device.device_id,
        &device_key.public_key(),
        now_ms(),
    )
    .map_err(|e| AccountError::Invalid(e.to_string()))?;
    client
        .http()
        .put(client.url(&format!("/v1/devices/{}/certificate", device.device_id)))
        .bearer_auth(token)
        .json(&omapasswd_proto::api::DeviceCertificateBody {
            certificate: serde_json::to_vec(&cert).expect("serializa"),
        })
        .send()
        .await?
        .error_for_status()?;
    device.key_record = record;
    device.secret_key = secret_key.to_display().to_string();
    device.session_token = seal_token(new, token)?;
    device.device_key = seal_device_key(new, &device_key)?;
    device.device_certificate = Some(cert);
    device.password_used_at = now_ms();
    save(data_dir, device)
}

/// Pedido de cadastro com convite.
pub struct Register<'a> {
    pub server_url: &'a str,
    pub invite: &'a str,
    pub email: &'a str,
    pub password: &'a SecretString,
    pub confirmed_fingerprint: Option<&'a str>,
    pub device_name: &'a str,
    /// Parâmetros da KDF; os testes usam o piso para não gastar 128 MiB.
    pub kdf: KdfParams,
}

/// Cria a conta: as chaves nascem aqui, e o servidor recebe só as públicas,
/// as privadas cifradas e o verificador. Como no primeiro acesso, a primeira
/// chamada só sonda o servidor e pede a confirmação da impressão digital.
pub async fn register(
    data_dir: &Path,
    req: Register<'_>,
) -> Result<(DeviceFile, UnlockedAccount, SecureClient), AccountError> {
    use omapasswd_core::crypto::account::{create_account, new_id};
    use omapasswd_proto::api::{KdfParamsDto, NewVault, RegisterRequest};

    let (server_key, fingerprint) = net::first_contact(req.server_url, now_ms()).await?;
    match req.confirmed_fingerprint {
        None => return Err(AccountError::NeedsConfirmation { fingerprint }),
        Some(f) if f != fingerprint => return Err(AccountError::FingerprintMismatch),
        Some(_) => {}
    }
    let (client, _) = SecureClient::connect(req.server_url, &server_key, now_ms()).await?;
    let account_id = new_id().map_err(|e| AccountError::Invalid(e.to_string()))?;
    let new = create_account(&account_id, req.password, req.kdf).map_err(|e| AccountError::Invalid(e.to_string()))?;
    let p = new.record.kdf_params;
    let body = RegisterRequest {
        invite: req.invite.trim().to_owned(),
        account_id,
        email: req.email.trim().to_lowercase(),
        kdf_salt: new.record.kdf_salt.0.to_vec(),
        kdf_params: KdfParamsDto { memory_kib: p.memory_kib, iterations: p.iterations, parallelism: p.parallelism },
        auth_secret: new.auth.expose().to_vec(),
        key_record: serde_json::to_vec(&new.record).map_err(|e| AccountError::Invalid(e.to_string()))?,
        personal_vault: NewVault {
            vault_id: new.personal_vault.vault_id.clone(),
            genesis: serde_json::to_vec(&new.personal_vault.genesis).expect("serializa"),
            grant: serde_json::to_vec(&new.personal_vault.grant).expect("serializa"),
        },
        device: DeviceInfo { name: req.device_name.to_owned(), kind: "desktop".into() },
    };
    let r = client.http().post(client.url("/v1/accounts")).json(&body).send().await?;
    match r.status().as_u16() {
        200 => {}
        403 => return Err(AccountError::InviteRejected),
        409 => return Err(AccountError::EmailTaken),
        s => return Err(AccountError::Server(s)),
    }
    let session: SessionResponse = r.json().await?;
    let device = finish_device(
        data_dir,
        &client,
        NewDevice {
            server_url: req.server_url,
            email: req.email,
            sk: &new.secret_key,
            server_key: &server_key,
            record: new.record,
            session,
        },
        &new.unlocked,
    )
    .await?;
    Ok((device, new.unlocked, client))
}
