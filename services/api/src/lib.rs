//! forge REST API — Phase 1: data model, auth, and workspace-scoped CRUD.
//!
//! The crate is split into a library (everything here) and a thin `main.rs`
//! binary, so integration tests can build the exact same router against a test
//! database without binding a socket.

pub mod ai;
pub mod auth;
pub mod config;
pub mod error;
pub mod github;
pub mod models;
pub mod order;
pub mod rate_limit;
pub mod routes;
pub mod state;
pub mod telemetry;

use anyhow::Context;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

pub use state::AppState;

/// Open a connection pool to Postgres.
pub async fn connect_pool(database_url: &str) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
        .context("failed to connect to Postgres")
}

/// Apply all embedded migrations. The SQL files under `migrations/` are baked
/// into the binary at compile time, so deploys don't need the files on disk.
pub async fn run_migrations(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .context("failed to run migrations")
}

/// Build the application router with all routes wired to `state`.
pub fn app(state: AppState) -> axum::Router {
    routes::router(state)
}
