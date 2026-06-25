//! Router assembly and small cross-cutting helpers.

mod auth;
mod comments;
mod issues;
mod labels;
// `pub(crate)` so the AI layer (`crate::ai`) can reuse `load_project` for its
// own workspace-scoped authorization.
pub(crate) mod projects;
mod workspaces;

use axum::{routing::get, Json, Router};
use serde::Serialize;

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
    Router::new()
        .route("/health", get(health))
        .merge(auth::routes())
        .merge(workspaces::routes())
        .merge(projects::routes())
        .merge(issues::routes())
        .merge(comments::routes())
        .merge(labels::routes())
        .merge(crate::ai::routes())
        .merge(crate::github::routes())
        .with_state(state)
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
