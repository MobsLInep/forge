//! Shared application state handed to every handler.

use sqlx::PgPool;

use crate::config::Config;

/// Cheap to clone (the pool is an `Arc` internally), so it's used directly as
/// the Axum router state.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
}
