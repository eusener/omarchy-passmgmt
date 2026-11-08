//! Importação de outros gerenciadores: `.1pux` do 1Password, CSV do Apple
//! Senhas, JSON (não cifrado) do Bitwarden e CSV genérico com mapeamento de
//! colunas escolhido pelo usuário.
//!
//! Os importadores só leem: devolvem itens prontos (com anexos em memória),
//! e quem chama mostra a prévia, decide o destino e grava. O arquivo de
//! origem nunca é alterado. Itens sem tipo equivalente viram Nota segura, com
//! o conteúdo preservado em campos, e a prévia os lista.

pub mod bitwarden;
pub mod csv;
pub mod onepux;

use serde::Serialize;
use zeroize::Zeroizing;

use crate::vault::item::{CustomField, FieldKind, Item, ItemData, ItemKind, Timestamp};
use crate::vault::matching::{Page, registrable};

/// Erros de importação.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("arquivo inválido: {0}")]
    Invalid(String),
    #[error("a exportação está cifrada; exporte de novo sem senha (JSON não cifrado)")]
    Encrypted,
    #[error("formato não reconhecido")]
    UnknownFormat,
    #[error("o CSV precisa de uma coluna associada ao título, à URL ou ao usuário")]
    NoMapping,
}

pub type Result<T> = std::result::Result<T, ImportError>;

/// Formatos aceitos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    OnePux,
    AppleCsv,
    BitwardenJson,
    Csv,
}

/// Um anexo lido do arquivo.
pub struct ImportedAttachment {
    pub file_name: String,
    pub mime_type: String,
    pub bytes: Zeroizing<Vec<u8>>,
}

/// Um item convertido, com os anexos ainda em memória.
pub struct ImportedItem {
    pub item: Item,
    pub attachments: Vec<ImportedAttachment>,
    /// Tipo de origem, quando o item virou Nota segura por não ter equivalente.
    pub converted_from: Option<String>,
}

/// O resultado de ler um arquivo.
#[derive(Default)]
pub struct Import {
    pub items: Vec<ImportedItem>,
}

/// Reconhece o formato pelo nome e pelo começo do conteúdo.
pub fn detect(file_name: &str, bytes: &[u8]) -> Option<Format> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".1pux") || bytes.starts_with(b"PK\x03\x04") {
        return Some(Format::OnePux);
    }
    let text = std::str::from_utf8(bytes).ok()?.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with('{') {
        return Some(Format::BitwardenJson);
    }
    let header = text.lines().next().unwrap_or_default().trim().to_ascii_lowercase();
    if header == "title,url,username,password,notes,otpauth" {
        return Some(Format::AppleCsv);
    }
    (lower.ends_with(".csv") || header.contains(',')).then_some(Format::Csv)
}

/// Um id novo para itens e campos.
pub(crate) fn new_id() -> String {
    crate::crypto::account::new_id().expect("gerador do sistema")
}

/// Um item novo, com datas de origem quando houver.
pub(crate) fn new_item(
    title: &str,
    data: ItemData,
    created: Option<Timestamp>,
    updated: Option<Timestamp>,
    now: Timestamp,
) -> Item {
    let title = if title.trim().is_empty() { "Sem título" } else { title.trim() };
    let mut item = Item::new(new_id(), title.to_owned(), data, now);
    if let Some(c) = created.filter(|c| *c > 0) {
        item.created_at = c;
    }
    item.updated_at = updated.filter(|u| *u > 0).unwrap_or(item.created_at.max(now));
    item
}

pub(crate) fn field(label: &str, kind: FieldKind, value: &str) -> CustomField {
    CustomField { id: new_id(), label: label.to_owned(), kind, value: value.to_owned() }
}

/// Quantos itens de cada tipo e quais viraram Nota segura.
#[derive(Debug, Default, Serialize)]
pub struct Counts {
    pub total: usize,
    pub by_kind: std::collections::BTreeMap<String, usize>,
    pub attachments: usize,
}

impl Import {
    pub fn counts(&self) -> Counts {
        let mut c = Counts { total: self.items.len(), ..Default::default() };
        for i in &self.items {
            let kind = serde_json::to_value(i.item.kind()).ok().and_then(|v| v.as_str().map(str::to_owned));
            *c.by_kind.entry(kind.unwrap_or_default()).or_default() += 1;
            c.attachments += i.attachments.len();
        }
        c
    }
}

/// Chave de duplicata: tipo, título, site e usuário.
pub type DupKey = (ItemKind, String, String, String);

