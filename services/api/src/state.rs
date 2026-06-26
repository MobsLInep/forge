//! Shared application state handed to every handler.

use std::sync::Arc;

use sqlx::PgPool;

use crate::ai::AiEngine;
use crate::config::Config;
use crate::telemetry::Telemetry;

/// Cheap to clone (the pool is an `Arc` internally, the AI engine is wrapped in
/// one), so it's used directly as the Axum router state.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
    /// The AI assist layer (Phase 4). Selected from config: a real
    /// Anthropic-backed provider when a key is configured, otherwise a
    /// deterministic mock so the API runs offline. See [`crate::ai`].
    pub ai: Arc<AiEngine>,
    /// Aggregate, no-PII service counters (Phase 7). See [`crate::telemetry`].
    pub telemetry: Arc<Telemetry>,
}

impl AppState {
    /// Build state from a pool and config, selecting the AI provider from the
    /// Anthropic configuration (real when keyed, mock otherwise).
    pub fn new(pool: PgPool, config: Config) -> Self {
        let ai = Arc::new(AiEngine::from_config(&config));
        let telemetry = Arc::new(Telemetry::new(config.telemetry_enabled));
        Self {
            pool,
            config,
            ai,
            telemetry,
        }
    }
}
