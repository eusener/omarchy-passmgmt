//! CSV: o do app Senhas da Apple (`Title,URL,Username,Password,Notes,OTPAuth`)
//! e o genérico, em que o usuário associa cada coluna a um campo.

use serde::{Deserialize, Serialize};

use super::{Import, ImportError, ImportedItem, Result, field, new_item};
use crate::vault::item::{FieldKind, ItemData, Login, LoginUrl, Timestamp};

/// O que uma coluna do CSV representa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "role", content = "label")]
pub enum Column {
    Title,
    Url,
    Username,
    Password,
    Notes,
    Totp,
    Tags,
    /// Campo personalizado com o rótulo dado (o cabeçalho, por padrão).
    Field(String),
    Ignore,
}

/// O CSV lido: cabeçalho e linhas.
#[derive(Debug, Clone, Serialize)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// Lê o CSV (com ou sem BOM, separado por vírgula ou ponto e vírgula).
pub fn table(bytes: &[u8]) -> Result<Table> {
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::Invalid("o CSV não está em UTF-8".into()))?;
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or_default();
    let delimiter = if first.matches(';').count() > first.matches(',').count() { b';' } else { b',' };
    let mut reader =
        ::csv::ReaderBuilder::new().delimiter(delimiter).flexible(true).has_headers(true).from_reader(text.as_bytes());
    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| ImportError::Invalid(e.to_string()))?
        .iter()
        .map(|h| h.trim().to_owned())
        .collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| ImportError::Invalid(e.to_string()))?;
        let row: Vec<String> = record.iter().map(str::to_owned).collect();
        if row.iter().any(|c| !c.trim().is_empty()) {
            rows.push(row);
        }
    }
    Ok(Table { headers, rows })
}

/// Sugere o papel de cada coluna pelo cabeçalho (em português ou inglês, e
/// nos nomes que outros gerenciadores usam).
pub fn suggest(headers: &[String]) -> Vec<Column> {
    headers
        .iter()
        .map(|h| {
            let n = h.trim().to_lowercase().replace(['_', '-'], " ");
            match n.as_str() {
                "title" | "name" | "nome" | "título" | "titulo" | "item" | "account" | "conta" => Column::Title,
                "url" | "urls" | "website" | "site" | "login uri" | "web site" | "endereço" | "endereco" => {
                    Column::Url
                }
                "username" | "user" | "user name" | "login" | "login username" | "usuário" | "usuario" | "email"
                | "e mail" => Column::Username,
                "password" | "senha" | "login password" | "pass" => Column::Password,
                "notes" | "note" | "notas" | "nota" | "extra" | "observações" | "observacoes" | "comments" => {
                    Column::Notes
                }
                "totp" | "otp" | "otpauth" | "login totp" | "2fa" | "one time password" => Column::Totp,
                "tags" | "tag" | "folder" | "pasta" | "grouping" | "group" | "category" | "categoria" => Column::Tags,
                _ if n.is_empty() => Column::Ignore,
                _ => Column::Field(h.trim().to_owned()),
            }
        })
        .collect()
}

