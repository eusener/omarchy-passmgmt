//! Regras de formato de cartão e identidade: bandeira, grupos, Luhn, CPF,
//! máscaras e datas.
//!
//! As mesmas regras existem em `desktop/src/ui/Formats.js`, para a máscara
//! enquanto o usuário digita. As duas implementações são testadas com os
//! vetores de `tests/fixtures/formats.json`.
//!
//! Formatos guardados: validade `MM/AAAA`, datas `AAAA-MM-DD`, CPF
//! `000.000.000-00`, CEP `00000-000`, número do cartão só com dígitos. Um
//! valor fora do formato fica como está (a validação só avisa).

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// Faixas de BIN da Elo (seis primeiros dígitos, inclusivas).
const ELO: &[(u32, u32)] = &[
    (401178, 401179),
    (431274, 431274),
    (438935, 438935),
    (451416, 451416),
    (457393, 457393),
    (457631, 457632),
    (504175, 504175),
    (506699, 506778),
    (509000, 509999),
    (627780, 627780),
    (636297, 636297),
    (636368, 636368),
    (650031, 650033),
    (650035, 650051),
    (650405, 650439),
    (650485, 650538),
    (650541, 650598),
    (650700, 650718),
    (650720, 650727),
    (650901, 650978),
    (651652, 651679),
    (655000, 655019),
    (655021, 655058),
];

/// Prefixos da Hipercard.
const HIPERCARD: &[&str] = &["606282", "384100", "384140", "384160"];

/// A bandeira pelo número: `visa`, `mastercard`, `elo`, `amex`, `hipercard`
/// ou vazio. Elo e Hipercard vêm antes, porque alguns prefixos deles caem nas
/// faixas de Visa e Mastercard.
pub fn brand(number: &str) -> &'static str {
    let d = digits(number);
    if d.is_empty() {
        return "";
    }
    if d.len() >= 6 {
        let bin: u32 = d[..6].parse().unwrap_or(0);
        if ELO.iter().any(|&(lo, hi)| (lo..=hi).contains(&bin)) {
            return "elo";
        }
        if HIPERCARD.iter().any(|p| d.starts_with(p)) {
            return "hipercard";
        }
    }
    let n = |len: usize| d.get(..len).and_then(|p| p.parse::<u32>().ok());
    if matches!(n(2), Some(34 | 37)) {
        return "amex";
    }
    if matches!(n(2), Some(51..=55)) || matches!(n(4), Some(2221..=2720)) {
        return "mastercard";
    }
    if d.starts_with('4') {
        return "visa";
    }
    ""
}

/// Os tamanhos dos grupos do número para a bandeira.
pub fn groups(brand: &str) -> &'static [usize] {
    if brand == "amex" { &[4, 6, 5] } else { &[4, 4, 4, 4, 3] }
}

