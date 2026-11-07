//! Gerador de senhas, frases-senha e PINs.
//!
//! Toda escolha usa o gerador criptográfico do sistema com amostragem por
//! rejeição, para que cada símbolo seja equiprovável (sem o viés de `% n`).
//! A lista de palavras é a lista longa da EFF (7.776 palavras, CC BY 3.0 US,
//! Electronic Frontier Foundation), embutida no binário.

use zeroize::Zeroizing;

use crate::crypto::{CryptoError, random_fill};

const WORDLIST_TEXT: &str = include_str!("../../data/eff_large_wordlist.txt");
const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?/";
/// Caracteres que se confundem visualmente, removidos com `avoid_ambiguous`.
const AMBIGUOUS: &str = "O0Il1|";

/// As palavras da lista da EFF.
pub fn wordlist() -> Vec<&'static str> {
    WORDLIST_TEXT.lines().filter(|l| !l.is_empty()).collect()
}

/// Opções de senha aleatória.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasswordOptions {
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    pub avoid_ambiguous: bool,
}

impl Default for PasswordOptions {
    /// 20 caracteres com todos os conjuntos, como sugerido ao criar um login.
    fn default() -> Self {
        Self {
            length: 20,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            avoid_ambiguous: false,
        }
    }
}

/// Opções de frase-senha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassphraseOptions {
    pub words: usize,
    pub separator: String,
    pub capitalize: bool,
    pub include_digit: bool,
}

impl Default for PassphraseOptions {
    fn default() -> Self {
        Self {
            words: 5,
            separator: "-".into(),
            capitalize: false,
            include_digit: false,
        }
    }
}

/// Um índice uniforme em `0..n`, por rejeição sobre 32 bits.
fn uniform(n: u32) -> Result<u32, CryptoError> {
    assert!(n > 0);
    let zone = u32::MAX - (u32::MAX % n);
    loop {
        let mut b = [0u8; 4];
        random_fill(&mut b)?;
        let v = u32::from_le_bytes(b);
        if v < zone {
            return Ok(v % n);
        }
    }
}

/// Gera uma senha aleatória. Garante pelo menos um caractere de cada conjunto
/// escolhido (quando o comprimento permite), sorteando posições uniformes.
pub fn password(opts: &PasswordOptions) -> Result<Zeroizing<String>, CryptoError> {
    let filter = |set: &str| -> Vec<char> {
        set.chars()
            .filter(|c| !(opts.avoid_ambiguous && AMBIGUOUS.contains(*c)))
            .collect()
    };
    let mut sets: Vec<Vec<char>> = Vec::new();
    if opts.lowercase {
        sets.push(filter(LOWER));
    }
    if opts.uppercase {
        sets.push(filter(UPPER));
    }
    if opts.digits {
        sets.push(filter(DIGITS));
    }
    if opts.symbols {
        sets.push(filter(SYMBOLS));
    }
    if sets.is_empty() {
        return Err(CryptoError::Input(
            "escolha pelo menos um conjunto de caracteres",
        ));
    }
    if opts.length < 4 || opts.length > 256 {
        return Err(CryptoError::Input("comprimento deve ficar entre 4 e 256"));
    }
    let all: Vec<char> = sets.iter().flatten().copied().collect();
    loop {
        let mut chars = Zeroizing::new(Vec::with_capacity(opts.length));
        for _ in 0..opts.length {
            chars.push(all[uniform(all.len() as u32)? as usize]);
        }
        // Rejeita e sorteia de novo se faltar algum conjunto: mantém a
        // distribuição uniforme entre as senhas válidas.
        if opts.length < sets.len() || sets.iter().all(|set| chars.iter().any(|c| set.contains(c)))
        {
            return Ok(Zeroizing::new(chars.iter().collect()));
        }
    }
}

/// Gera uma frase-senha com palavras da lista da EFF.
pub fn passphrase(opts: &PassphraseOptions) -> Result<Zeroizing<String>, CryptoError> {
    if opts.words < 3 || opts.words > 20 {
        return Err(CryptoError::Input("use entre 3 e 20 palavras"));
    }
    let list = wordlist();
    let mut words: Vec<String> = Vec::with_capacity(opts.words);
    for _ in 0..opts.words {
        let w = list[uniform(list.len() as u32)? as usize];
        words.push(if opts.capitalize {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        } else {
            w.to_owned()
        });
    }
    if opts.include_digit {
        let i = uniform(opts.words as u32)? as usize;
        let d = uniform(10)?;
        words[i].push(char::from(b'0' + d as u8));
    }
    let out = Zeroizing::new(words.join(&opts.separator));
    for w in &mut words {
        zeroize::Zeroize::zeroize(w);
    }
    Ok(out)
}

/// Gera um PIN numérico.
pub fn pin(length: usize) -> Result<Zeroizing<String>, CryptoError> {
    if !(4..=12).contains(&length) {
        return Err(CryptoError::Input("PIN deve ter entre 4 e 12 dígitos"));
    }
    let mut s = Zeroizing::new(String::with_capacity(length));
    for _ in 0..length {
        s.push(char::from(b'0' + uniform(10)? as u8));
    }
    Ok(s)
}

