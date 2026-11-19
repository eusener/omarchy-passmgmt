//! Tipos de item do cofre e o seu esquema versionado.
//!
//! O item é serializado em JSON e cifrado inteiro num envelope (`crypto`). O
//! campo `schema` permite migrar itens antigos ao ler, sem precisar reescrever
//! o cofre de uma vez: a leitura passa o JSON por `migrate` até a versão atual.

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Versão atual do esquema dos itens.
pub const SCHEMA_VERSION: u32 = 1;

/// Milissegundos desde a época Unix.
pub type Timestamp = i64;

/// Um item do cofre, já decifrado. Zera os campos ao sair de escopo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Item {
    pub schema: u32,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub fields: Vec<CustomField>,
    #[serde(default)]
    pub attachments: Vec<AttachmentRef>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Quantas vezes o item foi usado (cópia, preenchimento), para ordenar a busca.
    #[serde(default)]
    pub use_count: u32,
    #[serde(default)]
    pub last_used_at: Option<Timestamp>,
    /// Marca de conflito resolvido automaticamente, mostrada ao usuário.
    #[serde(default)]
    pub conflict_resolved: bool,
    /// Alertas da Watchtower dispensados: um hash da senha do momento. O item
    /// volta à Watchtower quando a senha muda (ver `vault::watchtower`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watchtower_ignore: Option<String>,
    pub data: ItemData,
}

/// Dados específicos de cada tipo de item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
#[serde(tag = "type", rename_all = "snake_case")]
// A identidade é a maior variante (documentos e endereço); os itens decifrados
// são poucos e de vida curta, então não vale o Box em todo o código.
#[allow(clippy::large_enum_variant)]
pub enum ItemData {
    Login(Login),
    SecureNote,
    Card(Card),
    Identity(Identity),
    Document,
    SshKey(SshKey),
    WifiNetwork(WifiNetwork),
    Passkey(Passkey),
}

/// O tipo do item, sem os dados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Login,
    SecureNote,
    Card,
    Identity,
    Document,
    SshKey,
    WifiNetwork,
    Passkey,
}

