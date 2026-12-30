//! Textos do app em inglês e português. Os catálogos usam nomes, e não a frase
//! em inglês, como chave; um texto com contagem tem as formas de plural.

use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::SharedString;
use serde_json::Value;

type Catalog = BTreeMap<String, Value>;

static EN: LazyLock<Catalog> = LazyLock::new(|| parse(include_str!("../i18n/en.json")));
static PT_BR: LazyLock<Catalog> = LazyLock::new(|| parse(include_str!("../i18n/pt-BR.json")));
#[cfg(not(test))]
static PORTUGUESE: AtomicBool = AtomicBool::new(false);
// Os testes rodam juntos, cada um no idioma dele.
#[cfg(test)]
thread_local!(static PORTUGUESE: AtomicBool = const { AtomicBool::new(false) });

fn parse(json: &str) -> Catalog {
    serde_json::from_str(json).expect("catálogo embutido válido")
}

/// Um idioma sem catálogo usa o inglês.
pub fn set_language(code: &str) {
    with(|p| p.store(code == "pt-BR", Ordering::Relaxed));
}

pub(crate) fn portuguese() -> bool {
    with(|p| p.load(Ordering::Relaxed))
}

#[cfg(not(test))]
fn with<R>(f: impl FnOnce(&AtomicBool) -> R) -> R {
    f(&PORTUGUESE)
}

#[cfg(test)]
fn with<R>(f: impl FnOnce(&AtomicBool) -> R) -> R {
    PORTUGUESE.with(f)
}

fn look_up(key: &str, count: Option<i64>, portuguese: bool) -> &str {
    let catalog: &'static Catalog = if portuguese { &PT_BR } else { &EN };
    catalog.get(key).and_then(|text| form(text, count, portuguese)).unwrap_or(key)
}

/// O texto, ou a forma dele para a contagem.
fn form(text: &Value, count: Option<i64>, portuguese: bool) -> Option<&str> {
    // CLDR: em português, 0 é singular.
    let one = count.is_some_and(|n| n == 1 || (portuguese && n == 0));
    text.as_str().or_else(|| text[if one { "one" } else { "other" }].as_str())
}

pub fn t(key: &str) -> SharedString {
    look_up(key, None, portuguese()).to_owned().into()
}

/// Com a contagem no lugar de `{n}`.
pub fn tn(key: &str, n: i64) -> SharedString {
    look_up(key, Some(n), portuguese()).replace("{n}", &n.to_string()).into()
}

/// Com cada `{nome}` trocado pelo valor. Um valor não é relido em busca de nomes.
pub fn tf(key: &str, args: &[(&str, &str)]) -> SharedString {
    fill(look_up(key, None, portuguese()), args).into()
}

fn fill(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}').map(|e| start + e) else { break };
        out.push_str(&rest[..start]);
        match args.iter().find(|(name, _)| *name == &rest[start + 1..end]) {
            Some((_, value)) => out.push_str(value),
            None => out.push_str(&rest[start..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_catalogs_have_the_same_keys_shapes_and_values() {
        let names = |v: &Value| {
            let text = v.as_str().or_else(|| v["other"].as_str()).expect("texto ou plural com \"other\"").to_owned();
            let mut names: Vec<String> =
                text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|(n, _)| n.to_owned()).collect();
            names.sort();
            names
        };
        assert_eq!(EN.keys().collect::<Vec<_>>(), PT_BR.keys().collect::<Vec<_>>());
        for (key, en) in EN.iter() {
            assert_eq!(en.is_string(), PT_BR[key].is_string(), "{key}");
            assert_eq!(names(en), names(&PT_BR[key]), "{key}");
        }
    }

    /// Toda chave usada no código existe, e toda chave existente é usada.
    #[test]
    fn the_code_and_the_catalogs_agree() {
        fn sources(dir: &std::path::Path, out: &mut String) {
            for entry in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                if entry.is_dir() {
                    sources(&entry, out);
                } else if entry.extension().is_some_and(|e| e == "rs") {
                    out.push_str(&std::fs::read_to_string(entry).unwrap());
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut code = String::new();
        sources(&root.join("src"), &mut code);
        sources(&root.join("../app/src"), &mut code);
        for key in EN.keys() {
            assert!(code.contains(&format!("\"{key}\"")), "sem uso: {key}");
        }
        for call in ["t(\"", "tn(\"", "tf(\""] {
            for (at, _) in code.match_indices(call) {
                let before = code[..at].chars().next_back().unwrap_or(' ');
                if before.is_alphanumeric() || before == '_' || before == '.' {
                    continue;
                }
                let key = code[at + call.len()..].split('"').next().unwrap();
                assert!(EN.contains_key(key) || key.contains(' '), "sem tradução: {key}");
            }
        }
    }

    #[test]
    fn plurals_follow_each_language() {
        let text = serde_json::json!({ "one": "um", "other": "vários" });
        let forms = |portuguese| [0, 1, 2].map(|n| form(&text, Some(n), portuguese).unwrap());
        assert_eq!(forms(false), ["vários", "um", "vários"]);
        assert_eq!(forms(true), ["um", "um", "vários"]);
        assert_eq!(form(&Value::from("fixo"), Some(1), true), Some("fixo"));
    }

    #[test]
    fn values_are_filled_once() {
        assert_eq!(fill("{a} de {b} {c}", &[("a", "{b}"), ("b", "2")]), "{b} de 2 {c}");
    }

    #[test]
    fn a_language_without_a_catalog_is_english() {
        assert_eq!(look_up("fatal.no_session", None, false), "There is no graphical session.");
        assert_eq!(look_up("fatal.no_session", None, true), "Não há sessão gráfica.");
        assert_eq!(look_up("nao.existe", None, true), "nao.existe");
    }
}