/// Força estimada de uma senha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    VeryWeak = 0,
    Weak = 1,
    Fair = 2,
    Good = 3,
    Strong = 4,
}

/// Estima a força com o zxcvbn (ataques por dicionário, padrões, datas).
/// `context` são palavras do próprio item (título, usuário, site), que tornam
/// a senha mais fraca se ela as contiver.
pub fn strength(password: &str, context: &[&str]) -> Strength {
    match zxcvbn::zxcvbn(password, context).score() {
        zxcvbn::Score::Zero => Strength::VeryWeak,
        zxcvbn::Score::One => Strength::Weak,
        zxcvbn::Score::Two => Strength::Fair,
        zxcvbn::Score::Three => Strength::Good,
        _ => Strength::Strong,
    }
}

/// Entropia, em bits, de uma senha gerada com estas opções (sem contar a
/// pequena redução da exigência de um caractere por conjunto).
pub fn password_entropy_bits(opts: &PasswordOptions) -> f64 {
    let mut n = 0usize;
    let count = |set: &str| {
        set.chars()
            .filter(|c| !(opts.avoid_ambiguous && AMBIGUOUS.contains(*c)))
            .count()
    };
    if opts.lowercase {
        n += count(LOWER);
    }
    if opts.uppercase {
        n += count(UPPER);
    }
    if opts.digits {
        n += count(DIGITS);
    }
    if opts.symbols {
        n += count(SYMBOLS);
    }
    opts.length as f64 * (n as f64).log2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wordlist_is_the_eff_large_list() {
        let list = wordlist();
        assert_eq!(list.len(), 7776);
        assert_eq!(list[0], "abacus");
        let unique: std::collections::HashSet<_> = list.iter().collect();
        assert_eq!(unique.len(), 7776);
    }

    #[test]
    fn default_password_has_20_chars_from_every_set() {
        for _ in 0..200 {
            let p = password(&PasswordOptions::default()).unwrap();
            assert_eq!(p.chars().count(), 20);
            assert!(p.chars().any(|c| c.is_ascii_lowercase()));
            assert!(p.chars().any(|c| c.is_ascii_uppercase()));
            assert!(p.chars().any(|c| c.is_ascii_digit()));
            assert!(p.chars().any(|c| SYMBOLS.contains(c)));
        }
        assert!(password_entropy_bits(&PasswordOptions::default()) > 120.0);
    }

    #[test]
    fn respects_chosen_sets_and_ambiguity() {
        let opts = PasswordOptions {
            length: 64,
            symbols: false,
            uppercase: false,
            avoid_ambiguous: true,
            ..Default::default()
        };
        for _ in 0..50 {
            let p = password(&opts).unwrap();
            assert!(
                p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            );
            assert!(!p.chars().any(|c| AMBIGUOUS.contains(c)));
        }
        let none = PasswordOptions {
            lowercase: false,
            uppercase: false,
            digits: false,
            symbols: false,
            ..Default::default()
        };
        assert!(password(&none).is_err());
        assert!(
            password(&PasswordOptions {
                length: 2,
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn characters_are_roughly_uniform() {
        // 26 letras × 20.000 amostras: cada letra perto de 1/26.
        let opts = PasswordOptions {
            length: 200,
            uppercase: false,
            digits: false,
            symbols: false,
            ..Default::default()
        };
        let mut counts = [0u32; 26];
        for _ in 0..100 {
            for c in password(&opts).unwrap().chars() {
                counts[(c as u8 - b'a') as usize] += 1;
            }
        }
        let expected = 20_000.0 / 26.0;
        for (i, &c) in counts.iter().enumerate() {
            assert!(
                (c as f64 - expected).abs() < expected * 0.15,
                "letra {i}: {c}"
            );
        }
    }

    #[test]
    fn passphrase_options() {
        let list: std::collections::HashSet<_> = wordlist().into_iter().collect();
        let p = passphrase(&PassphraseOptions::default()).unwrap();
        let words: Vec<_> = p.split('-').collect();
        assert_eq!(words.len(), 5);
        assert!(words.iter().all(|w| list.contains(w)));

        let p = passphrase(&PassphraseOptions {
            words: 6,
            separator: " ".into(),
            capitalize: true,
            include_digit: true,
        })
        .unwrap();
        let words: Vec<_> = p.split(' ').collect();
        assert_eq!(words.len(), 6);
        assert!(
            words
                .iter()
                .all(|w| w.chars().next().unwrap().is_uppercase())
        );
        assert_eq!(p.chars().filter(|c| c.is_ascii_digit()).count(), 1);
        assert!(
            passphrase(&PassphraseOptions {
                words: 2,
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn pins() {
        let p = pin(6).unwrap();
        assert_eq!(p.len(), 6);
        assert!(p.chars().all(|c| c.is_ascii_digit()));
        assert!(pin(3).is_err());
    }

    #[test]
    fn strength_estimates() {
        assert!(strength("123456", &[]) <= Strength::Weak);
        assert!(strength("github2024", &["github"]) <= Strength::Fair);
        let generated = password(&PasswordOptions::default()).unwrap();
        assert_eq!(strength(&generated, &[]), Strength::Strong);
        let phrase = passphrase(&PassphraseOptions::default()).unwrap();
        assert!(strength(&phrase, &[]) >= Strength::Good);
    }
}
