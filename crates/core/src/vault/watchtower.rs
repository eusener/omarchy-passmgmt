//! Watchtower: senhas fracas, reutilizadas e vazadas, e logins sem 2FA.
//!
//! Tudo aqui é local. A contagem de vazamentos vem de fora por uma função
//! (o cache da checagem por k-anonimato, em `breach`), para que a análise não
//! faça nenhuma consulta por conta própria.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::generator::{Strength, strength};
use super::item::{Item, ItemData};
use super::matching::{Page, registrable};

/// Referência a um item na Watchtower.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemRef {
    pub vault_id: String,
    pub id: String,
}

/// Um grupo de itens com a mesma senha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReusedGroup {
    /// Quantos itens usam a senha, contando os dispensados.
    pub total: usize,
    pub items: Vec<ItemRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Breached {
    #[serde(flatten)]
    pub item: ItemRef,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Weak {
    #[serde(flatten)]
    pub item: ItemRef,
    pub strength: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub breached: Vec<Breached>,
    pub reused: Vec<ReusedGroup>,
    pub weak: Vec<Weak>,
    pub no_2fa: Vec<ItemRef>,
    /// Itens dispensados pelo usuário, com a senha ainda igual.
    pub ignored: Vec<ItemRef>,
    /// Logins com senha cuja faixa de vazamentos ainda não foi baixada.
    pub unchecked: usize,
}

/// Marca de "Ignorar": um hash da senha atual ligado ao item. Fica dentro do
/// item cifrado e só serve para notar que a senha mudou.
pub fn ignore_token(item_id: &str, password: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"omapasswd/v1/watchtower-ignore\0");
    h.update(item_id.as_bytes());
    h.update([0]);
    h.update(password.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// A senha de um item, quando ele tem uma que a Watchtower confere.
pub fn password_of(item: &Item) -> Option<&str> {
    match &item.data {
        ItemData::Login(l) if !l.password.is_empty() => Some(&l.password),
        _ => None,
    }
}

/// O item foi dispensado e a senha não mudou desde então?
pub fn is_ignored(item: &Item) -> bool {
    match (password_of(item), &item.watchtower_ignore) {
        (Some(pw), Some(token)) => *token == ignore_token(&item.id, pw),
        _ => false,
    }
}

/// Domínios registráveis das URLs web de um login. Roteadores e serviços da
/// rede local (IPs, nomes sem sufixo público) ficam de fora: quase nunca têm
/// 2FA para oferecer.
fn sites(item: &Item) -> Vec<String> {
    let ItemData::Login(l) = &item.data else { return vec![] };
    l.urls.iter().filter_map(|u| Page::parse(&u.url)).filter_map(|p| registrable(&p.host)).collect()
}

/// A força da senha de um item, com o título e o usuário como contexto (uma
/// senha que os contém é mais fraca).
pub fn item_strength(item: &Item, password: &str) -> Strength {
    let mut context: Vec<&str> = vec![&item.title];
    if let ItemData::Login(l) = &item.data {
        context.push(&l.username);
    }
    strength(password, &context)
}

/// Analisa os itens. `breach` devolve as ocorrências de uma senha na base de
/// vazamentos (`None` se ainda não se sabe; sempre `None` com a checagem
/// desligada).
pub fn analyze(items: &[(String, Item)], breach: impl Fn(&str) -> Option<u64>) -> Report {
    analyze_with(items, breach, item_strength)
}

/// Como `analyze`, com a estimativa de força fornecida por quem chama (o
/// daemon guarda os resultados, porque o zxcvbn custa alguns milissegundos
/// por senha).
pub fn analyze_with(
    items: &[(String, Item)],
    breach: impl Fn(&str) -> Option<u64>,
    strength_of: impl Fn(&Item, &str) -> Strength,
) -> Report {
    let mut report = Report::default();
    // Sites com passkey: o login já tem um segundo fator mais forte.
    let passkey_sites: HashSet<String> = items
        .iter()
        .filter_map(|(_, i)| match &i.data {
            ItemData::Passkey(p) => Some(registrable(&p.rp_id).unwrap_or_else(|| p.rp_id.clone())),
            _ => None,
        })
        .collect();
    let mut by_password: BTreeMap<[u8; 32], (usize, Vec<ItemRef>)> = BTreeMap::new();

    for (vault_id, item) in items {
        let Some(pw) = password_of(item) else { continue };
        let r = ItemRef { vault_id: vault_id.clone(), id: item.id.clone() };
        let ignored = is_ignored(item);
        let group = by_password.entry(Sha256::digest(pw.as_bytes()).into()).or_default();
        group.0 += 1;
        if ignored {
            report.ignored.push(r);
            continue;
        }
        group.1.push(r.clone());

        match breach(pw) {
            Some(0) => {}
            Some(count) => report.breached.push(Breached { item: r.clone(), count }),
            None => report.unchecked += 1,
        }
        let s = strength_of(item, pw);
        if s <= Strength::Weak {
            report.weak.push(Weak { item: r.clone(), strength: s as u8 });
        }
        if let ItemData::Login(l) = &item.data {
            let sites = sites(item);
            if l.totp.is_none() && !sites.is_empty() && !sites.iter().any(|s| passkey_sites.contains(s)) {
                report.no_2fa.push(r);
            }
        }
    }
    report.reused = by_password
        .into_values()
        .filter(|(total, items)| *total > 1 && !items.is_empty())
        .map(|(total, items)| ReusedGroup { total, items })
        .collect();
    report.reused.sort_by_key(|g| std::cmp::Reverse(g.total));
    report.breached.sort_by_key(|b| std::cmp::Reverse(b.count));
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::item::{Login, LoginUrl, Passkey, PasskeyAlgorithm};

    fn login(id: &str, url: &str, password: &str, totp: bool) -> (String, Item) {
        let data = ItemData::Login(Login {
            username: "ana@exemplo.com".into(),
            password: password.into(),
            urls: vec![LoginUrl { url: url.into(), exact_host: false, allow_http: false }],
            totp: totp.then(|| "JBSWY3DPEHPK3PXP".into()),
            recovery_codes: vec![],
        });
        ("v1".into(), Item::new(id.into(), id.into(), data, 0))
    }

    fn ids(refs: &[ItemRef]) -> Vec<&str> {
        refs.iter().map(|r| r.id.as_str()).collect()
    }

    fn sample() -> Vec<(String, Item)> {
        vec![
            login("loja", "https://loja.exemplo.com.br", "Correto-Cavalo-Bateria-91", true),
            login("forum", "https://forum.exemplo.org", "Correto-Cavalo-Bateria-91", true),
            login("banco", "https://banco.exemplo.net/login", "Correto-Cavalo-Bateria-91", true),
            login("roteador", "http://192.168.0.1", "admin123", false),
            login("email", "https://mail.exemplo.com", "q8#Vt2!pLz@4mW9xR", false),
            login("github", "https://github.com", "u7$Kd3^nQw!8bYp2", false),
            (
                "v1".into(),
                Item::new(
                    "gh-passkey".into(),
                    "GitHub".into(),
                    ItemData::Passkey(Passkey {
                        rp_id: "github.com".into(),
                        user_name: "ana".into(),
                        user_display_name: String::new(),
                        user_handle: "aGFuZGxl".into(),
                        credential_id: "Y3JlZA".into(),
                        algorithm: PasskeyAlgorithm::Es256,
                        private_key: "x".into(),
                    }),
                    0,
                ),
            ),
            ("v1".into(), Item::new("nota".into(), "Nota".into(), ItemData::SecureNote, 0)),
        ]
    }

    #[test]
    fn finds_reused_weak_and_missing_2fa() {
        let r = analyze(&sample(), |_| None);
        assert_eq!(r.reused.len(), 1);
        assert_eq!(r.reused[0].total, 3);
        assert_eq!(ids(&r.reused[0].items), ["loja", "forum", "banco"]);
        assert_eq!(r.weak.iter().map(|w| w.item.id.as_str()).collect::<Vec<_>>(), ["roteador"]);
        // O GitHub tem passkey, os três primeiros têm TOTP e o roteador é da
        // rede local.
        assert_eq!(ids(&r.no_2fa), ["email"]);
        assert_eq!(r.unchecked, 6);
        assert!(r.breached.is_empty());
    }

    #[test]
    fn breach_counts_come_from_the_lookup() {
        let r = analyze(&sample(), |pw| Some(if pw == "admin123" { 42 } else { 0 }));
        assert_eq!(
            r.breached,
            [Breached { item: ItemRef { vault_id: "v1".into(), id: "roteador".into() }, count: 42 }]
        );
        assert_eq!(r.unchecked, 0);
    }

    #[test]
    fn ignore_lasts_until_the_password_changes() {
        let mut items = sample();
        let (_, router) = &mut items[3];
        router.watchtower_ignore = Some(ignore_token(&router.id, "admin123"));
        let r = analyze(&items, |_| Some(5));
        assert_eq!(ids(&r.ignored), ["roteador"]);
        assert!(!r.weak.iter().any(|w| w.item.id == "roteador"));
        assert!(!r.breached.iter().any(|b| b.item.id == "roteador"));

        // A senha mudou: a marca antiga não vale mais.
        if let ItemData::Login(l) = &mut items[3].1.data {
            l.password = "senha".into();
        }
        let r = analyze(&items, |_| None);
        assert!(r.ignored.is_empty());
        assert!(r.weak.iter().any(|w| w.item.id == "roteador"));
    }

    #[test]
    fn an_ignored_member_still_counts_for_reuse() {
        let mut items = sample();
        let (_, loja) = &mut items[0];
        loja.watchtower_ignore = Some(ignore_token(&loja.id, "Correto-Cavalo-Bateria-91"));
        let r = analyze(&items, |_| None);
        assert_eq!(r.reused[0].total, 3);
        assert_eq!(ids(&r.reused[0].items), ["forum", "banco"]);
    }

    #[test]
    fn the_token_is_tied_to_the_item() {
        assert_ne!(ignore_token("a", "x"), ignore_token("b", "x"));
        assert_ne!(ignore_token("a", "x"), ignore_token("a", "y"));
    }
}
