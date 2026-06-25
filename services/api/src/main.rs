//! forge REST API (Axum) — Phase 1 binary entrypoint.
//!
//! Reads configuration from the environment, connects to Postgres, applies
//! migrations, and serves the router built in the `forge_api` library crate.

use std::net::SocketAddr;

use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use forge_api::{app, config::Config, connect_pool, run_migrations, AppState};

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

    let state = AppState::new(pool, config);
    // Allow the browser-served web app (a different origin in dev: :5173, and
    // the desktop webview) to call the API and the realtime server.
    let app = app(state)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    tracing::info!("forge-api listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
