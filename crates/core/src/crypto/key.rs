//! Chave simétrica de 256 bits, apagada da memória ao sair de escopo.

use zeroize::{Zeroize, ZeroizeOnDrop};

use super::{Result, random_array};

/// Uma chave simétrica de 256 bits.
///
/// Não implementa `Debug` com o conteúdo nem `Copy`: a chave só sai deste tipo
/// por `expose`, de forma explícita, e é zerada no `Drop`.
#[derive(Clone, Zeroize, ZeroizeOnDrop, PartialEq, Eq)]
pub struct SymmetricKey([u8; 32]);

impl SymmetricKey {
    pub const LEN: usize = 32;

    /// Gera uma chave aleatória.
    pub fn generate() -> Result<Self> {
        Ok(Self(random_array()?))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Acesso explícito aos bytes da chave.
    pub fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

impl std::fmt::Debug for SymmetricKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SymmetricKey(<oculta>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_prints_the_key() {
        let key = SymmetricKey::from_bytes([0xAB; 32]);
        let shown = format!("{key:?}");
        assert!(!shown.to_lowercase().contains("ab"), "{shown}");
    }

    #[test]
    fn generated_keys_differ() {
        assert_ne!(
            SymmetricKey::generate().unwrap(),
            SymmetricKey::generate().unwrap()
        );
    }
}
