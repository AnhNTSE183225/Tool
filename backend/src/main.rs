#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod config;
mod error;
mod fsm;
mod repositories;
mod routes;
mod services;
mod state;

use crate::config::AppConfig;
use crate::repositories::init_pool;
use crate::state::AppState;
use tower_http::{
    compression::CompressionLayer,
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tracing_subscriber::{fmt, EnvFilter};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Preserve readable backtraces on panic
    std::panic::set_hook(Box::new(|info| {
        eprintln!("[PANIC] {info}");
    }));

    let cfg = AppConfig::load()?;
    init_tracing(&cfg);

    let db_path = cfg.db_path();
    let pool = init_pool(&db_path, cfg.database.max_connections).await?;
    tracing::info!(db = %db_path.to_string_lossy(), "SQLite WAL pool initialized");

    let state = AppState::new(pool, cfg.clone());
    let app = routes::all_routes(state)
        .layer(CompressionLayer::new())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(TraceLayer::new_for_http());

    let addr = format!("{}:{}", cfg.server.host, cfg.server.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(addr = %addr, "Tools Suite Rust backend listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

fn init_tracing(cfg: &AppConfig) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("{},tower_http=info", cfg.logging.level)));

    if cfg.logging.format.eq_ignore_ascii_case("json") {
        fmt().json().with_env_filter(filter).init();
    } else {
        fmt().with_env_filter(filter).init();
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("Shutdown signal received, draining connections...");
}
