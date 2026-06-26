//! In-process rate limiting.
//!
//! A fixed-window counter keyed by caller identity. It exists to blunt brute
//! force (login), scraping, and abuse of the comparatively expensive AI
//! endpoints — not to be a distributed quota system. Like the realtime layer
//! (see CLAUDE.md), state lives in one process's memory; the documented
//! scale-up path is a shared Redis counter, which `REDIS_URL` is already
//! provisioned for.
//!
//! **Identity, not raw secrets.** The bucket key is `t:<hash>` for an
//! authenticated caller (a truncated SHA-256 of the bearer token, never the
//! token itself) or `ip:<addr>` from the proxy's forwarding headers. The raw
//! token is never stored or logged, so the limiter can't leak credentials.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::{
    extract::{Request, State},
    http::HeaderMap,
    middleware::Next,
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};

use crate::{error::AppError, telemetry::Telemetry};
use std::sync::Arc;

/// A fixed-window rate limiter: at most `capacity` requests per `window` per key.
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Window>>,
    capacity: u32,
    window: Duration,
    enabled: bool,
}

struct Window {
    count: u32,
    resets_at: Instant,
}

impl RateLimiter {
    /// A limiter allowing `capacity` requests per `window_secs`.
    pub fn new(capacity: u32, window_secs: u64) -> Arc<Self> {
        Arc::new(Self {
            buckets: Mutex::new(HashMap::new()),
            capacity: capacity.max(1),
            window: Duration::from_secs(window_secs.max(1)),
            enabled: true,
        })
    }

    /// A pass-through limiter (used when rate limiting is disabled in config).
    pub fn disabled() -> Arc<Self> {
        Arc::new(Self {
            buckets: Mutex::new(HashMap::new()),
            capacity: u32::MAX,
            window: Duration::from_secs(1),
            enabled: false,
        })
    }

    /// Record one request for `key`. Returns `Err(retry_after_secs)` when the
    /// window is exhausted.
    fn check(&self, key: &str) -> Result<(), u64> {
        if !self.enabled {
            return Ok(());
        }
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap();

        // Opportunistic sweep so the map can't grow without bound under churn.
        if buckets.len() > 10_000 {
            buckets.retain(|_, w| w.resets_at > now);
        }

        let window = buckets.entry(key.to_string()).or_insert_with(|| Window {
            count: 0,
            resets_at: now + self.window,
        });
        if window.resets_at <= now {
            window.count = 0;
            window.resets_at = now + self.window;
        }
        if window.count >= self.capacity {
            let retry = window.resets_at.saturating_duration_since(now).as_secs() + 1;
            return Err(retry);
        }
        window.count += 1;
        Ok(())
    }
}

/// State carried by the rate-limit middleware.
#[derive(Clone)]
pub struct RateLimitState {
    pub limiter: Arc<RateLimiter>,
    pub telemetry: Arc<Telemetry>,
}

/// Axum middleware that rejects callers over their limit with `429` +
/// `Retry-After`, counting rejections in telemetry.
pub async fn enforce(
    State(state): State<RateLimitState>,
    request: Request,
    next: Next,
) -> Response {
    let key = client_key(request.headers());
    match state.limiter.check(&key) {
        Ok(()) => next.run(request).await,
        Err(retry_after_secs) => {
            state.telemetry.rate_limited.inc();
            AppError::RateLimited { retry_after_secs }.into_response()
        }
    }
}

/// Derive a stable bucket key from request headers without ever storing the raw
/// credential: an authenticated caller is keyed by a truncated hash of their
/// bearer token, otherwise by the proxy-forwarded client IP.
fn client_key(headers: &HeaderMap) -> String {
    if let Some(token) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|h| {
            h.strip_prefix("Bearer ")
                .or_else(|| h.strip_prefix("bearer "))
        })
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return format!("t:{}", short_hash(token));
    }
    if let Some(ip) = forwarded_ip(headers) {
        return format!("ip:{ip}");
    }
    "anon".to_string()
}

/// First hop of `X-Forwarded-For` (set by our nginx), else `X-Real-IP`.
fn forwarded_ip(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
}

/// 16-hex-char SHA-256 prefix — enough to separate callers, never reversible to
/// the token.
fn short_hash(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    hex::encode(&digest[..8])
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header::AUTHORIZATION;

    #[test]
    fn allows_up_to_capacity_then_blocks() {
        let rl = RateLimiter::new(3, 60);
        assert!(rl.check("k").is_ok());
        assert!(rl.check("k").is_ok());
        assert!(rl.check("k").is_ok());
        let err = rl.check("k").unwrap_err();
        assert!(err >= 1, "retry-after should be positive");
    }

    #[test]
    fn keys_are_independent() {
        let rl = RateLimiter::new(1, 60);
        assert!(rl.check("a").is_ok());
        assert!(rl.check("a").is_err());
        // A different key has its own fresh window.
        assert!(rl.check("b").is_ok());
    }

    #[test]
    fn disabled_never_blocks() {
        let rl = RateLimiter::disabled();
        for _ in 0..1000 {
            assert!(rl.check("k").is_ok());
        }
    }

    #[test]
    fn token_callers_keyed_by_hash_not_raw_token() {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, "Bearer super-secret-token".parse().unwrap());
        let key = client_key(&headers);
        assert!(key.starts_with("t:"));
        assert!(
            !key.contains("super-secret-token"),
            "raw token must never appear in the bucket key"
        );
    }

    #[test]
    fn falls_back_to_forwarded_ip_then_anon() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "203.0.113.7, 10.0.0.1".parse().unwrap());
        assert_eq!(client_key(&headers), "ip:203.0.113.7");
        assert_eq!(client_key(&HeaderMap::new()), "anon");
    }
}
