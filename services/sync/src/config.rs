//! Runtime configuration for the sync server, read from the environment.
//!
//! Shares `DATABASE_URL` and `JWT_SECRET` with `forge-api` (see `.env.example`)
//! so the two services point at the same database and trust the same tokens.

use std::env;

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    /// Address the WebSocket server binds to (default `0.0.0.0:8081`).
    pub bind_addr: String,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url =
            env::var("DATABASE_URL").map_err(|_| anyhow::anyhow!("DATABASE_URL must be set"))?;
        let jwt_secret =
            env::var("JWT_SECRET").map_err(|_| anyhow::anyhow!("JWT_SECRET must be set"))?;
        let bind_addr = env::var("SYNC_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8081".to_string());
        Ok(Self {
            database_url,
            jwt_secret,
            bind_addr,
        })
    }
}
