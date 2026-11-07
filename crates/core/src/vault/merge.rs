//! Merge em três vias por campo, sem perder dados.
//!
//! Com a base (última versão confirmada pelo servidor), a versão local e a
//! remota, cada campo é resolvido sozinho: se só um lado mudou, vale esse
//! lado. Se os dois mudaram o mesmo campo para valores diferentes, vale o lado
//! com `updated_at` mais recente, e a versão inteira do outro lado vai para o
//! histórico com a marca de conflito (quem chama guarda essa revisão).
//!
//! Campos são as chaves de primeiro nível do item e, dentro de `data`, as
//! chaves de cada tipo. Listas (URLs, tags, campos personalizados) contam como
//! um campo só.

use serde_json::{Map, Value};

use super::item::{self, Item, SchemaError};

/// Resultado do merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub item: Item,
    /// Algum campo mudou dos dois lados.
    pub conflict: bool,
    /// Nos conflitos, venceu a versão local.
    pub local_won: bool,
}

/// Campos que não participam da comparação (mudam a cada gravação).
const VOLATILE: &[&str] = &[
    "updated_at",
    "conflict_resolved",
    "use_count",
    "last_used_at",
];

fn to_map(item: &Item) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(&item::encode(item)) {
        Ok(Value::Object(m)) => m,
        _ => unreachable!("item sempre serializa como objeto"),
    }
}

/// Mescla `local` e `remote` a partir de `base`.
pub fn merge(base: &Item, local: &Item, remote: &Item) -> Result<Merged, SchemaError> {
    let (b, l, r) = (to_map(base), to_map(local), to_map(remote));
    let local_newer = local.updated_at > remote.updated_at;
    let mut conflict = false;
    let mut out = Map::new();

    let mut keys: Vec<&String> = b.keys().chain(l.keys()).chain(r.keys()).collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        if key == "data" {
            continue;
        }
        if VOLATILE.contains(&key.as_str()) {
            continue;
        }
        let (bv, lv, rv) = (b.get(key), l.get(key), r.get(key));
        let (value, c) = pick(bv, lv, rv, local_newer);
        conflict |= c;
        if let Some(v) = value {
            out.insert(key.clone(), v.clone());
        }
    }

    // `data`: se o tipo mudou de um lado, o item inteiro é um campo só.
    let (bd, ld, rd) = (b.get("data"), l.get("data"), r.get("data"));
    let kind = |v: Option<&Value>| v.and_then(|d| d.get("type")).cloned();
    let data = if kind(ld) == kind(rd) && kind(bd) == kind(ld) {
        let empty = Map::new();
        let as_map = |v: Option<&Value>| {
            v.and_then(Value::as_object)
                .cloned()
                .unwrap_or_else(|| empty.clone())
        };
        let (bm, lm, rm) = (as_map(bd), as_map(ld), as_map(rd));
        let mut dk: Vec<&String> = bm.keys().chain(lm.keys()).chain(rm.keys()).collect();
        dk.sort();
        dk.dedup();
        let mut d = Map::new();
        for k in dk {
            let (v, c) = pick(bm.get(k), lm.get(k), rm.get(k), local_newer);
            conflict |= c;
            if let Some(v) = v {
                d.insert(k.clone(), v.clone());
            }
        }
        Value::Object(d)
    } else {
        let (v, c) = pick(bd, ld, rd, local_newer);
        conflict |= c;
        v.cloned().unwrap_or(Value::Null)
    };
    out.insert("data".into(), data);
    out.insert(
        "updated_at".into(),
        Value::from(local.updated_at.max(remote.updated_at)),
    );
    out.insert(
        "use_count".into(),
        Value::from(local.use_count.max(remote.use_count)),
    );
    out.insert(
        "last_used_at".into(),
        serde_json::to_value(local.last_used_at.max(remote.last_used_at)).unwrap_or(Value::Null),
    );
    out.insert(
        "conflict_resolved".into(),
        Value::from(conflict || local.conflict_resolved || remote.conflict_resolved),
    );

    let item = item::decode(&serde_json::to_vec(&Value::Object(out)).expect("serializa"))?;
    Ok(Merged {
        item,
        conflict,
        local_won: conflict && local_newer,
    })
}

/// Escolhe o valor de um campo. Devolve (valor, houve conflito).
fn pick<'a>(
    base: Option<&'a Value>,
    local: Option<&'a Value>,
    remote: Option<&'a Value>,
    local_newer: bool,
) -> (Option<&'a Value>, bool) {
    if local == remote {
        (local, false)
    } else if local == base {
        (remote, false)
    } else if remote == base {
        (local, false)
    } else if local_newer {
        (local, true)
    } else {
        (remote, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::item::{ItemData, Login};

    fn login(password: &str, notes: &str, updated_at: i64) -> Item {
        let mut i = Item::new(
            "x".into(),
            "Banco".into(),
            ItemData::Login(Login {
                username: "eu".into(),
                password: password.into(),
                ..Default::default()
            }),
            1,
        );
        i.notes = notes.into();
        i.updated_at = updated_at;
        i
    }

    fn pw(i: &Item) -> &str {
        match &i.data {
            ItemData::Login(l) => &l.password,
            _ => panic!(),
        }
    }

    #[test]
    fn different_fields_merge_without_conflict() {
        let base = login("velha", "", 1);
        let desktop = login("nova", "", 10); // trocou a senha
        let laptop = login("velha", "anotação", 20); // trocou as notas, offline
        let m = merge(&base, &desktop, &laptop).unwrap();
        assert!(!m.conflict);
        assert_eq!(pw(&m.item), "nova");
        assert_eq!(m.item.notes, "anotação");
        assert!(!m.item.conflict_resolved);
        assert_eq!(m.item.updated_at, 20);
    }

    #[test]
    fn same_field_newest_wins_and_is_marked() {
        let base = login("velha", "", 1);
        let local = login("local", "", 30);
        let remote = login("remota", "", 20);
        let m = merge(&base, &local, &remote).unwrap();
        assert!(m.conflict && m.local_won);
        assert_eq!(pw(&m.item), "local");
        assert!(m.item.conflict_resolved);

        let m = merge(&base, &login("local", "", 10), &remote).unwrap();
        assert!(m.conflict && !m.local_won);
        assert_eq!(pw(&m.item), "remota");
    }

    #[test]
    fn identical_changes_are_not_a_conflict() {
        let base = login("velha", "", 1);
        let m = merge(&base, &login("igual", "", 5), &login("igual", "", 6)).unwrap();
        assert!(!m.conflict);
        assert_eq!(pw(&m.item), "igual");
    }

    #[test]
    fn type_change_counts_as_one_field() {
        let base = login("velha", "", 1);
        let mut note = login("velha", "", 9);
        note.data = ItemData::SecureNote;
        let m = merge(&base, &note, &login("velha", "remoto", 5)).unwrap();
        assert!(!m.conflict);
        assert_eq!(m.item.data, ItemData::SecureNote);
        assert_eq!(m.item.notes, "remoto");
    }
}