impl ItemData {
    pub fn kind(&self) -> ItemKind {
        match self {
            ItemData::Login(_) => ItemKind::Login,
            ItemData::SecureNote => ItemKind::SecureNote,
            ItemData::Card(_) => ItemKind::Card,
            ItemData::Identity(_) => ItemKind::Identity,
            ItemData::Document => ItemKind::Document,
            ItemData::SshKey(_) => ItemKind::SshKey,
            ItemData::WifiNetwork(_) => ItemKind::WifiNetwork,
            ItemData::Passkey(_) => ItemKind::Passkey,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct Login {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub urls: Vec<LoginUrl>,
    /// URI `otpauth://totp/…` ou segredo Base32.
    #[serde(default)]
    pub totp: Option<String>,
    #[serde(default)]
    pub recovery_codes: Vec<RecoveryCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct LoginUrl {
    pub url: String,
    /// Exige correspondência exata de host, em vez do domínio registrável.
    #[serde(default)]
    pub exact_host: bool,
    /// Permite preencher em HTTP (roteadores, serviços de homelab), com aviso.
    #[serde(default)]
    pub allow_http: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct RecoveryCode {
    pub code: String,
    #[serde(default)]
    pub used: bool,
}

impl RecoveryCode {
    /// Lê os códigos de recuperação colados do site: um por linha ou separados
    /// por vírgula. Espaços dentro do código ficam (o Google mostra `1234 5678`),
    /// repetidos são descartados, e quem já estava marcado como usado continua.
    pub fn parse_list(text: &str, previous: &[RecoveryCode]) -> Vec<RecoveryCode> {
        let mut out: Vec<RecoveryCode> = Vec::new();
        for raw in text.split(['\n', '\r', ',', ';']) {
            let code = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            if code.is_empty() || out.iter().any(|c| c.code == code) {
                continue;
            }
            let used = previous.iter().any(|p| p.code == code && p.used);
            out.push(RecoveryCode { code, used });
        }
        out
    }

    /// Quantos códigos ainda não foram usados.
    pub fn remaining(codes: &[RecoveryCode]) -> usize {
        codes.iter().filter(|c| !c.used).count()
    }
}

impl Login {
    /// Marca (ou desmarca) o código de recuperação na posição `index`.
    pub fn mark_recovery_code(&mut self, index: usize, used: bool) -> bool {
        match self.recovery_codes.get_mut(index) {
            Some(c) => {
                c.used = used;
                true
            }
            None => false,
        }
    }
}

/// Chaves que esta versão não conhece, guardadas para não se perderem quando
/// uma versão mais nova acrescentar campos e o item passar por esta.
pub type ExtraFields = std::collections::BTreeMap<String, serde_json::Value>;

fn is_empty(s: &str) -> bool {
    s.is_empty()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct Card {
    #[serde(default)]
    pub holder: String,
    /// Só dígitos (a tela agrupa conforme a bandeira).
    #[serde(default)]
    pub number: String,
    /// `MM/AAAA`.
    #[serde(default)]
    pub expiry: String,
    #[serde(default)]
    pub cvv: String,
    #[serde(default)]
    pub pin: String,
    /// `visa`, `mastercard`, `elo`, `amex`, `hipercard` ou texto livre.
    #[serde(default)]
    pub brand: String,
    /// `credit`, `debit`, `multiple` ou vazio.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub kind: String,
    /// Banco emissor.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub issuer: String,
    /// `MM/AAAA`.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub valid_from: String,
    #[serde(flatten, default, skip_serializing_if = "ExtraFields::is_empty")]
    #[zeroize(skip)]
    pub extra: ExtraFields,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct Identity {
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub birth_date: String,
    #[serde(default)]
    pub address_line1: String,
    #[serde(default)]
    pub address_line2: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub postal_code: String,
    #[serde(default)]
    pub country: String,
    /// Documento único das versões anteriores (CPF, RG ou passaporte). Vai
    /// para `cpf` ou `other_document` em `migrate_document`. Sempre
    /// serializado, como antes, para itens antigos não mudarem de forma.
    #[serde(default)]
    pub document_number: String,
    /// `000.000.000-00`.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub cpf: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub rg: String,
    /// Órgão emissor do RG (SSP, DETRAN…).
    #[serde(default, skip_serializing_if = "is_empty")]
    pub rg_issuer: String,
    /// UF do RG.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub rg_state: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub cnh_number: String,
    /// A, B, AB, C, D, E…
    #[serde(default, skip_serializing_if = "is_empty")]
    pub cnh_category: String,
    /// `AAAA-MM-DD`.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub cnh_expiry: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub passport_number: String,
    /// `AAAA-MM-DD`.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub passport_expiry: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub other_document: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub address_number: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub neighborhood: String,
    #[serde(flatten, default, skip_serializing_if = "ExtraFields::is_empty")]
    #[zeroize(skip)]
    pub extra: ExtraFields,
}

impl Identity {
    /// Leva o `document_number` das versões anteriores para o campo novo: um
    /// CPF válido vai para `cpf` (formatado), o resto para `other_document`.
    /// Não sobrescreve um campo já preenchido; nesse caso o valor antigo fica
    /// onde está. Devolve se mudou algo.
    pub fn migrate_document(&mut self) -> bool {
        let old = self.document_number.trim();
        if old.is_empty() {
            return false;
        }
        let target = if super::formats::cpf_valid(old) { &mut self.cpf } else { &mut self.other_document };
        if !target.is_empty() {
            return false;
        }
        *target = if super::formats::cpf_valid(old) { super::formats::mask_cpf(old) } else { old.to_owned() };
        self.document_number.zeroize();
        self.document_number = String::new();
        true
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct SshKey {
    /// Chave privada em formato OpenSSH, sem senha (o cofre já a protege).
    pub private_key: String,
    pub public_key: String,
    /// `SHA256:…`, como mostra `ssh-keygen -lf`.
    pub fingerprint: String,
    #[serde(default)]
    pub use_in_agent: bool,
    #[serde(default)]
    pub allow_forwarding: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
#[serde(rename_all = "snake_case")]
pub enum WifiSecurity {
    Open,
    #[default]
    WpaPsk,
    Sae,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct WifiNetwork {
    pub ssid: String,
    #[serde(default)]
    pub security: WifiSecurity,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
#[serde(rename_all = "snake_case")]
pub enum PasskeyAlgorithm {
    Es256,
    Ed25519,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct Passkey {
    pub rp_id: String,
    pub user_name: String,
    #[serde(default)]
    pub user_display_name: String,
    /// Bytes codificados em base64url sem preenchimento.
    pub user_handle: String,
    pub credential_id: String,
    pub algorithm: PasskeyAlgorithm,
    /// Chave privada (PKCS#8 para ES256, semente de 32 bytes para Ed25519), base64url.
    pub private_key: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Text,
    Hidden,
    Url,
    Email,
    Phone,
    Date,
    Totp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct CustomField {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub kind: FieldKind,
    pub value: String,
}

/// Referência a um anexo cifrado guardado à parte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct AttachmentRef {
    pub id: String,
    pub file_name: String,
    pub mime_type: String,
    pub size: u64,
    /// Época da chave do cofre com que o anexo foi cifrado.
    #[serde(default)]
    pub epoch: u32,
}

impl Item {
    /// Um item novo do tipo de `data`.
    pub fn new(id: String, title: String, data: ItemData, now: Timestamp) -> Self {
        Self {
            schema: SCHEMA_VERSION,
            id,
            title,
            tags: Vec::new(),
            favorite: false,
            notes: String::new(),
            fields: Vec::new(),
            attachments: Vec::new(),
            created_at: now,
            updated_at: now,
            use_count: 0,
            last_used_at: None,
            conflict_resolved: false,
            watchtower_ignore: None,
            data,
        }
    }

    pub fn kind(&self) -> ItemKind {
        self.data.kind()
    }
}

/// Erro ao ler um item serializado.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SchemaError {
    #[error("item com esquema {0}, mais novo que o suportado ({SCHEMA_VERSION}); atualize o omapasswd")]
    TooNew(u32),
    #[error("item sem versão de esquema")]
    Missing,
    #[error("item inválido: {0}")]
    Invalid(String),
}

/// Uma etapa de migração: transforma o JSON da versão `from` na `from + 1`.
pub type Migration = fn(&mut serde_json::Value) -> Result<(), SchemaError>;

/// Migrações registradas, na ordem: `MIGRATIONS[i]` leva da versão `i + 1`
/// para `i + 2`. Vazio enquanto o esquema estiver na versão 1.
pub const MIGRATIONS: &[Migration] = &[];

/// Lê um item serializado, migrando de versões antigas até a atual.
pub fn decode(bytes: &[u8]) -> Result<Item, SchemaError> {
    decode_with(bytes, MIGRATIONS, SCHEMA_VERSION)
}

/// Serializa um item na versão atual.
pub fn encode(item: &Item) -> Vec<u8> {
    serde_json::to_vec(item).expect("item sempre serializa")
}

fn decode_with(bytes: &[u8], migrations: &[Migration], current: u32) -> Result<Item, SchemaError> {
    let mut value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| SchemaError::Invalid(e.to_string()))?;
    let mut version = value.get("schema").and_then(|v| v.as_u64()).ok_or(SchemaError::Missing)? as u32;
    if version > current {
        return Err(SchemaError::TooNew(version));
    }
    while version < current {
        let step = migrations
            .get(version as usize - 1)
            .ok_or_else(|| SchemaError::Invalid(format!("sem migração a partir da versão {version}")))?;
        step(&mut value)?;
        version += 1;
        value["schema"] = serde_json::json!(version);
    }
    serde_json::from_value(value).map_err(|e| SchemaError::Invalid(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_document_moves_to_cpf_or_other_without_overwriting() {
        let mut a = Identity { document_number: "123.456.789-09".into(), ..Default::default() };
        assert!(a.migrate_document());
        assert_eq!((a.cpf.as_str(), a.document_number.as_str()), ("123.456.789-09", ""));
        let mut b = Identity { document_number: "52998224725".into(), ..Default::default() };
        assert!(b.migrate_document());
        assert_eq!(b.cpf, "529.982.247-25");
        let mut c = Identity { document_number: "MG-12.345.678".into(), ..Default::default() };
        assert!(c.migrate_document());
        assert_eq!((c.other_document.as_str(), c.cpf.as_str()), ("MG-12.345.678", ""));
        // Já tem CPF: nada se perde, o antigo fica onde está.
        let mut d =
            Identity { document_number: "123.456.789-09".into(), cpf: "529.982.247-25".into(), ..Default::default() };
        assert!(!d.migrate_document());
        assert_eq!((d.cpf.as_str(), d.document_number.as_str()), ("529.982.247-25", "123.456.789-09"));
        assert!(!Identity::default().migrate_document());
    }

    #[test]
    fn card_and_identity_keep_unknown_keys_and_old_items_serialize_the_same() {
        // Item gravado por uma versão anterior: sem os campos novos.
        let old = r#"{"type":"card","holder":"ANA","number":"4111111111111111","expiry":"08/2030","cvv":"123","pin":"","brand":"visa"}"#;
        let data: ItemData = serde_json::from_str(old).unwrap();
        assert_eq!(serde_json::to_string(&data).unwrap(), old);
        let old_id = r#"{"type":"identity","full_name":"Ana","email":"","phone":"","birth_date":"","address_line1":"","address_line2":"","city":"","state":"","postal_code":"","country":"","document_number":""}"#;
        let data: ItemData = serde_json::from_str(old_id).unwrap();
        assert_eq!(serde_json::to_string(&data).unwrap(), old_id);

        // Versão futura com uma chave a mais: volta com ela.
        let future = r#"{"type":"identity","full_name":"Ana","cpf":"529.982.247-25","titulo_eleitor":"0123"}"#;
        let data: ItemData = serde_json::from_str(future).unwrap();
        let ItemData::Identity(i) = &data else { panic!() };
        assert_eq!(i.cpf, "529.982.247-25");
        assert_eq!(i.extra.get("titulo_eleitor"), Some(&serde_json::json!("0123")));
        let back: serde_json::Value = serde_json::from_str(&serde_json::to_string(&data).unwrap()).unwrap();
        assert_eq!(back["titulo_eleitor"], "0123");
        assert_eq!(back["type"], "identity");
        let card =
            r#"{"type":"card","number":"5555","kind":"debit","issuer":"Nubank","valid_from":"01/2024","chip":true}"#;
        let back: serde_json::Value = serde_json::to_value(serde_json::from_str::<ItemData>(card).unwrap()).unwrap();
        assert_eq!(
            (back["kind"].as_str(), back["issuer"].as_str(), back["chip"].as_bool()),
            (Some("debit"), Some("Nubank"), Some(true))
        );
    }

    fn samples() -> Vec<Item> {
        let mk = |title: &str, data| Item::new(format!("id-{title}"), title.to_owned(), data, 1_700_000_000_000);
        vec![
            mk(
                "GitHub",
                ItemData::Login(Login {
                    username: "eu".into(),
                    password: "s3nh@".into(),
                    urls: vec![LoginUrl { url: "https://github.com".into(), exact_host: false, allow_http: false }],
                    totp: Some("otpauth://totp/GitHub:eu?secret=JBSWY3DPEHPK3PXP".into()),
                    recovery_codes: vec![RecoveryCode { code: "abcd-efgh".into(), used: false }],
                }),
            ),
            mk("Nota", ItemData::SecureNote),
            mk("Cartão", ItemData::Card(Card { number: "4111111111111111".into(), ..Default::default() })),
            mk("Eu", ItemData::Identity(Identity { full_name: "Fulano".into(), ..Default::default() })),
            mk("RG", ItemData::Document),
            mk(
                "VPS",
                ItemData::SshKey(SshKey {
                    private_key: "-----BEGIN OPENSSH PRIVATE KEY-----".into(),
                    public_key: "ssh-ed25519 AAAA eu@pc".into(),
                    fingerprint: "SHA256:abc".into(),
                    use_in_agent: true,
                    allow_forwarding: false,
                }),
            ),
            mk(
                "Casa",
                ItemData::WifiNetwork(WifiNetwork {
                    ssid: "Rede Casa 🏠".into(),
                    security: WifiSecurity::Sae,
                    password: "wifi".into(),
                    hidden: true,
                }),
            ),
            mk(
                "exemplo.com",
                ItemData::Passkey(Passkey {
                    rp_id: "exemplo.com".into(),
                    user_name: "eu".into(),
                    user_display_name: "Eu".into(),
                    user_handle: "dXNlcg".into(),
                    credential_id: "Y3JlZA".into(),
                    algorithm: PasskeyAlgorithm::Es256,
                    private_key: "a2V5".into(),
                }),
            ),
        ]
    }

    #[test]
    fn every_kind_round_trips() {
        let items = samples();
        assert_eq!(items.len(), 8);
        for mut item in items {
            item.fields.push(CustomField {
                id: "f1".into(),
                label: "PIN".into(),
                kind: FieldKind::Hidden,
                value: "1234".into(),
            });
            item.tags.push("trabalho".into());
            let back = decode(&encode(&item)).unwrap();
            assert_eq!(back, item);
            assert_eq!(back.kind(), item.data.kind());
        }
    }

    #[test]
    fn tolerant_to_missing_optional_fields() {
        let json = br#"{"schema":1,"id":"x","title":"t","created_at":1,"updated_at":1,"data":{"type":"login"}}"#;
        let item = decode(json).unwrap();
        assert!(matches!(item.data, ItemData::Login(ref l) if l.username.is_empty()));
    }

    #[test]
    fn newer_schema_is_refused_with_a_clear_error() {
        let json = br#"{"schema":99,"id":"x","title":"t","created_at":1,"updated_at":1,"data":{"type":"secure_note"}}"#;
        assert_eq!(decode(json).err(), Some(SchemaError::TooNew(99)));
        assert_eq!(decode(br#"{"id":"x"}"#).err(), Some(SchemaError::Missing));
    }

    /// Uma v2 fictícia renomeia `notes` para `memo`; a migração 1→2 precisa
    /// ser aplicada ao ler um item gravado em v1.
    #[test]
    fn migration_chain_runs_from_old_versions() {
        fn v1_to_v2(v: &mut serde_json::Value) -> Result<(), SchemaError> {
            let notes = v.as_object_mut().unwrap().remove("notes").unwrap_or_default();
            v["memo"] = notes;
            Ok(())
        }
        fn v2_to_v3(v: &mut serde_json::Value) -> Result<(), SchemaError> {
            let memo = v.as_object_mut().unwrap().remove("memo").unwrap_or_default();
            v["notes"] = memo;
            Ok(())
        }
        let v1 = br#"{"schema":1,"id":"x","title":"t","notes":"antiga","created_at":1,"updated_at":1,"data":{"type":"secure_note"}}"#;
        // Na v3 fictícia o campo volta a se chamar `notes`, então o tipo atual lê.
        let item = decode_with(v1, &[v1_to_v2, v2_to_v3], 3).unwrap();
        assert_eq!(item.notes, "antiga");
        assert_eq!(item.schema, 3);
        // Faltando uma etapa, o erro diz de onde parou.
        assert!(matches!(decode_with(v1, &[v1_to_v2], 3), Err(SchemaError::Invalid(_))));
    }

    #[test]
    fn recovery_codes_are_parsed_marked_and_counted() {
        let pasted = "abcd-efgh\n 1234  5678 \r\nabcd-efgh, ijkl-mnop;\n\n";
        let codes = RecoveryCode::parse_list(pasted, &[]);
        let texts: Vec<_> = codes.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(texts, ["abcd-efgh", "1234 5678", "ijkl-mnop"]);
        assert_eq!(RecoveryCode::remaining(&codes), 3);

        let mut login = Login { recovery_codes: codes, ..Login::default() };
        assert!(login.mark_recovery_code(1, true));
        assert!(!login.mark_recovery_code(7, true));
        assert_eq!(RecoveryCode::remaining(&login.recovery_codes), 2);

        // Colar de novo a lista (com um código novo) mantém o usado marcado.
        let again = RecoveryCode::parse_list("1234 5678\nqrst-uvwx", &login.recovery_codes);
        assert_eq!(
            again,
            [
                RecoveryCode { code: "1234 5678".into(), used: true },
                RecoveryCode { code: "qrst-uvwx".into(), used: false },
            ]
        );
        assert!(login.mark_recovery_code(1, false));
        assert_eq!(RecoveryCode::remaining(&login.recovery_codes), 3);
    }
}
