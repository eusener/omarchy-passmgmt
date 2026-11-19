//! JSON do Bitwarden (exportação não cifrada). As pastas viram tags.

use serde::Deserialize;
use serde_json::Value;

use super::{Import, ImportError, ImportedItem, Result, field, new_item};
use crate::vault::item::{Card, FieldKind, Identity, ItemData, Login, LoginUrl, Timestamp};

#[derive(Deserialize)]
struct Export {
    #[serde(default)]
    encrypted: bool,
    #[serde(default)]
    folders: Vec<Folder>,
    #[serde(default)]
    items: Vec<Value>,
}

#[derive(Deserialize)]
struct Folder {
    id: String,
    name: String,
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn date(v: &Value, key: &str) -> Option<Timestamp> {
    let text = v.get(key)?.as_str()?;
    httpdate_like(text)
}

/// `2024-03-01T12:00:00.000Z` em milissegundos (sem depender de crate de datas).
fn httpdate_like(text: &str) -> Option<Timestamp> {
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.trim_end_matches('Z').split(':');
    let (h, min) = (t.next()?.parse::<i64>().ok()?, t.next()?.parse::<i64>().ok()?);
    let sec: f64 = t.next().unwrap_or("0").parse().ok()?;
    // Dias desde a época (algoritmo de Howard Hinnant).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(((days * 86400 + h * 3600 + min * 60) as f64 * 1000.0 + sec * 1000.0) as Timestamp)
}

pub fn parse(bytes: &[u8], now: Timestamp) -> Result<Import> {
    let export: Export = serde_json::from_slice(bytes).map_err(|e| ImportError::Invalid(e.to_string()))?;
    if export.encrypted {
        return Err(ImportError::Encrypted);
    }
    let mut out = Import::default();
    for v in &export.items {
        let name = s(v, "name");
        let mut fields = Vec::new();
        let mut converted = None;
        let data = match v.get("type").and_then(Value::as_u64) {
            Some(1) => {
                let l = v.get("login").cloned().unwrap_or(Value::Null);
                let urls = l
                    .get("uris")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|u| u.get("uri").and_then(Value::as_str))
                            .map(|u| LoginUrl { url: u.to_owned(), exact_host: false, allow_http: false })
                            .collect()
                    })
                    .unwrap_or_default();
                let totp = Some(s(&l, "totp")).filter(|t| !t.is_empty()).map(str::to_owned);
                ItemData::Login(Login {
                    username: s(&l, "username").to_owned(),
                    password: s(&l, "password").to_owned(),
                    urls,
                    totp,
                    recovery_codes: vec![],
                })
            }
            Some(2) => ItemData::SecureNote,
            Some(3) => {
                let c = v.get("card").cloned().unwrap_or(Value::Null);
                let (month, year) = (s(&c, "expMonth"), s(&c, "expYear"));
                let expiry =
                    if month.is_empty() || year.is_empty() { String::new() } else { format!("{month:0>2}/{year}") };
                ItemData::Card(Card {
                    holder: s(&c, "cardholderName").to_owned(),
                    number: s(&c, "number").to_owned(),
                    expiry,
                    cvv: s(&c, "code").to_owned(),
                    pin: String::new(),
                    brand: brand_id(s(&c, "brand")),
                    ..Default::default()
                })
            }
            Some(4) => {
                let i = v.get("identity").cloned().unwrap_or(Value::Null);
                let join = |keys: &[&str]| {
                    keys.iter().map(|k| s(&i, k)).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
                };
                // SSN do Bitwarden: um CPF válido vai para o CPF, o resto para
                // "Outro documento"; passaporte e habilitação têm campos próprios.
                let ssn = s(&i, "ssn");
                let (cpf, other) = if crate::vault::formats::cpf_valid(ssn) {
                    (crate::vault::formats::mask_cpf(ssn), String::new())
                } else {
                    (String::new(), ssn.to_owned())
                };
                for (key, label) in [("company", "Empresa"), ("username", "Usuário"), ("title", "Tratamento")] {
                    if !s(&i, key).is_empty() {
                        fields.push(field(label, FieldKind::Text, s(&i, key)));
                    }
                }
                ItemData::Identity(Identity {
                    full_name: join(&["firstName", "middleName", "lastName"]),
                    email: s(&i, "email").to_owned(),
                    phone: s(&i, "phone").to_owned(),
                    birth_date: String::new(),
                    address_line1: s(&i, "address1").to_owned(),
                    address_line2: join(&["address2", "address3"]),
                    city: s(&i, "city").to_owned(),
                    state: s(&i, "state").to_owned(),
                    postal_code: s(&i, "postalCode").to_owned(),
                    country: s(&i, "country").to_owned(),
                    cpf,
                    other_document: other,
                    passport_number: s(&i, "passportNumber").to_owned(),
                    cnh_number: s(&i, "licenseNumber").to_owned(),
                    ..Default::default()
                })
            }
            Some(5) => {
                let k = v.get("sshKey").cloned().unwrap_or(Value::Null);
                match crate::vault::ssh::import_any(s(&k, "privateKey")) {
                    Ok(key) => ItemData::SshKey(key),
                    Err(_) => {
                        converted = Some("Chave SSH".to_owned());
                        fields.push(field("Chave privada", FieldKind::Hidden, s(&k, "privateKey")));
                        fields.push(field("Chave pública", FieldKind::Text, s(&k, "publicKey")));
                        ItemData::SecureNote
                    }
                }
            }
            other => {
                converted = Some(format!("tipo {}", other.unwrap_or_default()));
                ItemData::SecureNote
            }
        };
        for f in v.get("fields").and_then(Value::as_array).into_iter().flatten() {
            let kind = match f.get("type").and_then(Value::as_u64) {
                Some(1) => FieldKind::Hidden,
                _ => FieldKind::Text,
            };
            let value = match f.get("value") {
                Some(Value::String(x)) => x.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => other.to_string(),
            };
            fields.push(field(s(f, "name"), kind, &value));
        }
        for h in v.pointer("/passwordHistory").and_then(Value::as_array).into_iter().flatten() {
            let label = format!("Senha anterior ({})", s(h, "lastUsedDate").split('T').next().unwrap_or_default());
            fields.push(field(&label, FieldKind::Hidden, s(h, "password")));
        }
        let mut item = new_item(name, data, date(v, "creationDate"), date(v, "revisionDate"), now);
        item.notes = s(v, "notes").to_owned();
        item.favorite = v.get("favorite").and_then(Value::as_bool).unwrap_or(false);
        item.fields = fields;
        if let Some(folder) = v.get("folderId").and_then(Value::as_str)
            && let Some(f) = export.folders.iter().find(|f| f.id == folder)
        {
            item.tags.push(f.name.clone());
        }
        out.items.push(ImportedItem { item, attachments: vec![], converted_from: converted });
    }
    Ok(out)
}

