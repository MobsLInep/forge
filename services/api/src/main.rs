//! forge REST API (Axum).
//!
//! Phase 0: only an empty health endpoint. No business logic yet.

use std::net::SocketAddr;

use tower_http::trace::TraceLayer;

mod routes;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let app = routes::app().layer(TraceLayer::new_for_http());

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    tracing::info!("forge-api listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind forge-api address");
    axum::serve(listener, app)
        .await
        .expect("forge-api server error");
}
