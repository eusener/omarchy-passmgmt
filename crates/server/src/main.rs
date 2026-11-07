//! `omapasswd-server`: servidor de sincronização e comandos de administração.

use std::process::ExitCode;

use omapasswd_server::{AppState, db, router};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("serve") => serve().await,
        Some("migrate") => match connect().await {
            Ok(_) => ExitCode::SUCCESS,
            Err(code) => code,
        },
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
            eprintln!(
                "comando desconhecido: {other}\nuso: omapasswd-server [serve|migrate|admin …]"
            );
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
        eprintln!("{e}");
        ExitCode::FAILURE
    })?;
    db::migrate(&pool).await.map_err(|e| {
        eprintln!("{e}");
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
    state.trusted_proxies = omapasswd_server::ratelimit::parse_trusted(
        &std::env::var("TRUSTED_PROXIES").unwrap_or_default(),
    );
    let limiter = state.limiter.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(600));
        loop {
            tick.tick().await;
            limiter.sweep(std::time::Duration::from_secs(3600));
        }
    });
    let app = router(state);
    if let Err(e) = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
