//! `omapasswd-server`: servidor de sincronização e comandos de administração.

use std::process::ExitCode;

use omapasswd_server::error::chain;
use omapasswd_server::{AppState, db, router};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("serve") => serve().await,
        Some("migrate") => match connect().await {
            Ok(_) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Some("admin") if args.get(1).map(String::as_str) == Some("identity") => identity_command(&args[2..]).await,
        Some("admin") => {
            let pool = match connect().await {
                Ok(p) => p,
                Err(code) => return code,
            };
            let public_url = std::env::var("PUBLIC_URL").ok();
            match omapasswd_server::admin::run(&pool, &args[1..], public_url.as_deref()).await {
                Ok(out) => {
                    print!("{out}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some(other) => {
            eprintln!("comando desconhecido: {other}\nuso: omapasswd-server [serve|migrate|admin …]");
            ExitCode::FAILURE
        }
    }
}

fn identity_path() -> std::path::PathBuf {
    std::env::var("IDENTITY_PATH").map(Into::into).unwrap_or_else(|_| {
        if std::path::Path::new("/data").is_dir() { "/data/identity.key".into() } else { "identity.key".into() }
    })
}

/// `admin identity show|rotate`: opera no arquivo de chave, sem banco.
async fn identity_command(args: &[String]) -> ExitCode {
    let path = identity_path();
    let result = match args.first().map(String::as_str) {
        Some("check") => {
            let (code, out) = omapasswd_server::identity::check(
                std::env::var("PUBLIC_URL").ok().as_deref(),
                std::env::var("ATTEST_TLS_ADDR").ok().as_deref(),
            )
            .await;
            print!("{out}");
            return ExitCode::from(code);
        }
        Some("show") => omapasswd_server::identity::load_or_create(&path)
            .map(|(id, _)| omapasswd_core::crypto::server_identity::display_fingerprint(&id.public_key())),
        Some("rotate") => omapasswd_server::identity::rotate(&path)
            .map(|fp| format!("{fp}\nNova chave em uso em até 10 minutos (ou reinicie o servidor).")),
        _ => {
            eprintln!("uso: omapasswd-server admin identity [show|rotate|check]");
            return ExitCode::FAILURE;
        }
    };
    match result {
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

async fn connect() -> Result<deadpool_postgres::Pool, ExitCode> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("defina DATABASE_URL (postgres://usuário:senha@host/banco)");
        return Err(ExitCode::FAILURE);
    };
    let pool = db::pool(&url, 16).map_err(|e| {
        eprintln!("{}", chain(&e));
        ExitCode::FAILURE
    })?;
    db::migrate(&pool).await.map_err(|e| {
        eprintln!("{}", chain(&e));
        ExitCode::FAILURE
    })?;
    Ok(pool)
}

async fn serve() -> ExitCode {
    let pool = match connect().await {
        Ok(p) => p,
        Err(code) => return code,
    };
    let bind = std::env::var("BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
    let listener = match tokio::net::TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("não foi possível escutar em {bind}: {e}");
            return ExitCode::FAILURE;
        }
    };
    tracing::info!(%bind, "omapasswd-server ouvindo");
    let mut state = AppState::new(pool);
    let path = identity_path();
    match omapasswd_server::identity::load_or_create(&path) {
        Ok((id, rotations)) => {
            state.identity = omapasswd_server::identity::Identity::new(id, rotations, Some(path.clone()));
            tracing::info!(fingerprint = %state.identity.fingerprint(), "identidade do servidor");
        }
        Err(e) => {
            eprintln!("{e} ({})", path.display());
            return ExitCode::FAILURE;
        }
    }
    let public_host = match std::env::var("PUBLIC_URL") {
        Ok(url) => match omapasswd_server::identity::public_host(&url) {
            Ok(h) => Some(h),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        },
        Err(_) => None,
    };
    match (std::env::var("ATTEST_TLS_ADDR"), &public_host) {
        (Ok(addr), Some(host)) => {
            omapasswd_server::identity::spawn_attestor(state.identity.clone(), addr, host.clone());
        }
        _ => tracing::warn!(
            "ATTEST_TLS_ADDR ou PUBLIC_URL ausente: os clientes não conseguirão verificar o certificado TLS"
        ),
    }
    // O host público é o RP ID do segundo fator (a origem sintética dos clientes).
    state.public_host = public_host;
    state.trusted_proxies =
        omapasswd_server::ratelimit::parse_trusted(&std::env::var("TRUSTED_PROXIES").unwrap_or_default());
    let limiter = state.limiter.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(600));
        loop {
            tick.tick().await;
            limiter.sweep(std::time::Duration::from_secs(3600));
        }
    });
    // Limpeza diária do log de itens (só antes do checkpoint mais recente).
    let prune_pool = state.pool.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(86_400));
        loop {
            tick.tick().await;
            match omapasswd_server::vaults::prune(&prune_pool, omapasswd_server::identity::now_ms(), Default::default())
                .await
            {
                Ok(n) => tracing::info!(removidas = n, "limpeza do log de itens"),
                Err(e) => tracing::error!(%e, "limpeza do log de itens falhou"),
            }
        }
    });
    let app = router(state);
    if let Err(e) = axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
