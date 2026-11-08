//! `omapasswd-wifi-helper read|write`, executado pelo daemon via pkexec.
//! `read` imprime os perfis do iwd em JSON; `write` lê as redes em JSON na
//! entrada padrão e imprime o que foi gravado, o que já existia e o que foi
//! recusado. Erros vão para a saída de erro, com código 1.

use std::path::PathBuf;
use std::process::ExitCode;

use omapasswd_wifi_helper as helper;

fn dir() -> PathBuf {
    // Nos testes, o diretório pode ser trocado; no binário de release, nunca.
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("OMAPASSWD_IWD_DIR") {
        return PathBuf::from(d);
    }
    PathBuf::from(helper::IWD_DIR)
}

fn expect_root() -> bool {
    !cfg!(debug_assertions) || std::env::var_os("OMAPASSWD_IWD_DIR").is_none()
}

fn run() -> Result<String, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd == "read" => {
            let out = helper::read_all(&dir(), expect_root()).map_err(|e| e.to_string())?;
            Ok(serde_json::to_string(&out).expect("JSON"))
        }
        [cmd] if cmd == "write" => {
            let input = helper::read_input(std::io::stdin().lock())?;
            let out = helper::write_all(&dir(), input, expect_root()).map_err(|e| e.to_string())?;
            Ok(serde_json::to_string(&out).expect("JSON"))
        }
        _ => Err("uso: omapasswd-wifi-helper read|write".into()),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
