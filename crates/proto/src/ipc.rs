//! IPC local entre os clientes (GUI, CLI, host de native messaging) e o
//! daemon: JSON-RPC 2.0, uma mensagem por linha, num socket Unix acessível só
//! ao usuário. A primeira chamada de toda conexão é `hello`, que declara o
//! papel; cada papel tem uma lista fechada de métodos.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Papel de uma conexão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// O app desktop: acesso completo.
    Gui,
    /// O terminal: exige aprovação por sessão de terminal.
    Cli,
    /// A extensão do navegador, pelo host de native messaging.
    NativeHost,
}

/// Parâmetros de `hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub role: Role,
    /// Nome do cliente, para mensagens de aprovação.
    pub client: String,
    /// Origem da extensão que abriu o native host (`chrome-extension://<id>/`
    /// ou o ID do Firefox). Só serve para avisar da extensão com o ID antigo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

/// ID da extensão Chromium da chave antiga, perdida. Aceito no native
/// messaging até a troca terminar; ver `browser-extension` na spec.
pub const LEGACY_CHROMIUM_EXTENSION_ID: &str = "jplaacjndnnlppcdgafkfepeccmhibof";

/// A origem é a da extensão Chromium com o ID antigo?
pub fn is_legacy_extension_origin(origin: &str) -> bool {
    origin.strip_prefix("chrome-extension://").map(|r| r.trim_end_matches('/')) == Some(LEGACY_CHROMIUM_EXTENSION_ID)
}

/// Uma requisição JSON-RPC 2.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl Request {
    pub fn new(id: u64, method: &str, params: Value) -> Self {
        Self { jsonrpc: "2.0".into(), id: Value::from(id), method: method.into(), params }
    }
}

/// Uma resposta JSON-RPC 2.0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

/// Erro JSON-RPC, com códigos próprios a partir de -32000.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// Códigos de erro.
pub mod codes {
    pub const PARSE: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL: i64 = -32603;
    /// Método existe, mas não é permitido para o papel da conexão.
    pub const NOT_ALLOWED: i64 = -32001;
    /// O cofre está travado.
    pub const LOCKED: i64 = -32002;
    /// A primeira chamada precisa ser `hello`.
    pub const NO_HELLO: i64 = -32003;
    /// O usuário negou ou não respondeu a uma aprovação.
    pub const DENIED: i64 = -32004;
    /// Falha ao destravar (senha, Secret Key ou chave FIDO2).
    pub const UNLOCK_FAILED: i64 = -32005;
    pub const NOT_FOUND: i64 = -32006;
    pub const SYNC: i64 = -32007;
    /// O servidor não respondeu (rede, DNS, TLS).
    pub const UNAVAILABLE: i64 = -32008;
    /// O servidor apresentou outra chave para uma conta já conferida.
    pub const KEY_CHANGED: i64 = -32009;
    /// A conta exige a chave de segurança para registrar este dispositivo.
    pub const SECOND_FACTOR: i64 = -32010;
    /// Faz 14 dias que a senha mestra não é usada neste dispositivo.
    pub const PASSWORD_REQUIRED: i64 = -32011;
    /// A chave de segurança falhou (PIN, toque, chave ausente ou sem suporte).
    pub const SECURITY_KEY: i64 = -32012;
    /// O site exige verificação do usuário e o último desbloqueio completo
    /// foi há mais de 5 minutos: reverifique (`reverify`) e tente de novo.
    pub const UV_REQUIRED: i64 = -32013;
    /// Já existe uma passkey desta conta no site (`excludeCredentials`).
    pub const PASSKEY_EXISTS: i64 = -32014;
    /// A chave SSH importada é protegida por senha: informe `passphrase`.
    pub const PASSPHRASE_REQUIRED: i64 = -32015;
}

impl Response {
    pub fn ok(id: Value, result: Value) -> Self {
        Self { jsonrpc: "2.0".into(), id, result: Some(result), error: None }
    }

    pub fn err(id: Value, code: i64, message: impl Into<String>) -> Self {
        Self { jsonrpc: "2.0".into(), id, result: None, error: Some(RpcError { code, message: message.into() }) }
    }
}

/// Evento enviado pelo daemon às conexões da GUI (sem `id`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    pub jsonrpc: String,
    pub method: String,
    pub params: Value,
}
