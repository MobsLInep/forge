//! Router assembly and small cross-cutting helpers.

mod auth;
mod comments;
mod issues;
mod labels;
// `pub(crate)` so the AI layer (`crate::ai`) can reuse `load_project` for its
// own workspace-scoped authorization.
pub(crate) mod projects;
mod workspaces;

use axum::{
    extract::State,
    http::{header, HeaderValue, StatusCode},
    middleware::{from_fn, from_fn_with_state, Next},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::Serialize;
use tracing::Instrument;
use uuid::Uuid;

use crate::rate_limit::{enforce, RateLimitState, RateLimiter};
use crate::state::AppState;

/// Build the full application router.
///
/// Route groups:
/// * `/health`                          — liveness (public)
/// * `/auth/*`                          — register, login, GitHub OAuth, me
/// * `/workspaces`                      — workspace CRUD + membership
/// * `/workspaces/:wid/projects`        — project CRUD
/// * `.../projects/:pid/issues`         — issue CRUD + reordering + labels
/// * `.../issues/:iid/comments`         — comment CRUD
/// * `/workspaces/:wid/labels`          — label CRUD
/// * `.../projects/:pid/ai/*`           — AI assist (brain-dump, triage, risk)
/// * `.../projects/:pid/github`         — GitHub repo link config + activity
/// * `/github/webhook`                  — GitHub webhook (HMAC-signed, public)
pub fn router(state: AppState) -> Router {
    let rl = &state.config.rate_limit;
    let make_limiter = |per_window: u32| {
        if rl.enabled {
            RateLimiter::new(per_window, rl.window_secs)
        } else {
            RateLimiter::disabled()
        }
    };
    // A general budget for the whole API and a tighter one for the expensive AI
    // endpoints. Each is enforced per caller identity (see `crate::rate_limit`).
    let general = RateLimitState {
        limiter: make_limiter(rl.general_per_window),
        telemetry: state.telemetry.clone(),
    };
    let ai = RateLimitState {
        limiter: make_limiter(rl.ai_per_window),
        telemetry: state.telemetry.clone(),
    };

    // The AI sub-router carries its own stricter limiter *in addition to* the
    // general one applied below.
    let ai_routes = crate::ai::routes()
        .route_layer(from_fn_with_state(ai, enforce))
        .route_layer(from_fn_with_state(
            state.telemetry.clone(),
            count_ai_requests,
        ));

    Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics))
        .merge(auth::routes())
        .merge(workspaces::routes())
        .merge(projects::routes())
        .merge(issues::routes())
        .merge(comments::routes())
        .merge(labels::routes())
        .merge(ai_routes)
        .merge(crate::github::routes())
        // Outer-to-inner (last `.layer` is outermost): a request-id span wraps
        // everything, then request counting, then the general rate limit.
        .layer(from_fn_with_state(general, enforce))
        .layer(from_fn_with_state(state.telemetry.clone(), count_requests))
        .layer(from_fn(request_context))
        .with_state(state)
}

/// Structured per-request logging + correlation. Wraps each request in a span
/// carrying a `request_id`, method, and path, logs completion with status and
/// latency, and echoes the id back in the `x-request-id` response header. No
/// header values (which can carry credentials) are ever recorded.
async fn request_context(request: axum::extract::Request, next: Next) -> Response {
    let request_id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty() && s.len() <= 200)
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let span = tracing::info_span!("request", request_id = %request_id, %method, %path);

    async move {
        let start = std::time::Instant::now();
        let mut response = next.run(request).await;
        let latency_ms = start.elapsed().as_millis() as u64;
        let status = response.status().as_u16();
        tracing::info!(status, latency_ms, "request completed");
        if let Ok(value) = HeaderValue::from_str(&request_id) {
            response.headers_mut().insert("x-request-id", value);
        }
        response
    }
    .instrument(span)
    .await
}

/// Increment the global request counter for every handled request.
async fn count_requests(
    State(telemetry): State<std::sync::Arc<crate::telemetry::Telemetry>>,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    telemetry.requests_total.inc();
    next.run(request).await
}

/// Count calls into the AI endpoints (charged before the stricter AI limit).
async fn count_ai_requests(
    State(telemetry): State<std::sync::Arc<crate::telemetry::Telemetry>>,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    telemetry.ai_requests_total.inc();
    next.run(request).await
}

/// Prometheus metrics — opt-in. Returns `404` (route hidden) when telemetry is
/// disabled, so enabling it is a deliberate operator choice.
async fn metrics(State(state): State<AppState>) -> Response {
    if !state.telemetry.enabled {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
        state.telemetry.render_prometheus(),
    )
        .into_response()
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    service: &'static str,
}

/// Liveness probe.
async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        service: "forge-api",
    })
}

/// Turn an arbitrary string into a URL-safe slug: lowercase, runs of
/// non-alphanumerics collapsed to single hyphens, trimmed.
pub(crate) fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::slugify;

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Acme Corp"), "acme-corp");
        assert_eq!(slugify("  Hello, World!  "), "hello-world");
        assert_eq!(slugify("Already-Slug"), "already-slug");
    }
}
