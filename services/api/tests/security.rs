//! Phase 7 — security & hardening integration tests.
//!
//! These exercise the cross-cutting guarantees that are easy to regress and
//! costly to get wrong: workspace/project isolation under direct id
//! manipulation, that a forged or foreign JWT can't be used, rate limiting on
//! the API and the (more expensive) AI endpoints, opt-in no-PII telemetry, and
//! the webhook's fail-closed signature handling. They run against the full
//! router on an isolated database, same as the rest of the suite.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use forge_api::config::RateLimitConfig;
use serde_json::json;

// --- Helpers ---------------------------------------------------------------

async fn make_workspace(app: &TestApp, token: &str, name: &str) -> String {
    let (status, ws) = app
        .call(
            "POST",
            "/workspaces",
            Some(token),
            Some(json!({ "name": name })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ws}");
    ws["id"].as_str().unwrap().to_string()
}

async fn make_project(app: &TestApp, token: &str, wid: &str, name: &str) -> String {
    let (status, p) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects"),
            Some(token),
            Some(json!({ "name": name })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{p}");
    p["id"].as_str().unwrap().to_string()
}

async fn make_issue(app: &TestApp, token: &str, wid: &str, pid: &str, title: &str) -> String {
    let (status, i) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/issues"),
            Some(token),
            Some(json!({ "title": title })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{i}");
    i["id"].as_str().unwrap().to_string()
}

// --- Cross-workspace / cross-project isolation -----------------------------

/// A user holding a *valid* token for their own workspace must not be able to
/// reach another workspace's data by substituting real ids into the path. This
/// is the core multi-tenant guarantee.
#[tokio::test]
async fn no_cross_workspace_data_access_with_valid_token() {
    let app = TestApp::spawn().await;
    let (alice, _) = app.register("alice@example.com", "supersecret").await;
    let (mallory, _) = app.register("mallory@example.com", "supersecret").await;

    // Alice owns a private workspace/project/issue.
    let a_ws = make_workspace(&app, &alice, "Alice Co").await;
    let a_pj = make_project(&app, &alice, &a_ws, "Secret").await;
    let a_issue = make_issue(&app, &alice, &a_ws, &a_pj, "Confidential").await;

    // Mallory has her own workspace (so she's a legitimate, authenticated user)
    // and knows/guesses Alice's ids. Every cross-tenant path is refused.
    let _m_ws = make_workspace(&app, &mallory, "Mallory Co").await;

    for (method, path, body) in [
        ("GET", format!("/workspaces/{a_ws}"), None),
        ("GET", format!("/workspaces/{a_ws}/projects"), None),
        (
            "GET",
            format!("/workspaces/{a_ws}/projects/{a_pj}/issues"),
            None,
        ),
        (
            "GET",
            format!("/workspaces/{a_ws}/projects/{a_pj}/issues/{a_issue}"),
            None,
        ),
        (
            "PATCH",
            format!("/workspaces/{a_ws}/projects/{a_pj}/issues/{a_issue}"),
            Some(json!({ "title": "hijacked" })),
        ),
        (
            "DELETE",
            format!("/workspaces/{a_ws}/projects/{a_pj}/issues/{a_issue}"),
            None,
        ),
        (
            "POST",
            format!("/workspaces/{a_ws}/projects/{a_pj}/ai/risk"),
            Some(json!({})),
        ),
    ] {
        let (status, _) = app.call(method, &path, Some(&mallory), body).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "{method} {path} should be forbidden for a non-member"
        );
    }

    // And the issue is untouched.
    let (status, issue) = app
        .call(
            "GET",
            &format!("/workspaces/{a_ws}/projects/{a_pj}/issues/{a_issue}"),
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(issue["title"], "Confidential");
}

/// An issue in project A must not be addressable through a *different* project B
/// in the same workspace — the project id in the path is authoritative.
#[tokio::test]
async fn issue_is_scoped_to_its_project() {
    let app = TestApp::spawn().await;
    let (owner, _) = app.register("owner@example.com", "supersecret").await;
    let ws = make_workspace(&app, &owner, "Acme").await;
    let pj_a = make_project(&app, &owner, &ws, "A").await;
    let pj_b = make_project(&app, &owner, &ws, "B").await;
    let issue_a = make_issue(&app, &owner, &ws, &pj_a, "Belongs to A").await;

    // Reaching A's issue via project B's path is a 404, even as the owner.
    let (status, _) = app
        .call(
            "GET",
            &format!("/workspaces/{ws}/projects/{pj_b}/issues/{issue_a}"),
            Some(&owner),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Via its real project it's fine.
    let (status, _) = app
        .call(
            "GET",
            &format!("/workspaces/{ws}/projects/{pj_a}/issues/{issue_a}"),
            Some(&owner),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

// --- JWT / auth bypass -----------------------------------------------------

/// A token signed with a different secret (i.e. forged, or minted by another
/// deployment) is rejected — the server trusts only its own signature.
#[tokio::test]
async fn forged_jwt_is_rejected() {
    let app = TestApp::spawn().await;
    let (_real, user_id) = app.register("real@example.com", "supersecret").await;

    // A structurally valid token for a real user id, signed with the wrong key.
    let forged = forge_api::auth::jwt::issue(user_id, "not-the-server-secret", 3600).unwrap();
    let (status, _) = app.call("GET", "/auth/me", Some(&forged), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Assorted malformed Authorization values are all 401, never 500.
    for bad in ["", "Bearer ", "Bearer not.a.jwt", "Basic abc", "garbage"] {
        let (status, _) = app.call("GET", "/auth/me", Some(bad), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{bad:?}");
    }
}

/// An expired-but-otherwise-valid token (signed by *us*) is still rejected.
#[tokio::test]
async fn expired_jwt_is_rejected() {
    let app = TestApp::spawn().await;
    let (_t, user_id) = app.register("u@example.com", "supersecret").await;
    // Same secret the harness configures, but issued in the past.
    let expired = forge_api::auth::jwt::issue(user_id, "integration-test-secret", -3600).unwrap();
    let (status, _) = app.call("GET", "/auth/me", Some(&expired), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// --- Rate limiting ---------------------------------------------------------

/// The general budget returns 429 + Retry-After once exceeded, per caller.
#[tokio::test]
async fn general_rate_limit_returns_429_with_retry_after() {
    let app = TestApp::spawn_with(|c| {
        c.rate_limit = RateLimitConfig {
            enabled: true,
            window_secs: 60,
            general_per_window: 5,
            ai_per_window: 100,
        };
    })
    .await;
    let (token, _) = app.register("u@example.com", "supersecret").await;

    // The register call above already counts against the token's bucket once
    // a token exists; drive unauthenticated /health by the same caller key.
    let mut saw_429 = false;
    let mut retry_after = None;
    for _ in 0..20 {
        let (status, headers, _) = app.call_headers("GET", "/health", Some(&token), None).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            saw_429 = true;
            retry_after = headers
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            break;
        }
    }
    assert!(
        saw_429,
        "expected the limiter to kick in within 20 requests"
    );
    assert!(
        retry_after.is_some(),
        "a 429 must carry a Retry-After header"
    );
}

/// The AI endpoints carry a *stricter* budget than the general API.
#[tokio::test]
async fn ai_endpoints_have_a_tighter_limit() {
    let app = TestApp::spawn_with(|c| {
        c.rate_limit = RateLimitConfig {
            enabled: true,
            window_secs: 60,
            general_per_window: 1000,
            ai_per_window: 2,
        };
    })
    .await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let ws = make_workspace(&app, &token, "Acme").await;
    let pj = make_project(&app, &token, &ws, "Web").await;

    let path = format!("/workspaces/{ws}/projects/{pj}/ai/risk");
    let mut statuses = Vec::new();
    for _ in 0..4 {
        let (status, _) = app.call("POST", &path, Some(&token), Some(json!({}))).await;
        statuses.push(status);
    }
    // Two allowed, then throttled — well under the generous general budget.
    assert_eq!(statuses[0], StatusCode::OK, "{statuses:?}");
    assert_eq!(statuses[1], StatusCode::OK, "{statuses:?}");
    assert_eq!(
        statuses[3],
        StatusCode::TOO_MANY_REQUESTS,
        "AI calls should be throttled quickly: {statuses:?}"
    );
}

/// Different callers have independent buckets — one abuser can't throttle others.
#[tokio::test]
async fn rate_limit_is_per_caller() {
    let app = TestApp::spawn_with(|c| {
        c.rate_limit = RateLimitConfig {
            enabled: true,
            window_secs: 60,
            general_per_window: 3,
            ai_per_window: 100,
        };
    })
    .await;
    let (alice, _) = app.register("alice@example.com", "supersecret").await;
    let (bob, _) = app.register("bob@example.com", "supersecret").await;

    // Exhaust Alice's bucket.
    let mut alice_throttled = false;
    for _ in 0..20 {
        let (status, _) = app.call("GET", "/health", Some(&alice), None).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            alice_throttled = true;
            break;
        }
    }
    assert!(alice_throttled);

    // Bob, a different token, still gets through.
    let (status, _) = app.call("GET", "/health", Some(&bob), None).await;
    assert_eq!(status, StatusCode::OK, "Bob must not inherit Alice's limit");
}

// --- Telemetry -------------------------------------------------------------

/// `/metrics` is opt-in and exposes only aggregate, label-free counters.
#[tokio::test]
async fn metrics_endpoint_exposes_aggregate_counters() {
    let app = TestApp::spawn().await; // telemetry on by default in the harness
                                      // Generate some signal: a successful request and a failed authentication.
    app.register("u@example.com", "supersecret").await;
    let (status, _) = app.call("GET", "/auth/me", Some("garbage"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, text) = app.call_text("GET", "/metrics", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text.contains("forge_requests_total"));
    assert!(text.contains("forge_auth_failures_total"));
    // No per-user/workspace labels (would look like `metric{...}`).
    assert!(
        !text.contains('{'),
        "metrics must not carry PII labels: {text}"
    );
}

/// With telemetry disabled the route is hidden (404), so exposure is deliberate.
#[tokio::test]
async fn metrics_endpoint_hidden_when_disabled() {
    let app = TestApp::spawn_with(|c| c.telemetry_enabled = false).await;
    let (status, _) = app.call("GET", "/metrics", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Every response is correlated with an `x-request-id` for structured logging.
#[tokio::test]
async fn responses_carry_a_request_id() {
    let app = TestApp::spawn().await;
    let (status, headers, _) = app.call_headers("GET", "/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers.get("x-request-id").is_some(),
        "responses should carry a correlation id"
    );
}

// --- Webhook fail-closed ---------------------------------------------------

/// A delivery for an unlinked repo is a 404 (no link, no secret to verify
/// against) — the server never processes it.
#[tokio::test]
async fn webhook_for_unknown_repo_is_rejected() {
    let app = TestApp::spawn().await;
    let payload = json!({ "repository": { "full_name": "ghost/repo" } }).to_string();
    let (status, _) = app
        .call_raw(
            "POST",
            "/github/webhook",
            &[("x-github-event", "ping"), ("x-github-delivery", "d1")],
            payload.into_bytes(),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A delivery to a *linked* repo with no/blank signature fails closed (401).
#[tokio::test]
async fn webhook_without_signature_is_rejected() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("owner@example.com", "supersecret").await;
    let ws = make_workspace(&app, &token, "Acme").await;
    let pj = make_project(&app, &token, &ws, "Web").await;

    // Link a repo so the handler finds a secret to verify against.
    let (status, link) = app
        .call(
            "PUT",
            &format!("/workspaces/{ws}/projects/{pj}/github"),
            Some(&token),
            Some(json!({ "repo_full_name": "acme/web" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{link}");
    assert!(link["webhook_secret"].is_string(), "secret revealed once");

    // Same repo, but the delivery is unsigned → unauthorized, no side effects.
    let payload = json!({
        "action": "opened",
        "number": 1,
        "pull_request": { "title": "forge-1 fix", "merged": false, "head": { "ref": "x" } },
        "repository": { "full_name": "acme/web" }
    })
    .to_string();
    let (status, _) = app
        .call_raw(
            "POST",
            "/github/webhook",
            &[
                ("x-github-event", "pull_request"),
                ("x-github-delivery", "d2"),
            ],
            payload.into_bytes(),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
