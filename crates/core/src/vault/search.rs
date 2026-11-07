//! Busca local sobre os itens decifrados em memória. Nada sai do dispositivo.
//!
//! A comparação ignora caixa e acentos ("Cartão" acha "cartao"). Os
//! resultados vêm ordenados por relevância do campo (título vale mais que
//! notas), depois favoritos e itens mais usados.

use unicode_normalization::UnicodeNormalization;

use super::item::{Item, ItemData, ItemKind};

/// Filtros da busca. Campos vazios não filtram.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub kinds: Vec<ItemKind>,
    pub vaults: Vec<String>,
    pub tag: Option<String>,
    pub favorites_only: bool,
}

/// Um resultado: o cofre e o id do item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub vault_id: String,
    pub item_id: String,
    pub score: u32,
}

/// Normaliza para comparação: minúsculas, sem acentos.
pub fn fold(s: &str) -> String {
    s.nfd()
        .filter(|c| !is_combining(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_combining(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// Busca `query` em `items` (pares cofre, item). Consulta vazia lista tudo
/// que passa nos filtros.
pub fn search<'a>(
    items: impl IntoIterator<Item = (&'a str, &'a Item)>,
    query: &str,
    filters: &Filters,
) -> Vec<Hit> {
    let terms: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    let tag = filters.tag.as_deref().map(fold);
    let mut hits: Vec<(Hit, bool, u32, i64)> = items
        .into_iter()
        .filter(|(vault, item)| {
            (filters.kinds.is_empty() || filters.kinds.contains(&item.kind()))
                && (filters.vaults.is_empty() || filters.vaults.iter().any(|v| v == vault))
                && (!filters.favorites_only || item.favorite)
                && tag
                    .as_ref()
                    .is_none_or(|t| item.tags.iter().any(|it| fold(it) == *t))
        })
        .filter_map(|(vault, item)| {
            let score = score(item, &terms)?;
            Some((
                Hit {
                    vault_id: vault.to_owned(),
                    item_id: item.id.clone(),
                    score,
                },
                item.favorite,
                item.use_count,
                item.last_used_at.unwrap_or(0),
            ))
        })
        .collect();
    hits.sort_by(|a, b| {
        b.0.score
            .cmp(&a.0.score)
            .then(b.1.cmp(&a.1))
            .then(b.2.cmp(&a.2))
            .then(b.3.cmp(&a.3))
            .then(a.0.item_id.cmp(&b.0.item_id))
    });
    hits.into_iter().map(|h| h.0).collect()
}

/// Todos os termos precisam aparecer em algum campo. A pontuação soma o peso
/// do melhor campo de cada termo.
fn score(item: &Item, terms: &[String]) -> Option<u32> {
    if terms.is_empty() {
        return Some(0);
    }
    let fields = searchable(item);
    let mut total = 0;
    for term in terms {
        let best = fields
            .iter()
            .filter(|(text, _)| text.contains(term.as_str()))
            .map(|(text, weight)| {
                if text.starts_with(term.as_str()) {
                    weight + 1
                } else {
                    *weight
                }
            })
            .max()?;
        total += best;
    }
    Some(total)
}

fn searchable(item: &Item) -> Vec<(String, u32)> {
    let mut f = vec![(fold(&item.title), 10)];
    for t in &item.tags {
        f.push((fold(t), 6));
    }
    f.push((fold(&item.notes), 2));
    match &item.data {
        ItemData::Login(l) => {
            f.push((fold(&l.username), 7));
            for u in &l.urls {
                f.push((fold(&u.url), 8));
            }
        }
        ItemData::Card(c) => f.push((fold(&c.holder), 5)),
        ItemData::Identity(i) => {
            f.push((fold(&i.full_name), 6));
            f.push((fold(&i.email), 6));
        }
        ItemData::WifiNetwork(w) => f.push((fold(&w.ssid), 8)),
        ItemData::Passkey(p) => {
            f.push((fold(&p.rp_id), 8));
            f.push((fold(&p.user_name), 7));
        }
        ItemData::SshKey(_) | ItemData::SecureNote | ItemData::Document => {}
    }
    for field in &item.fields {
        // Campos ocultos não entram na busca, para não vazar por ela.
        if field.kind != super::item::FieldKind::Hidden {
            f.push((fold(&field.label), 3));
            f.push((fold(&field.value), 3));
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::item::{CustomField, FieldKind, Login, LoginUrl};

    fn login(id: &str, title: &str, url: &str, user: &str) -> Item {
        Item::new(
            id.into(),
            title.into(),
            ItemData::Login(Login {
                username: user.into(),
                urls: vec![LoginUrl {
                    url: url.into(),
                    exact_host: false,
                    allow_http: false,
                }],
                ..Default::default()
            }),
            0,
        )
    }

    fn corpus() -> Vec<(String, Item)> {
        let mut gh = login("gh", "GitHub", "https://github.com", "eu");
        gh.favorite = true;
        let mut gist = login("gist", "Gist", "https://gist.github.com", "eu");
        gist.use_count = 50;
        let mut work = login(
            "work",
            "Trabalho",
            "https://git.empresa.com.br",
            "eu@empresa",
        );
        work.tags.push("Trabalho".into());
        let mut card = Item::new(
            "card".into(),
            "Cartão Nubank".into(),
            ItemData::Card(Default::default()),
            0,
        );
        card.notes = "limite alto".into();
        let mut secret = Item::new("note".into(), "Nota".into(), ItemData::SecureNote, 0);
        secret.fields.push(CustomField {
            id: "f".into(),
            label: "pin".into(),
            kind: FieldKind::Hidden,
            value: "github".into(),
        });
        vec![
            ("pessoal".into(), gh),
            ("pessoal".into(), gist),
            ("trabalho".into(), work),
            ("pessoal".into(), card),
            ("pessoal".into(), secret),
        ]
    }

    fn ids(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.item_id.as_str()).collect()
    }

    fn run(q: &str, f: &Filters) -> Vec<Hit> {
        let c = corpus();
        search(c.iter().map(|(v, i)| (v.as_str(), i)), q, f)
    }

    #[test]
    fn finds_by_domain_with_title_matches_first() {
        let hits = run("github", &Filters::default());
        // Título "GitHub" vence; "Gist" acha pela URL; o campo oculto não conta.
        assert_eq!(ids(&hits), ["gh", "gist"]);
    }

    #[test]
    fn ignores_case_and_accents_and_needs_every_term() {
        assert_eq!(ids(&run("cartao", &Filters::default())), ["card"]);
        assert_eq!(ids(&run("CARTÃO limite", &Filters::default())), ["card"]);
        assert!(run("cartao inexistente", &Filters::default()).is_empty());
    }

    #[test]
    fn empty_query_lists_favorites_then_most_used() {
        let hits = run(
            "",
            &Filters {
                kinds: vec![ItemKind::Login],
                ..Default::default()
            },
        );
        assert_eq!(ids(&hits), ["gh", "gist", "work"]);
    }

    #[test]
    fn filters_by_vault_tag_and_favorite() {
        assert_eq!(
            ids(&run(
                "",
                &Filters {
                    vaults: vec!["trabalho".into()],
                    ..Default::default()
                }
            )),
            ["work"]
        );
        assert_eq!(
            ids(&run(
                "",
                &Filters {
                    tag: Some("trabalho".into()),
                    ..Default::default()
                }
            )),
            ["work"]
        );
        assert_eq!(
            ids(&run(
                "",
                &Filters {
                    favorites_only: true,
                    ..Default::default()
                }
            )),
            ["gh"]
        );
    }
}
