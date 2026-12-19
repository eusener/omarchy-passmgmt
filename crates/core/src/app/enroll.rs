//! Entrada de um dispositivo numa conta: primeiro acesso com Secret Key e
//! senha, e cadastro de conta nova com convite.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::crypto::account::{AccountKeyRecord, UnlockedAccount, unlock_with_password};
use crate::crypto::kdf::{self, KdfParams, KdfSalt, SecretKey};
use crate::crypto::sign::SigningPublicKey;
use crate::net::{self, SecureClient};
use omapasswd_proto::api::{
    AccountResponse, DeviceInfo, LoginRequest, PreloginRequest, PreloginResponse, SessionResponse,
};
use omapasswd_proto::b64;
use secrecy::SecretString;

use super::Error;
use super::device::{AccountError, DeviceFile, Sealer, now_ms, save, seal_device_key, seal_token};
use crate::crypto::pairing::{NewDevice as PairingDevice, PairingPayload, QrData};
use crate::crypto::server_identity::display_fingerprint;
use omapasswd_proto::api::{PairingFetchRequest, PairingFetchResponse, PairingOfferResponse, PairingRequestBody};

/// Pedido de primeiro acesso.
pub struct FirstAccess<'a> {
    pub server_url: &'a str,
    pub email: &'a str,
    pub password: &'a SecretString,
    pub secret_key: &'a str,
    /// Impressão digital que o usuário confirmou; `None` na primeira chamada.
    pub confirmed_fingerprint: Option<&'a str>,
    pub device_name: &'a str,
    /// Tipo do dispositivo na lista da conta: `desktop` ou `mobile`.
    pub device_kind: &'a str,
    /// Chave de segurança e PIN, para contas que exigem o segundo fator.
    pub second_factor: Option<(std::sync::Arc<dyn crate::crypto::fido::Authenticator>, Option<String>)>,
}

