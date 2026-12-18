//! `omapasswd`: gerenciador de senhas no terminal e daemon local.

use std::process::ExitCode;

use clap::Parser;
use omapasswd::cli::{self, Cli, Command};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd::paths;

#[tokio::main]
async fn main() -> ExitCode {
    omapasswd_core::net::install_crypto_provider();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("OMAPASSWD_LOG").unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            // Ajuda e versão saem com 0; erros de uso, com 1 (não o 2 padrão do clap).
            let code = if e.use_stderr() { 1 } else { 0 };
            let _ = e.print();
            return ExitCode::from(code);
        }
    };
    match cli.command {
        Command::NativeHost { args } => omapasswd::native_host::run(&args).await,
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
            tokio::spawn(omapasswd::daemon::syncloop::run(daemon.clone(), omapasswd::daemon::syncloop::POLL));
            tokio::spawn(omapasswd::daemon::backups::run_weekly(daemon.clone(), std::time::Duration::from_secs(3600)));
            tokio::spawn(omapasswd::daemon::watchtower::run_weekly(
                daemon.clone(),
                std::time::Duration::from_secs(3600),
            ));
            tokio::spawn(omapasswd::daemon::lan::discover(daemon.clone(), omapasswd_core::lan::PORT));
            let logind = daemon.clone();
            tokio::spawn(async move {
                if let Err(e) = omapasswd::daemon::autolock::watch_logind(logind).await {
                    tracing::warn!(%e, "logind indisponível: o cofre não travará ao suspender");
                }
            });
            // Agente SSH: socket do systemd, ou criado aqui.
            match server::systemd_listener_at(1).map(Ok).unwrap_or_else(|| server::bind(&paths::ssh_agent_socket())) {
                Ok(agent) => {
                    tokio::spawn(omapasswd::daemon::ssh_agent::serve(agent, daemon.clone()));
                }
                Err(e) => tracing::warn!(%e, "agente SSH sem socket"),
            }
            server::serve(listener, daemon).await;
            ExitCode::SUCCESS
        }
        other => match cli::execute(other).await {
            Ok(0) => ExitCode::SUCCESS,
            Ok(code) => ExitCode::from(code.clamp(1, 255) as u8),
            Err(e) => {
                eprintln!("omapasswd: {}", e.0);
                ExitCode::FAILURE
            }
        },
    }
}
