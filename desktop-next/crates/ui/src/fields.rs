//! Os campos de cada tipo de item: o que o detalhe mostra e a edição oferece.
//! Tudo o que não está aqui fica no item sem ser tocado.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Text,
    /// Várias linhas.
    Notes,
    /// Guardado só com os dígitos.
    Digits,
    /// A segurança da rede Wi-Fi, escolhida numa lista.
    Security,
    /// Gravado, mas a edição não oferece.
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// O caminho no JSON do item.
    pub path: &'static str,
    /// A chave do rótulo no catálogo.
    pub label: &'static str,
    /// O nome do campo para o `copy` do daemon.
    pub copy: &'static str,
    pub secret: bool,
    /// Sempre na edição; os outros, só quando já estão preenchidos.
    pub main: bool,
    pub shape: Shape,
}

const fn main(path: &'static str, label: &'static str, copy: &'static str) -> Field {
    Field { path, label, copy, secret: false, main: true, shape: Shape::Text }
}

const fn extra(path: &'static str, label: &'static str, copy: &'static str) -> Field {
    Field { main: false, ..main(path, label, copy) }
}

const fn secret(field: Field) -> Field {
    Field { secret: true, ..field }
}

const fn shaped(field: Field, shape: Shape) -> Field {
    Field { shape, ..field }
}

pub const TITLE: &str = "/title";
pub const PASSWORD: &str = "/data/password";
pub const SITE: &str = "/data/urls/0/url";
pub const TOTP: &str = "/data/totp";
pub const NOTES: Field = shaped(main("/notes", "field.notes", "notes"), Shape::Notes);

const LOGIN: &[Field] = &[
    main("/data/username", "field.username", "username"),
    secret(main(PASSWORD, "field.password", "password")),
    secret(main(TOTP, "field.totp", "totp")),
    main(SITE, "field.site", "url"),
    NOTES,
];
const CARD: &[Field] = &[
    main("/data/holder", "field.holder", "holder"),
    shaped(secret(main("/data/number", "field.number", "number")), Shape::Digits),
    main("/data/expiry", "field.expiry", "expiry"),
    secret(main("/data/cvv", "field.cvv", "cvv")),
    secret(extra("/data/pin", "field.pin", "pin")),
    extra("/data/issuer", "field.issuer", "issuer"),
    NOTES,
];
const NOTE: &[Field] = &[NOTES];
const IDENTITY: &[Field] = &[
    main("/data/full_name", "field.full_name", "full_name"),
    secret(main("/data/cpf", "field.cpf", "cpf")),
    main("/data/phone", "field.phone", "phone"),
    extra("/data/email", "field.email", "email"),
    extra("/data/birth_date", "field.birth_date", "birth_date"),
    extra("/data/rg", "field.rg", "rg"),
    extra("/data/cnh_number", "field.cnh", "cnh_number"),
    extra("/data/passport_number", "field.passport", "passport_number"),
    extra("/data/other_document", "field.other_document", "other_document"),
    main("/data/address_line1", "field.address", "address_line1"),
    extra("/data/address_number", "field.address_number", "address_number"),
    extra("/data/address_line2", "field.address_extra", "address_line2"),
    extra("/data/neighborhood", "field.neighborhood", "neighborhood"),
    extra("/data/city", "field.city", "city"),
    extra("/data/state", "field.state", "state"),
    extra("/data/postal_code", "field.postal_code", "postal_code"),
    extra("/data/country", "field.country", "country"),
    NOTES,
];
const WIFI: &[Field] = &[
    main("/data/ssid", "field.ssid", "ssid"),
    secret(main(PASSWORD, "field.password", "password")),
    // Sem botão de copiar: não é um texto.
    shaped(main("/data/security", "field.security", ""), Shape::Security),
    NOTES,
];
const SSH: &[Field] = &[
    shaped(main("/data/fingerprint", "field.fingerprint", "fingerprint"), Shape::Fixed),
    shaped(main("/data/public_key", "field.public_key", "public_key"), Shape::Fixed),
    NOTES,
];
const PASSKEY: &[Field] = &[
    shaped(main("/data/rp_id", "field.site", "rp_id"), Shape::Fixed),
    shaped(main("/data/user_name", "field.username", "user_name"), Shape::Fixed),
    NOTES,
];

/// Os valores de `/data/security`, do mais comum ao menos.
pub const SECURITY: [(&str, &str); 3] = [("wpa_psk", "wifi.wpa_psk"), ("sae", "wifi.sae"), ("open", "wifi.open")];

/// Os tipos que se criam e editam aqui, na ordem do menu. A chave SSH fica no
/// app atual.
pub const KINDS: [(&str, &str); 6] = [
    ("login", "kind.login"),
    ("card", "kind.card"),
    ("secure_note", "kind.secure_note"),
    ("identity", "kind.identity"),
    ("wifi_network", "kind.wifi_network"),
    ("ssh_key", "kind.ssh_key"),
];

pub fn of(kind: &str) -> &'static [Field] {
    match kind {
        "login" => LOGIN,
        "card" => CARD,
        "identity" => IDENTITY,
        "wifi_network" => WIFI,
        "ssh_key" => SSH,
        "passkey" => PASSKEY,
        _ => NOTE,
    }
}

/// A edição deste tipo é feita aqui?
pub fn editable(kind: &str) -> bool {
    ["login", "card", "secure_note", "identity", "wifi_network"].contains(&kind)
}

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "document" => "kind.document",
        "passkey" => "kind.passkey",
        kind => KINDS.iter().find(|(k, _)| *k == kind).map_or("kind.login", |(_, label)| label),
    }
}

/// O texto de um campo, vazio se falta.
pub fn text<'a>(item: &'a Value, path: &str) -> &'a str {
    item.pointer(path).and_then(Value::as_str).unwrap_or_default()
}

/// Os campos que a edição oferece para este item.
pub fn form(item: &Value) -> Vec<Field> {
    let offered = |f: &&Field| f.shape != Shape::Fixed && (f.main || !text(item, f.path).is_empty());
    of(text(item, "/data/type")).iter().filter(offered).copied().collect()
}