/// Primeiro acesso em um dispositivo novo. Na primeira chamada (sem impressão
/// digital confirmada) só sonda o servidor e devolve `NeedsConfirmation`.
pub async fn first_access(
    data_dir: &Path,
    sealer: &dyn Sealer,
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
        device: DeviceInfo { name: req.device_name.to_owned(), kind: req.device_kind.to_owned() },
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
        let (_, origin) = crate::crypto::fido::relying_party(req.server_url)
            .ok_or_else(|| AccountError::Invalid("endereço do servidor".into()))?;
        let options = challenge.options.clone();
        let credential =
            tokio::task::spawn_blocking(move || crate::crypto::fido::answer_challenge(&*auth, &options, &origin, pin))
                .await
                .map_err(|e| AccountError::Invalid(e.to_string()))?
                .map_err(AccountError::SecurityKey)?;
        let answer = omapasswd_proto::api::SecondFactorAnswer { challenge_id: challenge.challenge_id, credential };
        r = http.post(client.url("/v1/login")).json(&login(Some(answer))).send().await?;
        if r.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AccountError::SecurityKey(crate::crypto::fido::FidoError::Other(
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
        sealer,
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
    sealer: &dyn Sealer,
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
        crate::crypto::sign::SigningSecretKey::generate().map_err(|e| AccountError::Invalid(e.to_string()))?;
    let cert = crate::crypto::device::DeviceCertificate::issue(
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
    save(data_dir, sealer, &device)?;
    Ok(device)
}

/// Depois do fluxo de conta comprometida: o arquivo do dispositivo passa a
/// guardar a nova Secret Key e o novo registro, o token e a chave do
/// dispositivo são selados de novo com a chave de conta nova, e a conta nova
/// emite outro certificado para este dispositivo.
#[allow(clippy::too_many_arguments)]
pub async fn rekey_device(
    data_dir: &Path,
    sealer: &dyn Sealer,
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
        None => crate::crypto::sign::SigningSecretKey::generate().map_err(|e| AccountError::Invalid(e.to_string()))?,
    };
    let cert = crate::crypto::device::DeviceCertificate::issue(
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
    save(data_dir, sealer, device)
}

/// Pedido de cadastro com convite.
pub struct Register<'a> {
    pub server_url: &'a str,
    pub invite: &'a str,
    pub email: &'a str,
    pub password: &'a SecretString,
    pub confirmed_fingerprint: Option<&'a str>,
    pub device_name: &'a str,
    /// Tipo do dispositivo na lista da conta: `desktop` ou `mobile`.
    pub device_kind: &'a str,
    /// Parâmetros da KDF; os testes usam o piso para não gastar 128 MiB.
    pub kdf: KdfParams,
}

/// Cria a conta: as chaves nascem aqui, e o servidor recebe só as públicas,
/// as privadas cifradas e o verificador. Como no primeiro acesso, a primeira
/// chamada só sonda o servidor e pede a confirmação da impressão digital.
pub async fn register(
    data_dir: &Path,
    sealer: &dyn Sealer,
    req: Register<'_>,
) -> Result<(DeviceFile, UnlockedAccount, SecureClient), AccountError> {
    use crate::crypto::account::{create_account, new_id};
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
        device: DeviceInfo { name: req.device_name.to_owned(), kind: req.device_kind.to_owned() },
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
        sealer,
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

// ---------------------------------------------------------------------------
// Pareamento por QR, do lado do dispositivo novo
// ---------------------------------------------------------------------------

const PAIRING_POLL: Duration = Duration::from_secs(2);

/// Troca o QR de pareamento mostrado pelo dispositivo logado pela carga com a
/// Secret Key, o e-mail e a chave do servidor que ele conhece. Depois, falta
/// só a senha mestra ([`first_access`] com [`payload_fingerprint`]).
pub async fn pair_join(qr_text: &str) -> Result<PairingPayload, Error> {
    let qr = QrData::parse(qr_text).map_err(|e| Error::Invalid(e.to_string()))?;
    // A chave do servidor ainda não é conhecida: a sessão usa a que ele
    // apresenta, e ela é conferida com a que vem do outro dispositivo.
    let (presented, _) = net::first_contact(&qr.server_url, now_ms())
        .await
        .map_err(|e| Error::Unavailable(format!("servidor inacessível: {e}")))?;
    let (client, _) = SecureClient::connect(&qr.server_url, &presented, now_ms())
        .await
        .map_err(|e| Error::Unavailable(e.to_string()))?;
    let expired = || Error::NotFound("QR expirado ou já usado: gere outro no dispositivo logado".into());
    let r = client
        .http()
        .get(client.url(&format!("/v1/pairings/{}/offer", qr.pairing_id)))
        .send()
        .await
        .map_err(Error::internal)?;
    if !r.status().is_success() {
        return Err(expired());
    }
    let offer: PairingOfferResponse = r.json().await.map_err(Error::internal)?;
    let (request, device) = PairingDevice::request(&qr, &offer.offer)
        .map_err(|_| Error::Internal("a chave do QR não confere com a do servidor".into()))?;
    let fetch_token = b64::encode(&crate::crypto::random_array::<32>().map_err(Error::internal)?);
    let r = client
        .http()
        .post(client.url(&format!("/v1/pairings/{}/request", qr.pairing_id)))
        .json(&PairingRequestBody { request, fetch_token: fetch_token.clone() })
        .send()
        .await
        .map_err(Error::internal)?;
    if !r.status().is_success() {
        return Err(expired());
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let response = loop {
        if tokio::time::Instant::now() > deadline {
            return Err(Error::Unavailable("o dispositivo logado não respondeu".into()));
        }
        let r = client
            .http()
            .post(client.url(&format!("/v1/pairings/{}/fetch", qr.pairing_id)))
            .json(&PairingFetchRequest { fetch_token: fetch_token.clone() })
            .send()
            .await
            .map_err(Error::internal)?;
        if r.status().is_success() {
            let got: PairingFetchResponse = r.json().await.map_err(Error::internal)?;
            if let Some(resp) = got.response {
                break resp;
            }
        }
        tokio::time::sleep(PAIRING_POLL).await;
    };
    let payload = device.open_payload(&response).map_err(Error::internal)?;
    if payload.server_identity.as_deref() != Some(b64::encode(presented.as_bytes()).as_str()) {
        return Err(Error::Internal(
            "o servidor apresentou uma identidade diferente da que o outro dispositivo conhece".into(),
        ));
    }
    Ok(payload)
}

/// Impressão digital da chave que veio do outro dispositivo, já conferida.
pub fn payload_fingerprint(payload: &PairingPayload) -> Result<String, Error> {
    let bytes = b64::decode(payload.server_identity.as_deref().unwrap_or_default()).map_err(Error::internal)?;
    let key = SigningPublicKey::from_bytes(&bytes).map_err(Error::internal)?;
    Ok(display_fingerprint(&key))
}

// ---------------------------------------------------------------------------
// QR do Emergency Kit
// ---------------------------------------------------------------------------

/// O QR impresso no Emergency Kit: `omapasswd-kit:1:<servidor>|<e-mail>|<Secret Key>`.
/// Não traz a impressão digital do servidor: quem entra por ele confere a
/// impressão digital como no primeiro acesso digitado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KitQr {
    pub server_url: String,
    pub email: String,
    pub secret_key: String,
}

impl KitQr {
    pub const PREFIX: &'static str = "omapasswd-kit:1:";

    pub fn parse(text: &str) -> Result<Self, Error> {
        let invalid = || Error::Invalid("este QR não é de um Emergency Kit do omapasswd".into());
        let rest = text.trim().strip_prefix(Self::PREFIX).ok_or_else(invalid)?;
        let parts: Vec<&str> = rest.split('|').collect();
        let [server_url, email, secret_key] = parts[..] else {
            return Err(invalid());
        };
        if server_url.is_empty() || email.is_empty() || secret_key.is_empty() {
            return Err(invalid());
        }
        SecretKey::parse(secret_key).map_err(|e| Error::Invalid(format!("Secret Key em formato inválido: {e}")))?;
        Ok(Self { server_url: server_url.into(), email: email.into(), secret_key: secret_key.into() })
    }

    pub fn encode(&self) -> String {
        format!("{}{}|{}|{}", Self::PREFIX, self.server_url, self.email, self.secret_key)
    }
}

// ---------------------------------------------------------------------------
// Entrada atômica (celular): tudo numa pasta temporária, renomeada no fim
// ---------------------------------------------------------------------------

/// Pasta temporária da entrada, dentro da pasta das contas. Ela não tem
/// `device.json` na raiz, então nunca aparece como conta.
pub const PENDING_DIR: &str = ".pending";

pub fn pending_dir(accounts_root: &Path) -> PathBuf {
    accounts_root.join(PENDING_DIR)
}

/// Apaga o que sobrou de uma entrada interrompida. Chamado ao abrir o app.
pub fn clean_pending(accounts_root: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(pending_dir(accounts_root)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Contas com pasta neste aparelho, pelo nome da pasta (o `device.json` pode
/// estar selado com uma chave perdida, então não é lido).
pub fn account_folders(accounts_root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(accounts_root) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n != PENDING_DIR)
        .collect();
    ids.sort();
    ids
}

/// O que a renomeação encontrou.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Committed {
    /// A pasta já era desta conta: o `cache.db` e os anexos foram mantidos, só
    /// o `device.json` foi trocado. O registro antigo deste aparelho continua
    /// na lista de dispositivos da conta, para ser revogado.
    pub reused_cache: bool,
    /// Contas de outra pessoa que estavam no aparelho e foram apagadas.
    pub removed_accounts: Vec<String>,
}

/// Termina a entrada feita em [`pending_dir`]: move a conta para a pasta
/// definitiva. Uma pasta da mesma conta é reaproveitada (só o `device.json`
/// muda). Outras contas no aparelho (uma conta por aparelho) só são apagadas
/// com `replace_other`, depois de o usuário confirmar; sem isso, a entrada
/// falha e nada muda.
pub fn commit_pending(accounts_root: &Path, account_id: &str, replace_other: bool) -> Result<Committed, Error> {
    let staged = pending_dir(accounts_root).join(account_id);
    if !staged.join("device.json").is_file() {
        return Err(Error::NotFound("a entrada não terminou: comece de novo".into()));
    }
    let others: Vec<String> = account_folders(accounts_root).into_iter().filter(|id| id != account_id).collect();
    if !others.is_empty() && !replace_other {
        return Err(Error::Invalid("este aparelho já tem outra conta: confirme para apagá-la".into()));
    }
    for id in &others {
        std::fs::remove_dir_all(accounts_root.join(id)).map_err(Error::internal)?;
    }
    let target = accounts_root.join(account_id);
    let reused_cache = target.is_dir();
    if reused_cache {
        std::fs::rename(staged.join("device.json"), target.join("device.json")).map_err(Error::internal)?;
    } else {
        std::fs::rename(&staged, &target).map_err(Error::internal)?;
    }
    clean_pending(accounts_root).map_err(Error::internal)?;
    Ok(Committed { reused_cache, removed_accounts: others })
}
