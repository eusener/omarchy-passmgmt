//! Fachada do `omapasswd-core` para os apps móveis.
//!
//! O Kotlin (e, no futuro, o Swift) fala só com o que este crate exporta via
//! UniFFI. Toda a criptografia continua no `core`: aqui ficam só a tradução de
//! tipos e o runtime assíncrono (D2 do design da change `add-android-app`).

uniffi::setup_scaffolding!();

/// Versão do `omapasswd-core` embutida na biblioteca. Serve de teste de fumaça
/// para conferir que o app carregou a biblioteca nativa certa.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Exemplo de método assíncrono: espera `millis` no runtime tokio do FFI e
/// devolve o valor recebido. Prova que o Kotlin consegue chamar `suspend fun`.
#[uniffi::export(async_runtime = "tokio")]
pub async fn echo_after(millis: u64, value: String) -> String {
    tokio::time::sleep(std::time::Duration::from_millis(millis)).await;
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versao_do_core() {
        assert_eq!(core_version(), env!("CARGO_PKG_VERSION"));
    }

    #[tokio::test]
    async fn eco_assincrono() {
        assert_eq!(echo_after(5, "oi".into()).await, "oi");
    }
}
