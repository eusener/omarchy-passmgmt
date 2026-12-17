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

/// 503 de `/v1/identity`: o servidor ainda não leu um certificado válido do
/// proxy (subida, ou proxy inacessível).
pub const ERROR_ATTESTATION_PENDING: &str = "attestation_pending";
/// 503 de `/v1/identity`: o certificado que o proxy apresenta não vale para o
/// domínio configurado no servidor (`DOMAIN`/`PUBLIC_URL` errado).
pub const ERROR_ATTESTATION_NAME_MISMATCH: &str = "attestation_name_mismatch";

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
    /// Entrada de criação do log de membros (`MemberEntry` em JSON), assinada.
    #[serde(with = "crate::b64")]
    pub genesis: Vec<u8>,
    /// Entrega da chave da época 0 (`VaultGrant` em JSON), assinada.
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    #[serde(with = "crate::b64")]
    pub auth_secret: Vec<u8>,
    pub device: DeviceInfo,
    /// Asserção da chave de segurança, quando a conta exige segundo fator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_factor: Option<SecondFactorAnswer>,
}

/// `GET /v1/account`: dados da conta autenticada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountResponse {
    pub account_id: String,
    pub email: String,
    #[serde(with = "crate::b64")]
    pub key_record: Vec<u8>,
    pub identity_generation: u32,
    /// Assinatura da conta sobre `key_record`, depois que um dispositivo o
    /// alterou (método de desbloqueio novo ou removido).
    #[serde(default, with = "crate::b64::option")]
    pub key_record_signature: Option<Vec<u8>>,
    /// Registrar dispositivo novo exige a chave de segurança.
    #[serde(default)]
    pub require_second_factor: bool,
    #[serde(default)]
    pub second_factors: Vec<SecondFactorInfo>,
}

/// Chave de segurança cadastrada como segundo fator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecondFactorInfo {
    #[serde(with = "crate::b64")]
    pub credential_id: Vec<u8>,
    pub name: String,
    pub created_at: i64,
}

/// `POST /v1/account/key-record`: registro alterado e assinado pela conta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRecordUpdate {
    #[serde(with = "crate::b64")]
    pub key_record: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

/// `POST /v1/account/second-factor/register`: começa o cadastro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecondFactorStart {
    pub name: String,
}

/// Desafio WebAuthn (`publicKey` das opções de criação ou de asserção).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondFactorChallenge {
    pub challenge_id: String,
    pub options: serde_json::Value,
}

/// Resposta da chave ao desafio (`RegisterPublicKeyCredential` ou `PublicKeyCredential`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondFactorAnswer {
    pub challenge_id: String,
    pub credential: serde_json::Value,
}

/// `POST /v1/account/second-factor/require`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecondFactorRequire {
    pub required: bool,
}

/// Corpo do 401 de `/v1/login` quando falta a chave de segurança.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondFactorRequired {
    pub error: String,
    pub challenge_id: String,
    pub options: serde_json::Value,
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
        Vec::<String>::deserialize(d)?.iter().map(|t| crate::b64::decode(t).map_err(serde::de::Error::custom)).collect()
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

/// Cabeça de um log: última sequência e hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogHead {
    pub seq: u64,
    #[serde(with = "crate::b64")]
    pub hash: Vec<u8>,
}

/// `GET /v1/vaults`: cofres a que a conta tem acesso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultSummary {
    pub vault_id: String,
    pub permission: String,
    pub members: LogHead,
    /// `None` enquanto o cofre não tem itens.
    pub items: Option<LogHead>,
}

/// `POST /v1/vaults`: cofre novo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateVaultRequest {
    pub vault: NewVault,
}

/// Entradas do log de membros (`MemberEntry` em JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberEntries {
    pub entries: Vec<EncodedBytes>,
    /// Cabeça do log assinada pelo servidor (`SignedHead` em JSON).
    #[serde(default)]
    pub server_head: Option<EncodedBytes>,
}

/// `POST /v1/vaults/{id}/members`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppendMemberEntry {
    #[serde(with = "crate::b64")]
    pub entry: Vec<u8>,
}

/// Entregas de chave para a conta autenticada (`VaultGrant` em JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantList {
    pub grants: Vec<EncodedBytes>,
}

/// `PUT /v1/vaults/{id}/grants`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutGrant {
    #[serde(with = "crate::b64")]
    pub grant: Vec<u8>,
}

/// Uma entrada do log de itens com o envelope cifrado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRecord {
    /// `ItemEntry` em JSON, assinada pelo autor.
    #[serde(with = "crate::b64")]
    pub entry: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub envelope: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRecords {
    pub records: Vec<ItemRecord>,
    /// Cabeça do log assinada pelo servidor (`SignedHead` em JSON).
    #[serde(default)]
    pub server_head: Option<EncodedBytes>,
}

/// Resposta 409: a cabeça mudou; o cliente refaz sobre a nova e reassina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadConflict {
    pub error: String,
    pub head: Option<LogHead>,
}

/// Resposta 201 de um envio: a nova cabeça assinada pelo servidor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppendResponse {
    #[serde(default)]
    pub server_head: Option<EncodedBytes>,
}

/// Bytes em base64url, para listas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EncodedBytes(#[serde(with = "crate::b64")] pub Vec<u8>);

/// `POST /v1/vaults/{id}/checkpoints` e `GET /v1/vaults/{id}/checkpoint`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointBody {
    /// `Checkpoint` em JSON, assinado.
    #[serde(with = "crate::b64")]
    pub checkpoint: Vec<u8>,
}

/// `POST /v1/accounts/lookup`: chaves públicas de contas do servidor, por
/// e-mail (para compartilhar) ou por id (para mostrar membros e saber se um
/// gerente ainda existe). Contas inexistentes simplesmente não aparecem.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountLookup {
    #[serde(default)]
    pub emails: Vec<String>,
    #[serde(default)]
    pub account_ids: Vec<String>,
}

/// Uma conta encontrada. O cliente nunca confia nestas chaves sem conferir a
/// impressão digital ou compará-las com as que já fixou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountPublic {
    pub account_id: String,
    pub email: String,
    /// `AccountPublicKeys::to_bytes`.
    #[serde(with = "crate::b64")]
    pub public_keys: Vec<u8>,
    /// Declarações de troca de chave (`KeyChangeStatement`), da mais antiga
    /// para a mais nova: quem fixou uma chave anterior segue a cadeia.
    #[serde(default)]
    pub key_changes: Vec<EncodedBytes>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountLookupResponse {
    pub accounts: Vec<AccountPublic>,
}

/// 409 de `POST /v1/vaults/{id}/items` quando a entrada usa uma época que já
/// foi encerrada: o cliente recifra na época atual e tenta de novo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpochConflict {
    pub error: String,
    pub epoch: u32,
}

/// `POST /v1/vaults/{id}/changes`: entradas do log de membros (`MemberEntry`
/// em JSON) e entregas (`VaultGrant` em JSON), aplicadas juntas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberChanges {
    pub entries: Vec<EncodedBytes>,
    pub grants: Vec<EncodedBytes>,
}

/// `POST /v1/account/key-change`: fluxo de conta comprometida. Tudo novo:
/// Secret Key (implícita no verificador), salt, chaves e registro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyChangeRequest {
    /// `KeyChangeStatement` serializada, assinada pela chave antiga e pela nova.
    #[serde(with = "crate::b64")]
    pub statement: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub key_record: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub kdf_salt: Vec<u8>,
    pub kdf_params: KdfParamsDto,
    #[serde(with = "crate::b64")]
    pub auth_secret: Vec<u8>,
}
