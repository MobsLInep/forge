//! Runtime configuration, loaded from the environment (see `.env.example`).

use std::env;

/// Process configuration. Read once at startup and shared via `AppState`.
#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    /// How long an issued session token stays valid.
    pub jwt_ttl_secs: i64,
    pub github: Option<GithubOauth>,
}

/// GitHub OAuth app credentials. Optional: when unset, the GitHub sign-in
/// endpoints return a clear "not configured" error instead of panicking, so the
/// API still runs for password-only development.
#[derive(Clone)]
pub struct GithubOauth {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_url: String,
}

impl Config {
    /// Build configuration from environment variables. Fails only if a strictly
    /// required value (`DATABASE_URL`, `JWT_SECRET`) is missing.
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url =
            env::var("DATABASE_URL").map_err(|_| anyhow::anyhow!("DATABASE_URL must be set"))?;
        let jwt_secret =
            env::var("JWT_SECRET").map_err(|_| anyhow::anyhow!("JWT_SECRET must be set"))?;

        let github = match (
            env::var("GITHUB_OAUTH_CLIENT_ID")
                .ok()
                .filter(|s| !s.is_empty()),
            env::var("GITHUB_OAUTH_CLIENT_SECRET")
                .ok()
                .filter(|s| !s.is_empty()),
        ) {
            (Some(client_id), Some(client_secret)) => Some(GithubOauth {
                client_id,
                client_secret,
                redirect_url: env::var("GITHUB_OAUTH_REDIRECT_URL")
                    .unwrap_or_else(|_| "http://localhost:8080/auth/github/callback".to_string()),
            }),
            _ => None,
        };

        Ok(Self {
            database_url,
            jwt_secret,
            jwt_ttl_secs: 60 * 60 * 24 * 7, // 7 days
            github,
        })
    }
}
