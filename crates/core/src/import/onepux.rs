//! `.1pux` do 1Password: um zip com `export.data` (JSON de contas, cofres e
//! itens) e a pasta `files/` com anexos e documentos.
//!
//! Cada categoria vira o tipo equivalente (login, senha, cartão, nota,
//! identidade, documento, chave SSH, roteador sem fio). As outras (conta
//! bancária, passaporte, licença de software…) viram Nota segura com todos os
//! campos preservados. O TOTP de um login vai para o campo próprio; os demais
//! campos das seções viram campos personalizados.

use std::io::{Cursor, Read};

use serde_json::Value;
use zeroize::Zeroizing;

use super::{Import, ImportError, ImportedAttachment, ImportedItem, Result, field, new_item};
use crate::vault::item::{
    Card, CustomField, FieldKind, Identity, Item, ItemData, Login, LoginUrl, SshKey, Timestamp, WifiNetwork,
    WifiSecurity,
};

/// Nome de exibição das categorias sem equivalente.
fn category_name(uuid: &str) -> &'static str {
    match uuid {
        "100" => "Licença de software",
        "101" => "Conta bancária",
        "102" => "Banco de dados",
        "103" => "Carteira de motorista",
        "104" => "Licença ao ar livre",
        "105" => "Assinatura",
        "106" => "Passaporte",
        "107" => "Programa de recompensas",
        "108" => "Seguro social",
        "110" => "Servidor",
        "111" => "Conta de e-mail",
        "112" => "Credencial de API",
        "113" => "Registro médico",
        "115" => "Carteira de criptomoedas",
        _ => "Outro",
    }
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Um campo de seção do 1Password, já interpretado.
struct Field<'a> {
    id: &'a str,
    title: &'a str,
    value: &'a Value,
}

impl Field<'_> {
    /// O tipo do valor (`string`, `concealed`, `totp`…) e o conteúdo.
    fn kind_and(&self) -> (&str, &Value) {
        self.value.as_object().and_then(|o| o.iter().next()).map(|(k, v)| (k.as_str(), v)).unwrap_or(("", &Value::Null))
    }

    /// O valor como texto, para guardar num campo.
    fn text(&self) -> String {
        let (kind, v) = self.kind_and();
        match (kind, v) {
            (_, Value::String(x)) => x.clone(),
            ("date", Value::Number(n)) => n.as_i64().map(unix_date).unwrap_or_default(),
            ("monthYear", Value::Number(n)) => n.as_i64().map(month_year).unwrap_or_default(),
            (_, Value::Number(n)) => n.to_string(),
            ("email", o) => s(o, "email_address").to_owned(),
            ("address", o) => ["street", "city", "state", "zip", "country"]
                .iter()
                .map(|k| s(o, k))
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
            ("sshKey", o) => s(o, "privateKey").to_owned(),
            (_, Value::Null) => String::new(),
            (_, other) => other.to_string(),
        }
    }

    fn custom(&self) -> Option<CustomField> {
        let (kind, _) = self.kind_and();
        let text = self.text();
        if text.is_empty() || kind == "file" {
            return None;
        }
        let kind = match kind {
            "concealed" | "sshKey" | "creditCardNumber" => FieldKind::Hidden,
            "totp" => FieldKind::Totp,
            "url" => FieldKind::Url,
            "email" => FieldKind::Email,
            "phone" => FieldKind::Phone,
            "date" | "monthYear" => FieldKind::Date,
            _ => FieldKind::Text,
        };
        let label = if self.title.is_empty() { self.id } else { self.title };
        Some(field(label, kind, &text))
    }
}

