//! API HTTP do servidor, versão 1 (prefixo `/v1`).

use serde::{Deserialize, Serialize};

/// Versão do protocolo da API implementada por este crate.
pub const PROTOCOL_VERSION: u32 = 1;

/// `GET /v1/info`: versões e requisitos do servidor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoResponse {
    pub server_version: String,
    /// Versões de protocolo aceitas.
    pub protocols: Vec<u32>,
    /// Clientes abaixo desta versão funcionam offline, mas não sincronizam.
    pub min_client_version: String,
}

/// Corpo de erro de toda resposta não 2xx.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    /// Código estável, para o cliente decidir o que fazer.
    pub error: String,
    /// Mensagem legível, sem dados sensíveis.
    pub message: String,
}

/// Parâmetros do Argon2id de uma conta, como trafegam na API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParamsDto {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

/// Dispositivo que está entrando na conta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub name: String,
    /// `desktop`, `cli`, `mobile`.
    pub kind: String,
}

/// Cofre Pessoal enviado no cadastro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewVault {
    pub vault_id: String,
    /// Entrega da chave do cofre para a própria conta (época 0).
    #[serde(with = "crate::b64")]
    pub grant: Vec<u8>,
}

/// `POST /v1/accounts`: cadastro com convite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub invite: String,
    /// Gerado pelo cliente: entra na derivação das chaves antes do cadastro.
    pub account_id: String,
    pub email: String,
    #[serde(with = "crate::b64")]
    pub kdf_salt: Vec<u8>,
    pub kdf_params: KdfParamsDto,
    #[serde(with = "crate::b64")]
    pub auth_secret: Vec<u8>,
    /// `AccountKeyRecord` serializado (chaves públicas, privadas cifradas, embrulhos).
    #[serde(with = "crate::b64")]
    pub key_record: Vec<u8>,
    pub personal_vault: NewVault,
    pub device: DeviceInfo,
}

/// Sessão criada no cadastro ou no login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionResponse {
    pub account_id: String,
    pub device_id: String,
    /// Token opaco; vai no cabeçalho `Authorization: Bearer`.
    pub session_token: String,
    /// Segundos até expirar.
    pub expires_in: u64,
}

/// `POST /v1/prelogin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreloginRequest {
    pub email: String,
}

/// Resposta do pré-login. Para e-mails inexistentes, o servidor devolve dados
/// plausíveis e estáveis, indistinguíveis dos de uma conta real.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreloginResponse {
    pub account_id: String,
    #[serde(with = "crate::b64")]
    pub kdf_salt: Vec<u8>,
    pub kdf_params: KdfParamsDto,
}

/// `POST /v1/login`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    #[serde(with = "crate::b64")]
    pub auth_secret: Vec<u8>,
    pub device: DeviceInfo,
}

/// `GET /v1/account`: dados da conta autenticada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountResponse {
    pub account_id: String,
    pub email: String,
    #[serde(with = "crate::b64")]
    pub key_record: Vec<u8>,
    pub identity_generation: u32,
}

/// Dispositivo da conta, na listagem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSummary {
    pub device_id: String,
    pub name: String,
    pub kind: String,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub current: bool,
    /// `DeviceCertificate` em JSON, assinado pela conta.
    #[serde(default, with = "crate::b64::option")]
    pub certificate: Option<Vec<u8>>,
}

/// `POST /v1/devices/{id}/revoke`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevokeDeviceRequest {
    /// "roubado ou perdido": o cliente oferece o fluxo de conta comprometida.
    #[serde(default)]
    pub lost_or_stolen: bool,
    /// `DeviceRevocation` em JSON, assinada pela conta.
    #[serde(default, with = "crate::b64::option")]
    pub revocation: Option<Vec<u8>>,
}

/// `PUT /v1/devices/{id}/certificate`: o dispositivo publica a própria chave certificada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCertificateBody {
    #[serde(with = "crate::b64")]
    pub certificate: Vec<u8>,
}

/// `GET /v1/devices/revocations`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationList {
    #[serde(with = "b64_list")]
    pub revocations: Vec<Vec<u8>>,
}

mod b64_list {
    use serde::{Deserialize, Deserializer, Serializer, ser::SerializeSeq};

    pub fn serialize<S: Serializer>(v: &[Vec<u8>], s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(v.len()))?;
        for b in v {
            seq.serialize_element(&crate::b64::encode(b))?;
        }
        seq.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec<u8>>, D::Error> {
        Vec::<String>::deserialize(d)?
            .iter()
            .map(|t| crate::b64::decode(t).map_err(serde::de::Error::custom))
            .collect()
    }
}

/// `POST /v1/pairings`: o dispositivo logado publica a chave efêmera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingCreateRequest {
    #[serde(with = "crate::b64")]
    pub offer: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingCreateResponse {
    pub pairing_id: String,
    pub expires_in: u64,
}

/// `GET /v1/pairings/{id}/offer`: chave efêmera, para o dispositivo novo conferir pelo hash do QR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingOfferResponse {
    #[serde(with = "crate::b64")]
    pub offer: Vec<u8>,
}

/// `POST /v1/pairings/{id}/request`: pedido do dispositivo novo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingRequestBody {
    #[serde(with = "crate::b64")]
    pub request: Vec<u8>,
    /// Segredo do dispositivo novo para buscar a resposta depois.
    pub fetch_token: String,
}

/// `GET /v1/pairings/{id}`: o dispositivo logado espera o pedido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingStatus {
    #[serde(default, with = "crate::b64::option")]
    pub request: Option<Vec<u8>>,
}

/// `POST /v1/pairings/{id}/response`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingResponseBody {
    #[serde(with = "crate::b64")]
    pub response: Vec<u8>,
}

/// `POST /v1/pairings/{id}/fetch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingFetchRequest {
    pub fetch_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingFetchResponse {
    #[serde(default, with = "crate::b64::option")]
    pub response: Option<Vec<u8>>,
}