/// Converte as linhas em logins conforme o mapeamento.
pub fn convert(table: &Table, mapping: &[Column], now: Timestamp) -> Result<Import> {
    if !mapping.iter().any(|c| matches!(c, Column::Title | Column::Url | Column::Username)) {
        return Err(ImportError::NoMapping);
    }
    let mut out = Import::default();
    for row in &table.rows {
        let mut title = String::new();
        let mut login = Login::default();
        let mut notes = String::new();
        let mut tags = Vec::new();
        let mut fields = Vec::new();
        for (i, column) in mapping.iter().enumerate() {
            let value = row.get(i).map(|v| v.trim()).unwrap_or_default();
            if value.is_empty() {
                continue;
            }
            match column {
                Column::Title => title = value.to_owned(),
                Column::Url => {
                    login.urls.extend(value.split([' ', '\n', ',']).filter(|u| !u.is_empty()).map(|u| LoginUrl {
                        url: u.to_owned(),
                        exact_host: false,
                        allow_http: false,
                    }))
                }
                Column::Username => login.username = value.to_owned(),
                Column::Password => login.password = row[i].clone(),
                Column::Notes => notes = value.to_owned(),
                Column::Totp => login.totp = Some(value.to_owned()),
                Column::Tags => tags
                    .extend(value.split([',', ';', '/']).map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)),
                Column::Field(label) => fields.push(field(label, FieldKind::Text, value)),
                Column::Ignore => {}
            }
        }
        if title.is_empty() {
            title = login
                .urls
                .first()
                .and_then(|u| crate::vault::matching::Page::parse(&u.url).map(|p| p.site()))
                .unwrap_or_else(|| login.username.clone());
        }
        let mut item = new_item(&title, ItemData::Login(login), None, None, now);
        item.notes = notes;
        item.tags = tags;
        item.fields = fields;
        out.items.push(ImportedItem { item, attachments: vec![], converted_from: None });
    }
    Ok(out)
}

/// O CSV do app Senhas (macOS, iOS e iCloud para Windows).
pub fn apple(bytes: &[u8], now: Timestamp) -> Result<Import> {
    let t = table(bytes)?;
    let mapping: Vec<Column> = t
        .headers
        .iter()
        .map(|h| match h.to_ascii_lowercase().as_str() {
            "title" => Column::Title,
            "url" => Column::Url,
            "username" => Column::Username,
            "password" => Column::Password,
            "notes" => Column::Notes,
            "otpauth" => Column::Totp,
            _ => Column::Ignore,
        })
        .collect();
    convert(&t, &mapping, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_passwords_csv() {
        let csv = "Title,URL,Username,Password,Notes,OTPAuth\n\
            exemplo.com.br (ana@exemplo.com),https://exemplo.com.br/,ana@exemplo.com,\"senha, com vírgula\",\"conta antiga\nsegunda linha\",otpauth://totp/Exemplo:ana?secret=JBSWY3DPEHPK3PXP&issuer=Exemplo\n\
            loja.exemplo.org,https://loja.exemplo.org/,ana,s3nh@,,\n";
        let import = apple(csv.as_bytes(), 1).unwrap();
        assert_eq!(import.items.len(), 2);
        let first = &import.items[0].item;
        assert_eq!(first.title, "exemplo.com.br (ana@exemplo.com)");
        assert_eq!(first.notes, "conta antiga\nsegunda linha");
        let ItemData::Login(l) = &first.data else { panic!() };
        assert_eq!(l.password, "senha, com vírgula");
        assert_eq!(l.urls[0].url, "https://exemplo.com.br/");
        assert!(l.totp.as_deref().unwrap().starts_with("otpauth://totp/"));
        let ItemData::Login(l) = &import.items[1].item.data else { panic!() };
        assert_eq!(l.totp, None);
    }

    #[test]
    fn generic_csv_with_suggested_and_chosen_mapping() {
        let csv = "Nome;Endereço;Usuário;Senha;Pasta;PIN do cofre\nBanco;https://banco.exemplo.net;ana.silva;x9!;Finanças/Casa;1234\n;https://forum.exemplo.org;ana;y;;\n";
        let t = table(csv.as_bytes()).unwrap();
        let mut mapping = suggest(&t.headers);
        assert_eq!(
            mapping,
            [
                Column::Title,
                Column::Url,
                Column::Username,
                Column::Password,
                Column::Tags,
                Column::Field("PIN do cofre".into())
            ]
        );
        mapping[5] = Column::Ignore;
        let import = convert(&t, &mapping, 1).unwrap();
        let bank = &import.items[0].item;
        assert_eq!(bank.tags, ["Finanças", "Casa"]);
        assert!(bank.fields.is_empty());
        // Sem título: o site vira o título.
        assert_eq!(import.items[1].item.title, "exemplo.org");
        assert!(matches!(convert(&t, &[Column::Password], 1), Err(ImportError::NoMapping)));
    }
}