/// `AAAA-MM-DD` a partir de segundos Unix.
fn unix_date(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    // Inverso do algoritmo de dias desde a época (Howard Hinnant).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `MM/AAAA` a partir de `AAAAMM`.
fn month_year(n: i64) -> String {
    format!("{:02}/{:04}", n % 100, n / 100)
}

/// Lê os arquivos do zip uma vez só.
struct Files {
    entries: Vec<(String, Zeroizing<Vec<u8>>)>,
}

impl Files {
    /// O anexo de um `documentId` (o 1Password grava `files/<id>__<nome>`).
    fn get(&self, document_id: &str, file_name: &str) -> Option<Zeroizing<Vec<u8>>> {
        let by_id = format!("files/{document_id}");
        self.entries
            .iter()
            .find(|(n, _)| n == &by_id || n.starts_with(&format!("{by_id}__")))
            .or_else(|| self.entries.iter().find(|(n, _)| n == &format!("files/{file_name}")))
            .map(|(_, b)| b.clone())
    }
}

fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "txt" => "text/plain",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

pub fn parse(bytes: &[u8], now: Timestamp) -> Result<Import> {
    let invalid = |e: &dyn std::fmt::Display| ImportError::Invalid(e.to_string());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| invalid(&e))?;
    let mut data = Zeroizing::new(Vec::new());
    let mut files = Files { entries: Vec::new() };
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| invalid(&e))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| invalid(&e))?.into_owned();
        if name == "export.data" {
            entry.read_to_end(&mut data).map_err(|e| invalid(&e))?;
        } else if name.starts_with("files/") {
            let mut b = Zeroizing::new(Vec::new());
            entry.read_to_end(&mut b).map_err(|e| invalid(&e))?;
            files.entries.push((name, b));
        }
    }
    if data.is_empty() {
        return Err(ImportError::Invalid("o .1pux não tem export.data".into()));
    }
    let export: Value = serde_json::from_slice(&data).map_err(|e| invalid(&e))?;
    let mut out = Import::default();
    for account in export.get("accounts").and_then(Value::as_array).into_iter().flatten() {
        for vault in account.get("vaults").and_then(Value::as_array).into_iter().flatten() {
            for raw in vault.get("items").and_then(Value::as_array).into_iter().flatten() {
                if s(raw, "state") == "deleted" {
                    continue;
                }
                out.items.push(item(raw, &files, now));
            }
        }
    }
    Ok(out)
}

