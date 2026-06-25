//! Integration tests for the Phase-5 GitHub integration, exercised through the
//! full router with the deterministic offline AI provider.
//!
//! These cover the contract that matters: a *signed* webhook drives the right
//! status transition, links an activity entry, is idempotent on redelivery, and
//! rejects a forged signature. The status-transition rules themselves are also
//! unit-tested (`github::classify_pr`); here we prove the whole path end-to-end.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

const REPO: &str = "octo/forge-demo";

/// Compute the `X-Hub-Signature-256` header GitHub would send for `body`.
fn sign(secret: &str, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

/// Workspace + project + one issue (which becomes `forge-1`). Returns
/// `(wid, pid, issue_id, issue_number)`.
async fn setup(app: &TestApp, token: &str) -> (String, String, String, i64) {
    let (status, ws) = app
        .call(
            "POST",
            "/workspaces",
            Some(token),
            Some(json!({ "name": "Acme" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ws}");
    let wid = ws["id"].as_str().unwrap().to_string();

    let (status, project) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects"),
            Some(token),
            Some(json!({ "name": "Web" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{project}");
    let pid = project["id"].as_str().unwrap().to_string();

    let (status, issue) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/issues"),
            Some(token),
            Some(json!({ "title": "Build the login page" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{issue}");
    // New issues start in the backlog and get a per-project number.
    assert_eq!(issue["status"], "backlog");
    let number = issue["number"].as_i64().expect("issue number");
    (wid, pid, issue["id"].as_str().unwrap().to_string(), number)
}

/// Link the project to a repo and return the webhook secret.
async fn link_repo(app: &TestApp, token: &str, wid: &str, pid: &str) -> String {
    let (status, link) = app
        .call(
            "PUT",
            &format!("/workspaces/{wid}/projects/{pid}/github"),
            Some(token),
            Some(json!({ "repo_full_name": REPO })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{link}");
    // The secret is revealed once, on link, to paste into GitHub.
    assert_eq!(link["repo_full_name"], REPO);
    assert!(link["webhook_url"]
        .as_str()
        .unwrap()
        .ends_with("/github/webhook"));
    link["webhook_secret"]
        .as_str()
        .expect("secret on create")
        .to_string()
}

/// POST a signed webhook delivery; returns `(status, body)`.
async fn deliver(
    app: &TestApp,
    secret: &str,
    event: &str,
    delivery: &str,
    payload: &Value,
) -> (StatusCode, Value) {
    let body = serde_json::to_vec(payload).unwrap();
    let signature = sign(secret, &body);
    app.call_raw(
        "POST",
        "/github/webhook",
        &[
            ("x-github-event", event),
            ("x-github-delivery", delivery),
            ("x-hub-signature-256", &signature),
            ("content-type", "application/json"),
        ],
        body,
    )
    .await
}

fn pr_merged_payload(number: i64, issue_number: i64) -> Value {
    json!({
        "action": "closed",
        "number": number,
        "pull_request": {
            "html_url": format!("https://github.com/{REPO}/pull/{number}"),
            "title": format!("Add login page (closes forge-{issue_number})"),
            "body": "Implements the login form and wires it to the auth endpoint.",
            "merged": true,
            "head": { "ref": format!("feature/forge-{issue_number}-login") },
            "additions": 120,
            "deletions": 8,
            "changed_files": 4,
            "user": { "login": "octodev" }
        },
        "repository": { "full_name": REPO }
    })
}

#[tokio::test]
async fn merged_pr_moves_issue_to_done_with_activity() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let (wid, pid, issue_id, number) = setup(&app, &token).await;
    let secret = link_repo(&app, &token, &wid, &pid).await;

    let payload = pr_merged_payload(42, number);
    let (status, body) = deliver(&app, &secret, "pull_request", "delivery-merge-1", &payload).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // The handler reports exactly the transition it applied.
    let actions = body["actions"].as_array().expect("actions");
    assert_eq!(actions.len(), 1, "{body}");
    assert_eq!(actions[0]["issue_number"], number);
    assert_eq!(actions[0]["from"], "backlog");
    assert_eq!(actions[0]["to"], "done");
    assert_eq!(actions[0]["event"], "merged");

    // The issue itself is now done.
    let (status, issue) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{issue_id}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(issue["status"], "done", "issue should be moved to done");

    // A linked activity entry records the merge, pointing at the PR…
    let (status, activity) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{issue_id}/activity"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let entries = activity.as_array().expect("activity array");
    let merged = entries
        .iter()
        .find(|e| e["kind"] == "github_pr_merged")
        .expect("a github_pr_merged activity entry");
    assert!(merged["url"].as_str().unwrap().contains("/pull/42"));
    assert_eq!(merged["actor"], "octodev");
    assert_eq!(merged["metadata"]["from"], "backlog");
    assert_eq!(merged["metadata"]["to"], "done");

    // …and a Claude-written "what changed" summary was appended (offline mock).
    let summary = entries
        .iter()
        .find(|e| e["kind"] == "github_pr_summary")
        .expect("a github_pr_summary activity entry");
    assert!(!summary["message"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn redelivery_is_idempotent() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let (wid, pid, issue_id, number) = setup(&app, &token).await;
    let secret = link_repo(&app, &token, &wid, &pid).await;

    let payload = pr_merged_payload(7, number);
    let (s1, _) = deliver(&app, &secret, "pull_request", "dup-delivery", &payload).await;
    assert_eq!(s1, StatusCode::OK);

    // GitHub retries the same delivery id; we must not double-apply or double-log.
    let (s2, body2) = deliver(&app, &secret, "pull_request", "dup-delivery", &payload).await;
    assert_eq!(s2, StatusCode::OK);
    assert!(body2["actions"].as_array().unwrap().is_empty());
    assert!(body2["detail"].as_str().unwrap().contains("duplicate"));

    // Exactly one merge entry survives across both deliveries.
    let (_, activity) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{issue_id}/activity"),
            Some(&token),
            None,
        )
        .await;
    let merges = activity
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "github_pr_merged")
        .count();
    assert_eq!(merges, 1, "redelivery must not double-log");
}

#[tokio::test]
async fn opened_pr_moves_issue_to_in_progress() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let (wid, pid, issue_id, number) = setup(&app, &token).await;
    let secret = link_repo(&app, &token, &wid, &pid).await;

    let payload = json!({
        "action": "opened",
        "number": 3,
        "pull_request": {
            "html_url": format!("https://github.com/{REPO}/pull/3"),
            "title": format!("WIP forge-{number}"),
            "body": "",
            "merged": false,
            "head": { "ref": "wip" },
            "user": { "login": "octodev" }
        },
        "repository": { "full_name": REPO }
    });
    let (status, body) = deliver(&app, &secret, "pull_request", "open-1", &payload).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["actions"][0]["to"], "in_progress");

    let (_, issue) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{issue_id}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(issue["status"], "in_progress");
}

#[tokio::test]
async fn invalid_signature_is_rejected() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let (wid, pid, _issue_id, number) = setup(&app, &token).await;
    let _secret = link_repo(&app, &token, &wid, &pid).await;

    let payload = pr_merged_payload(99, number);
    let body = serde_json::to_vec(&payload).unwrap();
    // Sign with the wrong secret → must be rejected before any side effects.
    let bad_sig = sign("not-the-real-secret", &body);
    let (status, _) = app
        .call_raw(
            "POST",
            "/github/webhook",
            &[
                ("x-github-event", "pull_request"),
                ("x-github-delivery", "forged-1"),
                ("x-hub-signature-256", &bad_sig),
                ("content-type", "application/json"),
            ],
            body,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unknown_issue_reference_is_ignored() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let (wid, pid, _issue_id, _number) = setup(&app, &token).await;
    let secret = link_repo(&app, &token, &wid, &pid).await;

    // forge-999 doesn't exist; the webhook succeeds but changes nothing.
    let payload = pr_merged_payload(5, 999);
    let (status, body) = deliver(&app, &secret, "pull_request", "ghost-1", &payload).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["actions"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn ping_event_is_acknowledged() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let (wid, pid, _issue_id, _number) = setup(&app, &token).await;
    let secret = link_repo(&app, &token, &wid, &pid).await;

    let payload =
        json!({ "zen": "Keep it logically awesome.", "repository": { "full_name": REPO } });
    let (status, body) = deliver(&app, &secret, "ping", "ping-1", &payload).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["detail"], "pong");
}
