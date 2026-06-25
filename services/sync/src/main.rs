//! forge real-time sync server — Phase 3 binary entrypoint.
//!
//! Reads configuration from the environment, connects to Postgres, applies
//! migrations, and serves the WebSocket router from the `forge_sync` library.
//! On shutdown it flushes every open room so live state is never lost.

use std::sync::Arc;

use forge_sync::{app, connect_pool, run_migrations, AppState, Config, Rooms};
use tower_http::trace::TraceLayer;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let config = Config::from_env()?;
    let pool = connect_pool(&config.database_url).await?;
    run_migrations(&pool).await?;
    tracing::info!("migrations applied");

    let rooms = Arc::new(Rooms::new());
    let state = AppState {
        pool,
        config: config.clone(),
        rooms: rooms.clone(),
    };

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!("forge-sync listening on ws://{}/sync", config.bind_addr);

    let router = app(state).layer(TraceLayer::new_for_http());
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal(rooms.clone()))
        .await?;

    // Belt-and-braces: flush again after the server stops accepting.
    rooms.force_persist_all().await;
    Ok(())
}

/// Wait for Ctrl-C, then persist every room before the process exits. We flush
/// on the signal itself (not after connections drain) because WebSocket clients
/// are long-lived and would otherwise hold graceful shutdown open.
async fn shutdown_signal(rooms: Arc<Rooms>) {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received — persisting all rooms");
    rooms.force_persist_all().await;
}