fn item(raw: &Value, files: &Files, now: Timestamp) -> ImportedItem {
    let details = raw.get("details").cloned().unwrap_or(Value::Null);
    let overview = raw.get("overview").cloned().unwrap_or(Value::Null);
    let category = s(raw, "categoryUuid");
    let all: Vec<Field> = details
        .get("sections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|sec| sec.get("fields").and_then(Value::as_array).into_iter().flatten())
        .map(|f| Field { id: s(f, "id"), title: s(f, "title"), value: f.get("value").unwrap_or(&Value::Null) })
        .collect();
    let by_id = |id: &str| all.iter().find(|f| f.id == id).map(Field::text).unwrap_or_default();
    // Campos que viram dados do tipo não se repetem como personalizados.
    let mut used: Vec<&str> = Vec::new();
    let mut converted = None;

    let urls: Vec<LoginUrl> = {
        let mut list: Vec<String> = overview
            .get("urls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|u| u.get("url").and_then(Value::as_str).map(str::to_owned))
            .collect();
        let main = s(&overview, "url");
        if !main.is_empty() && !list.iter().any(|u| u == main) {
            list.insert(0, main.to_owned());
        }
        list.into_iter().map(|url| LoginUrl { url, exact_host: false, allow_http: false }).collect()
    };

    let data = match category {
        "001" | "005" => {
            let login_fields = details.get("loginFields").and_then(Value::as_array).cloned().unwrap_or_default();
            let designated =
                |d: &str| login_fields.iter().find(|f| s(f, "designation") == d).map(|f| s(f, "value").to_owned());
            let password = designated("password")
                .or_else(|| details.get("password").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_default();
            let totp = all.iter().find(|f| f.kind_and().0 == "totp").map(|f| {
                used.push(f.id);
                f.text()
            });
            ItemData::Login(Login {
                username: designated("username").unwrap_or_default(),
                password,
                urls: urls.clone(),
                totp,
                recovery_codes: vec![],
            })
        }
        "002" => {
            used.extend(["cardholder", "type", "ccnum", "cvv", "expiry", "pin", "bank", "validFrom"]);
            ItemData::Card(Card {
                holder: by_id("cardholder"),
                number: by_id("ccnum"),
                expiry: by_id("expiry"),
                cvv: by_id("cvv"),
                pin: by_id("pin"),
                brand: by_id("type"),
                issuer: by_id("bank"),
                valid_from: by_id("validFrom"),
                ..Default::default()
            })
        }
        "003" => ItemData::SecureNote,
        "004" => {
            used.extend(["firstname", "initial", "lastname", "address", "birthdate", "email", "defphone", "cellphone"]);
            let name = ["firstname", "initial", "lastname"]
                .map(by_id)
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let address = all.iter().find(|f| f.id == "address").map(|f| f.kind_and().1.clone()).unwrap_or_default();
            let phone = Some(by_id("defphone")).filter(|p| !p.is_empty()).unwrap_or_else(|| by_id("cellphone"));
            ItemData::Identity(Identity {
                full_name: name,
                email: by_id("email"),
                phone,
                birth_date: by_id("birthdate"),
                address_line1: s(&address, "street").to_owned(),
                address_line2: String::new(),
                city: s(&address, "city").to_owned(),
                state: s(&address, "state").to_owned(),
                postal_code: s(&address, "zip").to_owned(),
                country: s(&address, "country").to_owned(),
                document_number: String::new(),
                ..Default::default()
            })
        }
        "006" => ItemData::Document,
        "109" => {
            used.extend(["network_name", "wireless_password", "wireless_security"]);
            let security = match by_id("wireless_security").to_lowercase().as_str() {
                "none" | "" if by_id("wireless_password").is_empty() => WifiSecurity::Open,
                "wpa3" | "wpa3 personal" => WifiSecurity::Sae,
                _ => WifiSecurity::WpaPsk,
            };
            let ssid = Some(by_id("network_name"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| s(&overview, "title").to_owned());
            ItemData::WifiNetwork(WifiNetwork { ssid, security, password: by_id("wireless_password"), hidden: false })
        }
        "114" => {
            let key = all.iter().find(|f| f.kind_and().0 == "sshKey");
            match key.map(|f| crate::vault::ssh::import_any(&f.text())) {
                Some(Ok(k)) => {
                    used.push(key.expect("achada").id);
                    ItemData::SshKey(SshKey { use_in_agent: false, ..k })
                }
                _ => {
                    converted = Some("Chave SSH".to_owned());
                    ItemData::SecureNote
                }
            }
        }
        other => {
            converted = Some(category_name(other).to_owned());
            ItemData::SecureNote
        }
    };

    let seconds = |k: &str| raw.get(k).and_then(Value::as_i64).map(|t| t * 1000);
    let mut item: Item = new_item(s(&overview, "title"), data, seconds("createdAt"), seconds("updatedAt"), now);
    item.notes = s(&details, "notesPlain").to_owned();
    item.favorite = raw.get("favIndex").and_then(Value::as_i64).unwrap_or(0) > 0;
    item.tags = overview
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| t.as_str().map(str::to_owned))
        .collect();
    if s(raw, "state") == "archived" {
        item.tags.push("Arquivado".into());
    }
    item.fields = all.iter().filter(|f| !used.contains(&f.id)).filter_map(Field::custom).collect();
    // Nota segura vinda de outra categoria: as URLs também ficam como campos.
    if converted.is_some() || matches!(item.data, ItemData::SecureNote | ItemData::Document) {
        item.fields.extend(urls.iter().map(|u| field("URL", FieldKind::Url, &u.url)));
    }
    for h in details.get("passwordHistory").and_then(Value::as_array).into_iter().flatten() {
        let when = h.get("time").and_then(Value::as_i64).map(unix_date).unwrap_or_default();
        item.fields.push(field(&format!("Senha anterior ({when})"), FieldKind::Hidden, s(h, "value")));
    }

    // Anexos: o documento do item e os campos de arquivo das seções.
    let mut attachments = Vec::new();
    let mut attach = |doc: &Value| {
        let (id, name) = (s(doc, "documentId"), s(doc, "fileName"));
        if let Some(bytes) = files.get(id, name) {
            attachments.push(ImportedAttachment {
                file_name: name.to_owned(),
                mime_type: mime_for(name).to_owned(),
                bytes,
            });
        }
    };
    if let Some(doc) = details.get("documentAttributes") {
        attach(doc);
    }
    for f in &all {
        if let ("file", doc) = f.kind_and() {
            attach(doc);
        }
    }
    ImportedItem { item, attachments, converted_from: converted }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;

    use super::*;

    const ED25519_PKCS8: &str = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEINTuctv5E1hK1bbY8fdp+K06/nwoy/HU++CXqI9EdVhC\n-----END PRIVATE KEY-----\n";

    /// Um `.1pux` inventado com todas as categorias que o importador converte.
    pub(crate) fn sample() -> Vec<u8> {
        let data = serde_json::json!({
          "accounts": [{ "attrs": { "name": "Ana" }, "vaults": [{ "attrs": { "name": "Pessoal" }, "items": [
            { "uuid": "1", "favIndex": 1, "createdAt": 1700000000, "updatedAt": 1700000500, "state": "active", "categoryUuid": "001",
              "details": { "loginFields": [
                  { "value": "ana@exemplo.com", "name": "email", "fieldType": "E", "designation": "username" },
                  { "value": "Gh!7-exemplo", "name": "password", "fieldType": "P", "designation": "password" }],
                "notesPlain": "conta do trabalho",
                "sections": [{ "title": "Segurança", "fields": [
                  { "title": "código de uso único", "id": "TOTP_1", "value": { "totp": "otpauth://totp/GitHub:ana?secret=JBSWY3DPEHPK3PXP" } },
                  { "title": "pergunta secreta", "id": "q1", "value": { "concealed": "azul" } },
                  { "title": "recibo", "id": "f1", "value": { "file": { "fileName": "recibo.txt", "documentId": "doc-1", "decryptedSize": 6 } } }]}],
                "passwordHistory": [{ "value": "senha-velha", "time": 1690000000 }] },
              "overview": { "title": "GitHub", "url": "https://github.com/login", "urls": [{ "label": "", "url": "https://github.com/login" }],
                            "tags": ["trabalho", "dev"] } },
            { "uuid": "2", "state": "active", "categoryUuid": "003", "details": { "notesPlain": "a chave fica no vaso" },
              "overview": { "title": "Chave reserva" } },
            { "uuid": "3", "state": "active", "categoryUuid": "002", "details": { "sections": [{ "fields": [
                  { "title": "titular", "id": "cardholder", "value": { "string": "ANA SILVA" } },
                  { "title": "número", "id": "ccnum", "value": { "creditCardNumber": "4111111111111111" } },
                  { "title": "CVV", "id": "cvv", "value": { "concealed": "123" } },
                  { "title": "validade", "id": "expiry", "value": { "monthYear": 202903 } },
                  { "title": "tipo", "id": "type", "value": { "creditCardType": "visa" } },
                  { "title": "banco", "id": "bank", "value": { "string": "Banco Inter" } },
                  { "title": "válido desde", "id": "validFrom", "value": { "monthYear": 202403 } }]}] },
              "overview": { "title": "Cartão Exemplo" } },
            { "uuid": "4", "state": "active", "categoryUuid": "004", "details": { "sections": [{ "fields": [
                  { "title": "nome", "id": "firstname", "value": { "string": "Ana" } },
                  { "title": "sobrenome", "id": "lastname", "value": { "string": "Silva" } },
                  { "title": "nascimento", "id": "birthdate", "value": { "date": 631152000 } },
                  { "title": "endereço", "id": "address", "value": { "address": { "street": "Rua Exemplo, 10", "city": "Recife", "state": "PE", "zip": "50000-000", "country": "br" } } }]}] },
              "overview": { "title": "Identidade" } },
            { "uuid": "5", "state": "active", "categoryUuid": "114", "details": { "sections": [{ "fields": [
                  { "title": "chave privada", "id": "private_key", "value": { "sshKey": { "privateKey": ED25519_PKCS8, "metadata": { "keyType": "ed25519" } } } }]}] },
              "overview": { "title": "Servidor de casa" } },
            { "uuid": "6", "state": "archived", "categoryUuid": "106", "details": { "sections": [{ "fields": [
                  { "title": "número", "id": "number", "value": { "string": "BR123456" } },
                  { "title": "validade", "id": "expiry_date", "value": { "date": 1893456000 } }]}] },
              "overview": { "title": "Passaporte" } },
            { "uuid": "7", "state": "active", "categoryUuid": "006",
              "details": { "documentAttributes": { "fileName": "contrato.pdf", "documentId": "doc-2", "decryptedSize": 8 } },
              "overview": { "title": "Contrato do aluguel" } },
            { "uuid": "8", "state": "active", "categoryUuid": "109", "details": { "sections": [{ "fields": [
                  { "title": "rede", "id": "network_name", "value": { "string": "Casa da Praia" } },
                  { "title": "senha", "id": "wireless_password", "value": { "concealed": "maresia2024" } },
                  { "title": "segurança", "id": "wireless_security", "value": { "menu": "WPA2" } }]}] },
              "overview": { "title": "Roteador da praia" } }
          ]}]}]
        });
        let mut buf = Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("export.attributes", opts).unwrap();
        zip.write_all(br#"{"version":3}"#).unwrap();
        zip.start_file("export.data", opts).unwrap();
        zip.write_all(data.to_string().as_bytes()).unwrap();
        zip.start_file("files/doc-1__recibo.txt", opts).unwrap();
        zip.write_all(b"recibo").unwrap();
        zip.start_file("files/doc-2__contrato.pdf", opts).unwrap();
        zip.write_all(b"%PDF-1.4").unwrap();
        zip.finish().unwrap();
        buf.into_inner()
    }

    #[test]
    fn onepux_categories_fields_and_attachments() {
        let import = parse(&sample(), 1).unwrap();
        assert_eq!(import.items.len(), 8);
        let gh = &import.items[0];
        assert_eq!(gh.item.title, "GitHub");
        assert!(gh.item.favorite);
        assert_eq!(gh.item.tags, ["trabalho", "dev"]);
        assert_eq!(gh.item.created_at, 1_700_000_000_000);
        let ItemData::Login(l) = &gh.item.data else { panic!() };
        assert_eq!((l.username.as_str(), l.password.as_str()), ("ana@exemplo.com", "Gh!7-exemplo"));
        assert!(l.totp.as_deref().unwrap().contains("JBSWY3DPEHPK3PXP"));
        assert_eq!(l.urls[0].url, "https://github.com/login");
        let labels: Vec<&str> = gh.item.fields.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(labels, ["pergunta secreta", "Senha anterior (2023-07-22)"]);
        assert_eq!(gh.attachments[0].file_name, "recibo.txt");
        assert_eq!(gh.attachments[0].bytes.as_slice(), b"recibo");

        assert!(matches!(import.items[1].item.data, ItemData::SecureNote));
        let ItemData::Card(c) = &import.items[2].item.data else { panic!() };
        assert_eq!((c.number.as_str(), c.expiry.as_str(), c.brand.as_str()), ("4111111111111111", "03/2029", "visa"));
        assert_eq!((c.issuer.as_str(), c.valid_from.as_str()), ("Banco Inter", "03/2024"));
        assert!(import.items[2].item.fields.is_empty(), "{:?}", import.items[2].item.fields);
        let ItemData::Identity(i) = &import.items[3].item.data else { panic!() };
        assert_eq!(
            (i.full_name.as_str(), i.birth_date.as_str(), i.city.as_str()),
            ("Ana Silva", "1990-01-01", "Recife")
        );
        let ItemData::SshKey(k) = &import.items[4].item.data else { panic!("{:?}", import.items[4].converted_from) };
        assert!(k.private_key.contains("BEGIN OPENSSH PRIVATE KEY"));
        assert!(k.public_key.starts_with("ssh-ed25519 "));
        // Passaporte: sem equivalente, vira nota com os campos.
        let passport = &import.items[5];
        assert_eq!(passport.converted_from.as_deref(), Some("Passaporte"));
        assert!(passport.item.tags.contains(&"Arquivado".to_owned()));
        assert!(passport.item.fields.iter().any(|f| f.value == "BR123456"));
        let doc = &import.items[6];
        assert!(matches!(doc.item.data, ItemData::Document));
        assert_eq!(doc.attachments[0].mime_type, "application/pdf");
        let ItemData::WifiNetwork(w) = &import.items[7].item.data else { panic!() };
        assert_eq!((w.ssid.as_str(), w.password.as_str()), ("Casa da Praia", "maresia2024"));
    }
}