/// A bandeira do Bitwarden ("Visa", "Mastercard", "Amex"…) como o id que o
/// app usa; uma desconhecida fica como veio.
fn brand_id(brand: &str) -> String {
    match brand.trim().to_ascii_lowercase().as_str() {
        "visa" => "visa".into(),
        "mastercard" => "mastercard".into(),
        "amex" | "american express" => "amex".into(),
        "elo" => "elo".into(),
        "hipercard" => "hipercard".into(),
        _ => brand.trim().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "encrypted": false,
      "folders": [{ "id": "f1", "name": "Finanças" }],
      "items": [
        { "id": "a", "folderId": "f1", "type": 1, "name": "Banco Exemplo", "notes": "agência 0001", "favorite": true,
          "creationDate": "2023-05-10T08:30:00.000Z", "revisionDate": "2024-01-02T10:00:00.000Z",
          "fields": [{ "name": "PIN do app", "value": "4321", "type": 1 }, { "name": "Ativo", "value": "true", "type": 2 }],
          "login": { "uris": [{ "uri": "https://banco.exemplo.net", "match": null }], "username": "ana.silva",
                     "password": "B@nc0-Ex3mpl0", "totp": "JBSWY3DPEHPK3PXP" },
          "passwordHistory": [{ "lastUsedDate": "2023-11-01T00:00:00.000Z", "password": "antiga" }] },
        { "id": "b", "folderId": null, "type": 2, "name": "Wi-Fi da casa da praia", "notes": "senha na geladeira",
          "secureNote": { "type": 0 } },
        { "id": "c", "type": 3, "name": "Cartão Exemplo", "card": { "cardholderName": "ANA SILVA", "brand": "Visa",
          "number": "4111111111111111", "expMonth": "3", "expYear": "2029", "code": "123" } },
        { "id": "d", "type": 4, "name": "Ana", "identity": { "firstName": "Ana", "middleName": null, "lastName": "Silva",
          "email": "ana@exemplo.com", "city": "Recife", "ssn": "123.456.789-00", "passportNumber": "BR123" } },
        { "id": "e", "type": 5, "name": "Servidor", "sshKey": { "privateKey": "não é uma chave", "publicKey": "ssh-ed25519 AAAA" } }
      ]
    }"#;

    #[test]
    fn bitwarden_valid_cpf_goes_to_the_cpf_field() {
        let json = r#"{"encrypted": false, "items": [{ "id": "x", "type": 4, "name": "Eu",
            "identity": { "firstName": "Ana", "ssn": "52998224725", "licenseNumber": "01234567890" } }]}"#;
        let import = parse(json.as_bytes(), 1).unwrap();
        let ItemData::Identity(i) = &import.items[0].item.data else { panic!() };
        assert_eq!(
            (i.cpf.as_str(), i.other_document.as_str(), i.cnh_number.as_str()),
            ("529.982.247-25", "", "01234567890")
        );
    }

    #[test]
    fn bitwarden_json() {
        let import = parse(SAMPLE.as_bytes(), 1).unwrap();
        assert_eq!(import.items.len(), 5);
        let bank = &import.items[0].item;
        assert_eq!(bank.tags, ["Finanças"]);
        assert!(bank.favorite);
        assert_eq!(bank.created_at, 1683707400000);
        assert_eq!(bank.fields.len(), 3);
        assert_eq!(bank.fields[0].kind, FieldKind::Hidden);
        assert_eq!(bank.fields[2].value, "antiga");
        let ItemData::Login(l) = &bank.data else { panic!() };
        assert_eq!((l.username.as_str(), l.totp.as_deref()), ("ana.silva", Some("JBSWY3DPEHPK3PXP")));
        assert!(matches!(import.items[1].item.data, ItemData::SecureNote));
        let ItemData::Card(c) = &import.items[2].item.data else { panic!() };
        assert_eq!(c.expiry, "03/2029");
        let ItemData::Identity(i) = &import.items[3].item.data else { panic!() };
        // "123.456.789-00" não é um CPF válido: vai para "Outro documento".
        assert_eq!(
            (i.full_name.as_str(), i.other_document.as_str(), i.cpf.as_str()),
            ("Ana Silva", "123.456.789-00", "")
        );
        assert_eq!(i.passport_number, "BR123");
        assert_eq!(c.brand, "visa");
        // Chave que não dá para ler: preservada numa nota, e listada na prévia.
        assert_eq!(import.items[4].converted_from.as_deref(), Some("Chave SSH"));
        assert!(matches!(parse(br#"{"encrypted": true, "items": []}"#, 1), Err(ImportError::Encrypted)));
    }
}