/// O número agrupado conforme a bandeira detectada (`4111 1111 1111 1111`).
pub fn group(number: &str) -> String {
    let d = digits(number);
    let mut out = Vec::new();
    let mut rest = d.as_str();
    for &size in groups(brand(&d)) {
        if rest.is_empty() {
            break;
        }
        let (head, tail) = rest.split_at(size.min(rest.len()));
        out.push(head);
        rest = tail;
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out.join(" ")
}

/// Verificação de Luhn (números de 12 a 19 dígitos).
pub fn luhn(number: &str) -> bool {
    let d = digits(number);
    if !(12..=19).contains(&d.len()) {
        return false;
    }
    let sum: u32 = d
        .bytes()
        .rev()
        .enumerate()
        .map(|(i, b)| {
            let x = u32::from(b - b'0');
            if i % 2 == 1 {
                let y = x * 2;
                if y > 9 { y - 9 } else { y }
            } else {
                x
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// Dígitos do código de segurança: 4 no Amex, 3 nas demais.
pub fn cvv_length(brand: &str) -> usize {
    if brand == "amex" { 4 } else { 3 }
}

/// CPF com os dois dígitos verificadores certos (e não todos iguais).
pub fn cpf_valid(cpf: &str) -> bool {
    let d: Vec<u32> = digits(cpf).bytes().map(|b| u32::from(b - b'0')).collect();
    if d.len() != 11 || d.iter().all(|&x| x == d[0]) {
        return false;
    }
    let check = |len: usize| {
        let sum: u32 = d[..len].iter().enumerate().map(|(i, &x)| x * (len as u32 + 1 - i as u32)).sum();
        let r = sum * 10 % 11;
        if r == 10 { 0 } else { r }
    };
    check(9) == d[9] && check(10) == d[10]
}

/// Aplica uma máscara de grupos e separadores aos dígitos, sem separador
/// pendurado no fim (para a máscara enquanto se digita).
fn mask(d: &str, parts: &[(usize, &str)]) -> String {
    let mut out = String::new();
    let mut rest = d;
    for &(size, sep) in parts {
        if rest.is_empty() {
            break;
        }
        let (head, tail) = rest.split_at(size.min(rest.len()));
        out.push_str(head);
        rest = tail;
        if !rest.is_empty() {
            out.push_str(sep);
        }
    }
    out.push_str(rest);
    out
}

/// `000.000.000-00`, progressivo.
pub fn mask_cpf(s: &str) -> String {
    let d = digits(s);
    mask(&d[..d.len().min(11)], &[(3, "."), (3, "."), (3, "-"), (2, "")])
}

/// `00000-000`, progressivo.
pub fn mask_cep(s: &str) -> String {
    let d = digits(s);
    mask(&d[..d.len().min(8)], &[(5, "-"), (3, "")])
}

/// `(00) 00000-0000` ou `(00) 0000-0000`, progressivo. Começando com `+`
/// (número internacional), fica como está.
pub fn mask_phone(s: &str) -> String {
    if s.trim_start().starts_with('+') {
        return s.to_owned();
    }
    let d = digits(s);
    let d = &d[..d.len().min(11)];
    if d.is_empty() {
        return String::new();
    }
    if d.len() <= 2 {
        return format!("({d}");
    }
    let (ddd, rest) = d.split_at(2);
    let local = if rest.len() == 9 {
        format!("{}-{}", &rest[..5], &rest[5..])
    } else if rest.len() > 4 {
        format!("{}-{}", &rest[..4], &rest[4..])
    } else {
        rest.to_owned()
    };
    format!("({ddd}) {local}")
}

/// `MM/AA`, progressivo (a validade enquanto se digita).
pub fn mask_expiry(s: &str) -> String {
    let d = digits(s);
    mask(&d[..d.len().min(4)], &[(2, "/"), (2, "")])
}

/// `DD/MM/AAAA`, progressivo.
pub fn mask_date(s: &str) -> String {
    let d = digits(s);
    mask(&d[..d.len().min(8)], &[(2, "/"), (2, "/"), (4, "")])
}

fn parse_month_year(expiry: &str) -> Option<(u32, u32)> {
    let (m, y) = expiry.split_once('/')?;
    if m.len() != 2 || y.len() != 4 {
        return None;
    }
    let (m, y) = (m.parse().ok()?, y.parse().ok()?);
    (1..=12).contains(&m).then_some((m, y))
}

/// `MM/AAAA` guardado → `MM/AA` na tela.
pub fn expiry_display(expiry: &str) -> String {
    match parse_month_year(expiry) {
        Some((m, y)) => format!("{m:02}/{:02}", y % 100),
        None => expiry.to_owned(),
    }
}

/// O que o usuário digitou (`0830`, `08/30`, `08/2030`) → `MM/AAAA`. Fora do
/// formato, fica como veio.
pub fn expiry_canonical(input: &str) -> String {
    let d = digits(input);
    let (m, y) = match d.len() {
        4 => (&d[..2], format!("20{}", &d[2..])),
        6 => (&d[..2], d[2..].to_owned()),
        _ => return input.to_owned(),
    };
    match m.parse::<u32>() {
        Ok(month) if (1..=12).contains(&month) => format!("{m}/{y}"),
        _ => input.to_owned(),
    }
}

fn parse_iso(date: &str) -> Option<(u32, u32, u32)> {
    let mut p = date.split('-');
    let (y, m, d) = (p.next()?, p.next()?, p.next()?);
    if p.next().is_some() || y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    let (y, m, d) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    valid_day(y, m, d).then_some((y, m, d))
}

fn valid_day(y: u32, m: u32, d: u32) -> bool {
    let leap = (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
    let max = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=max).contains(&d)
}

/// `AAAA-MM-DD` guardado → `DD/MM/AAAA` na tela.
pub fn date_display(date: &str) -> String {
    match parse_iso(date) {
        Some((y, m, d)) => format!("{d:02}/{m:02}/{y:04}"),
        None => date.to_owned(),
    }
}

/// `31011990`, `31/01/1990` ou `1990-01-31` → `AAAA-MM-DD`. Data impossível
/// ou incompleta fica como veio.
pub fn date_canonical(input: &str) -> String {
    if parse_iso(input).is_some() {
        return input.to_owned();
    }
    let d = digits(input);
    if d.len() != 8 {
        return input.to_owned();
    }
    let (day, month, year) = (&d[..2], &d[2..4], &d[4..]);
    match (day.parse(), month.parse(), year.parse()) {
        (Ok(dd), Ok(mm), Ok(yy)) if valid_day(yy, mm, dd) => format!("{year}-{month}-{day}"),
        _ => input.to_owned(),
    }
}

/// A validade `MM/AAAA` já passou em relação a hoje (`AAAA-MM-DD`)? O cartão
/// vale até o fim do mês. Fora do formato, não é vencido.
pub fn expiry_expired(expiry: &str, today: &str) -> bool {
    match (parse_month_year(expiry), parse_iso(today)) {
        (Some((m, y)), Some((ty, tm, _))) => (y, m) < (ty, tm),
        _ => false,
    }
}

/// A data `AAAA-MM-DD` é anterior a hoje? Fora do formato, não é vencida.
pub fn date_expired(date: &str, today: &str) -> bool {
    match (parse_iso(date), parse_iso(today)) {
        (Some(d), Some(t)) => d < t,
        _ => false,
    }
}

/// Hoje, `AAAA-MM-DD`, em UTC.
pub fn today() -> String {
    let days = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
        / 86400) as i64;
    // Dias desde a época → data civil (Howard Hinnant).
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const VECTORS: &str = include_str!("../../../../tests/fixtures/formats.json");

    fn cases(name: &str) -> Vec<Vec<Value>> {
        let v: Value = serde_json::from_str(VECTORS).unwrap();
        serde_json::from_value(v[name].clone()).unwrap_or_else(|_| panic!("vetores {name}"))
    }

    fn check_str(name: &str, f: impl Fn(&str) -> String) {
        for c in cases(name) {
            let input = c[0].as_str().unwrap();
            assert_eq!(f(input), c[1].as_str().unwrap(), "{name}({input:?})");
        }
    }

    #[test]
    fn shared_vectors() {
        check_str("brand", |s| brand(s).to_owned());
        check_str("group", group);
        check_str("mask_cpf", mask_cpf);
        check_str("mask_cep", mask_cep);
        check_str("mask_phone", mask_phone);
        check_str("mask_expiry", mask_expiry);
        check_str("mask_date", mask_date);
        check_str("expiry_display", expiry_display);
        check_str("expiry_canonical", expiry_canonical);
        check_str("date_display", date_display);
        check_str("date_canonical", date_canonical);
        for c in cases("luhn") {
            assert_eq!(luhn(c[0].as_str().unwrap()), c[1].as_bool().unwrap(), "luhn({})", c[0]);
        }
        for c in cases("cpf_valid") {
            assert_eq!(cpf_valid(c[0].as_str().unwrap()), c[1].as_bool().unwrap(), "cpf_valid({})", c[0]);
        }
        for c in cases("cvv_length") {
            assert_eq!(cvv_length(c[0].as_str().unwrap()), c[1].as_u64().unwrap() as usize, "cvv_length({})", c[0]);
        }
        for c in cases("expiry_expired") {
            let (e, t) = (c[0].as_str().unwrap(), c[1].as_str().unwrap());
            assert_eq!(expiry_expired(e, t), c[2].as_bool().unwrap(), "expiry_expired({e}, {t})");
        }
        for c in cases("date_expired") {
            let (d, t) = (c[0].as_str().unwrap(), c[1].as_str().unwrap());
            assert_eq!(date_expired(d, t), c[2].as_bool().unwrap(), "date_expired({d}, {t})");
        }
    }

    #[test]
    fn today_is_an_iso_date() {
        assert!(parse_iso(&today()).is_some());
    }
}
