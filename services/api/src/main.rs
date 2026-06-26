//! forge REST API (Axum) — Phase 1 binary entrypoint.
//!
//! Reads configuration from the environment, connects to Postgres, applies
//! migrations, and serves the router built in the `forge_api` library crate.

use tower_http::cors::CorsLayer;

use forge_api::{app, config::Config, connect_pool, run_migrations, AppState};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Structured logging: every line carries the current request's span fields
    // (request_id, method, path — see `routes::request_context`). `RUST_LOG`
    // tunes verbosity; the default is `info`.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_target(false)
        .init();

    let config = Config::from_env()?;
    let bind_addr = config.bind_addr.clone();
    let pool = connect_pool(&config.database_url).await?;
    run_migrations(&pool).await?;
    tracing::info!("migrations applied");

    let state = AppState::new(pool, config);
    // Allow the browser-served web app (a different origin in dev: :5173, and
    // the desktop webview) to call the API and the realtime server.
    let app = app(state).layer(CorsLayer::permissive());

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!("forge-api listening on http://{bind_addr}");

    axum::serve(listener, app).await?;
    Ok(())
}
