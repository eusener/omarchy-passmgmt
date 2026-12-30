//! Valores com segredos do cofre, apagados da memória ao serem descartados.

use serde_json::Value;
use zeroize::Zeroize;

/// Um JSON cujos textos são zerados no descarte.
#[derive(Default, PartialEq)]
pub struct Secret(pub Value);

/// Zera todo texto de `value`, em qualquer nível, e o deixa nulo.
pub fn wipe(value: &mut Value) {
    match value {
        Value::String(text) => text.zeroize(),
        Value::Array(list) => list.iter_mut().for_each(wipe),
        Value::Object(map) => map.values_mut().for_each(wipe),
        _ => {}
    }
    *value = Value::Null;
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// Nunca mostra o conteúdo num log.
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn wiping_reaches_nested_texts() {
        // `zeroize` zera e encurta o texto no lugar, então o buffer que resta tem
        // só zeros até a capacidade.
        let mut text = String::from("cobre-Lago7-trilha");
        let (at, len) = (text.as_ptr(), text.len());
        text.zeroize();
        // SAFETY: `text` ainda é dono do buffer, de capacidade maior ou igual a `len`.
        assert!(unsafe { std::slice::from_raw_parts(at, len) }.iter().all(|b| *b == 0));

        let mut value = json!({ "data": { "password": "x", "codes": [{ "code": "y" }] } });
        wipe(&mut value);
        assert_eq!(value, Value::Null);
        assert_eq!(format!("{:?}", Secret(json!("senha"))), "Secret(…)");
    }
}
