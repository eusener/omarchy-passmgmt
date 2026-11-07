//! `omapasswd`: gerenciador de senhas no terminal e daemon local.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd::paths;

#[derive(Parser)]
#[command(name = "omapasswd", version, about = "Gerenciador de senhas do Omarchy")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Roda o daemon local (normalmente iniciado pelo systemd).
    Daemon,
}

#[tokio::main]
async fn main() -> ExitCode {
    omapasswd_core::net::install_crypto_provider();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("OMAPASSWD_LOG").unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();
    match Cli::parse().command {
        Command::Daemon => {
            let failed = omapasswd::daemon::harden::harden_process();
            if !failed.is_empty() {
                tracing::error!(?failed, "não foi possível proteger a memória do daemon");
            }
            let socket = paths::daemon_socket();
            let listener = match server::systemd_listener() {
                Some(l) => l,
                None => match server::bind(&socket) {
                    Ok(l) => l,
                    Err(e) => {
                        eprintln!("não foi possível abrir {}: {e}", socket.display());
                        return ExitCode::FAILURE;
                    }
                },
            };
            tracing::info!(socket = %socket.display(), "daemon ouvindo");
            let daemon = Daemon::default();
            tokio::spawn(omapasswd::daemon::autolock::run_inactivity(
                daemon.clone(),
                std::time::Duration::from_secs(15),
            ));
            let omarchy = daemon.clone();
            tokio::spawn(async move {
                if !omapasswd::daemon::omarchy_lock::watch(omarchy).await {
                    tracing::warn!("Hyprland ausente: travar junto com a tela do Omarchy está inativo");
                }
            });
            let lan_daemon = daemon.clone();
            tokio::spawn(async move {
                if let Err(e) = omapasswd::daemon::lan::listen(lan_daemon.clone(), omapasswd_core::lan::PORT).await {
                    tracing::warn!(%e, "comparação na rede local sem escuta");
                    lan_daemon.session.lock().await.lan.last_error = Some(e.to_string());
                }
            });
            tokio::spawn(omapasswd::daemon::lan::discover(daemon.clone(), omapasswd_core::lan::PORT));
            let logind = daemon.clone();
            tokio::spawn(async move {
                if let Err(e) = omapasswd::daemon::autolock::watch_logind(logind).await {
                    tracing::warn!(%e, "logind indisponível: o cofre não travará ao suspender");
                }
            });
            server::serve(listener, daemon).await;
            ExitCode::SUCCESS
        }
    }
}
