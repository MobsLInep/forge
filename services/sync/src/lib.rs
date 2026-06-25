//! forge real-time sync server (Phase 3).
//!
//! A Rust + Axum WebSocket server speaking the Yjs / Hocuspocus-V2 protocol via
//! the `hocuspocus-rs` crate. It adds the two layers that crate intentionally
//! leaves to the application: **JWT auth at the WebSocket upgrade** (see
//! `auth.rs`) and **Postgres persistence with write-through to the relational
//! `issues` table** (see `db.rs` / `rooms.rs`).
//!
//! Split into a library + a thin `main.rs` so integration tests can build the
//! exact same router against a test database without binding the real port.

pub mod auth;
pub mod config;
pub mod db;
pub mod rooms;
pub mod ws;
pub mod ydoc;

use std::sync::Arc;

use anyhow::Context;
use axum::{routing::get, Json, Router};
use serde::Serialize;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use tower_http::cors::CorsLayer;

pub use config::Config;
pub use rooms::{Room, Rooms};

/// Shared state for every connection.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
    pub rooms: Arc<Rooms>,
}

/// Open a Postgres connection pool.
pub async fn connect_pool(database_url: &str) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
        .context("failed to connect to Postgres")
}

/// Apply migrations. The schema is owned by `forge-api`; the sync server runs
/// the same embedded set (idempotent — sqlx locks and version-checks) so it can
/// boot against a fresh database on its own.
pub async fn run_migrations(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::migrate!("../api/migrations")
        .run(pool)
        .await
        .context("failed to run migrations")?;
    Ok(())
}

/// Build the application router.
pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/sync", get(ws::sync_ws))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    service: &'static str,
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        service: "forge-sync",
    })
}
