//! Referências a segredos: `opw://<cofre>/<item>/<campo>`.
//!
//! Cofre e item aceitam o nome ou o id. Nomes com `/` usam `%2F`. Os campos
//! aceitam nomes em português e inglês (`senha`/`password`, `usuario`/
//! `username`, `totp`, `url`, `notas`/`notes`, `numero`, `cvv`, `ssid`) ou o
//! rótulo de um campo personalizado.

use super::item::{Item, ItemData};

/// Uma referência já separada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub vault: String,
    pub item: String,
    pub field: String,
}

/// Erros de referência.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReferenceError {
    #[error("referência inválida: use opw://cofre/item/campo")]
    Syntax,
    #[error("cofre não encontrado: {0}")]
    NoVault(String),
    #[error("item não encontrado: {0}")]
    NoItem(String),
    #[error("mais de um item chamado {name}; use o id: {}", .candidates.join(", "))]
    Ambiguous { name: String, candidates: Vec<String> },
    #[error("o item não tem o campo {0}")]
    NoField(String),
}

fn decode(part: &str) -> String {
    part.replace("%2F", "/").replace("%2f", "/").replace("%20", " ").replace("%25", "%")
}

impl Reference {
    pub fn parse(text: &str) -> Result<Self, ReferenceError> {
        let body = text.trim().strip_prefix("opw://").ok_or(ReferenceError::Syntax)?;
        let parts: Vec<&str> = body.split('/').collect();
        let [vault, item, field] = parts.as_slice() else { return Err(ReferenceError::Syntax) };
        if vault.is_empty() || item.is_empty() || field.is_empty() {
            return Err(ReferenceError::Syntax);
        }
        Ok(Self { vault: decode(vault), item: decode(item), field: decode(field) })
    }

    /// Se um texto parece uma referência (para `omapasswd run`).
    pub fn is_reference(text: &str) -> bool {
        text.trim_start().starts_with("opw://")
    }
}

/// Escolhe um item por id ou título exato (sem diferenciar maiúsculas).
pub fn pick_item<'a>(items: &'a [Item], wanted: &str) -> Result<&'a Item, ReferenceError> {
    if let Some(i) = items.iter().find(|i| i.id == wanted) {
        return Ok(i);
    }
    let matches: Vec<&Item> = items.iter().filter(|i| i.title.eq_ignore_ascii_case(wanted)).collect();
    match matches.as_slice() {
        [] => Err(ReferenceError::NoItem(wanted.to_owned())),
        [one] => Ok(one),
        many => Err(ReferenceError::Ambiguous {
            name: wanted.to_owned(),
            candidates: many.iter().map(|i| i.id.clone()).collect(),
        }),
    }
}

/// O valor de um campo de um item.
pub fn field_value(item: &Item, field: &str) -> Result<String, ReferenceError> {
    let f = field.to_lowercase();
    let builtin = match (f.as_str(), &item.data) {
        ("senha" | "password", ItemData::Login(l)) => Some(l.password.clone()),
        ("usuario" | "usuário" | "username" | "user", ItemData::Login(l)) => Some(l.username.clone()),
        ("url", ItemData::Login(l)) => l.urls.first().map(|u| u.url.clone()),
        ("totp" | "otp", ItemData::Login(l)) => l.totp.clone(),
        ("senha" | "password", ItemData::WifiNetwork(w)) => Some(w.password.clone()),
        ("ssid", ItemData::WifiNetwork(w)) => Some(w.ssid.clone()),
        ("numero" | "número" | "number", ItemData::Card(c)) => Some(c.number.clone()),
        ("cvv", ItemData::Card(c)) => Some(c.cvv.clone()),
        ("validade" | "expiry", ItemData::Card(c)) => Some(c.expiry.clone()),
        ("pin", ItemData::Card(c)) => Some(c.pin.clone()),
        ("chave-publica" | "public_key" | "public-key", ItemData::SshKey(k)) => Some(k.public_key.clone()),
        ("chave-privada" | "private_key" | "private-key", ItemData::SshKey(k)) => Some(k.private_key.clone()),
        ("notas" | "notes", _) => Some(item.notes.clone()),
        ("titulo" | "título" | "title", _) => Some(item.title.clone()),
        _ => None,
    };
    if let Some(v) = builtin {
        return Ok(v);
    }
    item.fields
        .iter()
        .find(|c| c.label.to_lowercase() == f || c.id == field)
        .map(|c| c.value.clone())
        .ok_or_else(|| ReferenceError::NoField(field.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::item::{CustomField, FieldKind, Login};

    fn login(id: &str, title: &str, pw: &str) -> Item {
        let mut i = Item::new(
            id.into(),
            title.into(),
            ItemData::Login(Login { username: "eu".into(), password: pw.into(), ..Default::default() }),
            1,
        );
        i.fields.push(CustomField {
            id: "f1".into(),
            label: "Token API".into(),
            kind: FieldKind::Hidden,
            value: "tok".into(),
        });
        i
    }

    #[test]
    fn parses_references() {
        assert_eq!(
            Reference::parse("opw://Pessoal/GitHub/senha").unwrap(),
            Reference { vault: "Pessoal".into(), item: "GitHub".into(), field: "senha".into() }
        );
        assert_eq!(Reference::parse("opw://Dev/Postgres%2Fprod/url").unwrap().item, "Postgres/prod");
        for bad in ["https://x", "opw://so/dois", "opw:///item/campo", "opw://a/b/c/d"] {
            assert_eq!(Reference::parse(bad), Err(ReferenceError::Syntax), "{bad}");
        }
        assert!(Reference::is_reference("opw://a/b/c"));
    }

    #[test]
    fn picks_by_id_or_title_and_reports_ambiguity() {
        let items = vec![login("1", "GitHub", "a"), login("2", "github", "b"), login("3", "Banco", "c")];
        assert_eq!(pick_item(&items, "Banco").unwrap().id, "3");
        assert_eq!(pick_item(&items, "2").unwrap().id, "2");
        match pick_item(&items, "GitHub") {
            Err(ReferenceError::Ambiguous { candidates, .. }) => assert_eq!(candidates, ["1", "2"]),
            other => panic!("{other:?}"),
        }
        assert!(matches!(pick_item(&items, "Nada"), Err(ReferenceError::NoItem(_))));
    }

    #[test]
    fn field_aliases_and_custom_fields() {
        let i = login("1", "GitHub", "s3nha");
        assert_eq!(field_value(&i, "senha").unwrap(), "s3nha");
        assert_eq!(field_value(&i, "PASSWORD").unwrap(), "s3nha");
        assert_eq!(field_value(&i, "usuario").unwrap(), "eu");
        assert_eq!(field_value(&i, "token api").unwrap(), "tok");
        assert!(field_value(&i, "cvv").is_err());
    }
}