/// A chave de duplicata: tipo, título, site e usuário, normalizados.
pub fn duplicate_key(item: &Item) -> DupKey {
    let title = item.title.trim().to_lowercase();
    let (site, user) = match &item.data {
        ItemData::Login(l) => {
            let site = l
                .urls
                .iter()
                .find_map(|u| Page::parse(&u.url))
                .map(|p| registrable(&p.host).unwrap_or(p.host))
                .unwrap_or_default();
            (site, l.username.trim().to_lowercase())
        }
        ItemData::WifiNetwork(w) => (String::new(), w.ssid.clone()),
        ItemData::SshKey(k) => (String::new(), k.fingerprint.clone()),
        _ => (String::new(), String::new()),
    };
    (item.kind(), title, site, user)
}

/// Mescla um item importado num que já existe: valores não vazios do
/// importado prevalecem, listas (URLs, tags, campos, códigos) são unidas. O
/// estado anterior fica no histórico do item.
pub fn merge(existing: &mut Item, incoming: &Item) {
    fn take(dst: &mut String, src: &str) {
        if !src.trim().is_empty() {
            *dst = src.to_owned();
        }
    }
    for t in &incoming.tags {
        if !existing.tags.contains(t) {
            existing.tags.push(t.clone());
        }
    }
    existing.favorite |= incoming.favorite;
    if !incoming.notes.trim().is_empty() && !existing.notes.contains(incoming.notes.trim()) {
        if existing.notes.trim().is_empty() {
            existing.notes = incoming.notes.clone();
        } else {
            existing.notes = format!("{}\n\n{}", existing.notes.trim_end(), incoming.notes.trim());
        }
    }
    for f in &incoming.fields {
        if !existing.fields.iter().any(|e| e.label == f.label && e.value == f.value) {
            existing.fields.push(f.clone());
        }
    }
    match (&mut existing.data, &incoming.data) {
        (ItemData::Login(e), ItemData::Login(i)) => {
            take(&mut e.username, &i.username);
            take(&mut e.password, &i.password);
            for u in &i.urls {
                if !e.urls.iter().any(|x| x.url == u.url) {
                    e.urls.push(u.clone());
                }
            }
            if i.totp.as_deref().is_some_and(|t| !t.is_empty()) {
                e.totp = i.totp.clone();
            }
            for c in &i.recovery_codes {
                if !e.recovery_codes.iter().any(|x| x.code == c.code) {
                    e.recovery_codes.push(c.clone());
                }
            }
        }
        (ItemData::Card(e), ItemData::Card(i)) => {
            take(&mut e.holder, &i.holder);
            take(&mut e.number, &i.number);
            take(&mut e.expiry, &i.expiry);
            take(&mut e.cvv, &i.cvv);
            take(&mut e.pin, &i.pin);
            take(&mut e.brand, &i.brand);
        }
        (e, i) if e.kind() == i.kind() && !matches!(i, ItemData::SecureNote | ItemData::Document) => *e = i.clone(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::item::{Login, LoginUrl};

    fn login(title: &str, url: &str, user: &str, pw: &str) -> Item {
        Item::new(
            "x".into(),
            title.into(),
            ItemData::Login(Login {
                username: user.into(),
                password: pw.into(),
                urls: vec![LoginUrl { url: url.into(), exact_host: false, allow_http: false }],
                ..Default::default()
            }),
            0,
        )
    }

    #[test]
    fn detects_formats() {
        assert_eq!(detect("export.1pux", b""), Some(Format::OnePux));
        assert_eq!(detect("a.json", b"{\"items\":[]}"), Some(Format::BitwardenJson));
        assert_eq!(detect("Senhas.csv", b"Title,URL,Username,Password,Notes,OTPAuth\n"), Some(Format::AppleCsv));
        assert_eq!(detect("planilha.csv", b"nome,site,login,senha\n"), Some(Format::Csv));
        assert_eq!(detect("foto.png", &[0x89, b'P', b'N', b'G']), None);
    }

    #[test]
    fn duplicates_match_by_title_site_and_user() {
        let a = login("GitHub", "https://github.com/login", "Ana", "1");
        let b = login(" github ", "https://gist.github.com", "ana", "2");
        let c = login("GitHub", "https://github.com", "bia", "1");
        assert_eq!(duplicate_key(&a), duplicate_key(&b));
        assert_ne!(duplicate_key(&a), duplicate_key(&c));
    }

    #[test]
    fn merge_prefers_imported_values_and_unites_lists() {
        let mut a = login("GitHub", "https://github.com", "ana", "velha");
        a.tags = vec!["trabalho".into()];
        let mut b = login("GitHub", "https://github.com/login", "", "nova");
        b.tags = vec!["dev".into()];
        b.notes = "conta principal".into();
        merge(&mut a, &b);
        let ItemData::Login(l) = &a.data else { panic!() };
        assert_eq!(l.password, "nova");
        assert_eq!(l.username, "ana");
        assert_eq!(l.urls.len(), 2);
        assert_eq!(a.tags, ["trabalho", "dev"]);
        assert_eq!(a.notes, "conta principal");
    }
}
