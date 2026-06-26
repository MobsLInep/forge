//! Runtime configuration, loaded from the environment (see `.env.example`).

use std::env;

/// Process configuration. Read once at startup and shared via `AppState`.
#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    /// Address the HTTP server binds to. Defaults to `127.0.0.1:8080` for local
    /// dev; set `API_BIND_ADDR=0.0.0.0:8080` in containers so the port is
    /// reachable from outside the container. Set via `API_BIND_ADDR`.
    pub bind_addr: String,
    /// How long an issued session token stays valid.
    pub jwt_ttl_secs: i64,
    /// Public origin the API is reachable at (no trailing slash), used to build
    /// the GitHub webhook URL shown when a project links a repo. Set via
    /// `FORGE_PUBLIC_URL`; defaults to the dev origin.
    pub public_base_url: String,
    pub github: Option<GithubOauth>,
    /// Force the AI layer to the deterministic mock provider, skipping the live
    /// free-provider chain entirely. Set via `FORGE_AI_OFFLINE`; always on in
    /// the integration suite so tests need no network. See `crate::ai`.
    pub ai_offline: bool,
    /// Optional Anthropic credentials. forge runs on free key-less providers by
    /// default (see `crate::ai::provider`); when this key *is* set, the Anthropic
    /// model is prepended to the fallback chain. The key never leaves the server.
    pub anthropic: Option<AnthropicConfig>,
    /// Rate-limiting policy (see `crate::rate_limit`).
    pub rate_limit: RateLimitConfig,
    /// Expose the Prometheus `/metrics` endpoint. Off by default (opt-in,
    /// no-PII). Set via `FORGE_TELEMETRY`.
    pub telemetry_enabled: bool,
}

/// Fixed-window rate-limit policy. A general budget guards the whole API; a
/// tighter one guards the comparatively expensive AI endpoints. Both are per
/// caller-identity, per `window_secs`.
#[derive(Clone)]
pub struct RateLimitConfig {
    pub enabled: bool,
    pub window_secs: u64,
    pub general_per_window: u32,
    pub ai_per_window: u32,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            window_secs: 60,
            general_per_window: 300,
            ai_per_window: 20,
        }
    }
}

/// Anthropic API access for AI-native assist. The key never leaves the server —
/// only the structured results of a call are returned to the client.
#[derive(Clone)]
pub struct AnthropicConfig {
    pub api_key: String,
    /// Model id. Defaults to the latest Opus (`claude-opus-4-8`).
    pub model: String,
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

        let ai_offline = env::var("FORGE_AI_OFFLINE")
            .ok()
            .map(|v| matches!(v.as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);

        let anthropic = env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|s| !s.is_empty())
            .map(|api_key| AnthropicConfig {
                api_key,
                model: env::var("ANTHROPIC_MODEL")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "claude-opus-4-8".to_string()),
            });

        let public_base_url = env::var("FORGE_PUBLIC_URL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "http://localhost:8080".to_string());

        let bind_addr = env::var("API_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());

        let parse_flag = |name: &str, default: bool| {
            env::var(name)
                .ok()
                .map(|v| matches!(v.as_str(), "1" | "true" | "yes" | "on"))
                .unwrap_or(default)
        };
        let parse_u32 = |name: &str, default: u32| {
            env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(default)
        };
        let defaults = RateLimitConfig::default();
        let rate_limit = RateLimitConfig {
            // Rate limiting is on by default; FORGE_RATE_LIMIT=0 disables it.
            enabled: parse_flag("FORGE_RATE_LIMIT", true),
            window_secs: defaults.window_secs,
            general_per_window: parse_u32("FORGE_RATE_LIMIT_RPM", defaults.general_per_window),
            ai_per_window: parse_u32("FORGE_AI_RATE_LIMIT_RPM", defaults.ai_per_window),
        };
        let telemetry_enabled = parse_flag("FORGE_TELEMETRY", false);

        Ok(Self {
            database_url,
            jwt_secret,
            jwt_ttl_secs: 60 * 60 * 24 * 7, // 7 days
            bind_addr,
            public_base_url,
            github,
            ai_offline,
            anthropic,
            rate_limit,
            telemetry_enabled,
        })
    }
}
