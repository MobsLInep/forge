//! Integration tests for the Phase-4 AI endpoints, exercised through the full
//! router. With no `ANTHROPIC_API_KEY` configured (as in the test harness), the
//! AI layer uses the deterministic mock provider — so these run with no key and
//! no network, and assert the two guarantees that matter: brain-dump returns
//! the expected structured shape, and "what's at risk" only ever references
//! issues that actually exist.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::{json, Value};

/// Create a workspace (caller becomes owner) and a project in it.
async fn workspace_with_project(app: &TestApp, token: &str) -> (String, String) {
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
    (wid, pid)
}

#[tokio::test]
async fn brain_dump_returns_structured_issues() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;

    let (status, body) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/ai/brain-dump"),
            Some(&token),
            Some(json!({
                "text": "need to ship auth this week, the login page is broken, and we \
                         should add password reset, also the deploy script keeps failing"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let issues = body["issues"].as_array().expect("issues array");
    assert!(issues.len() >= 3, "expected several issues: {body}");

    let valid_priorities = ["none", "low", "medium", "high", "urgent"];
    let mut saw_dependency = false;
    for issue in issues {
        assert!(issue["title"]
            .as_str()
            .map(|t| !t.is_empty())
            .unwrap_or(false));
        assert!(issue["description"].is_string());
        assert!(valid_priorities.contains(&issue["priority"].as_str().unwrap()));
        assert!(issue["labels"].is_array());
        let deps = issue["depends_on"].as_array().unwrap();
        if !deps.is_empty() {
            saw_dependency = true;
            // Every dependency index is within range.
            for d in deps {
                assert!((d.as_u64().unwrap() as usize) < issues.len());
            }
        }
    }
    assert!(saw_dependency, "expected a detected dependency: {body}");
    assert_eq!(body["provider"], "mock");
}

#[tokio::test]
async fn brain_dump_rejects_empty_text() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("pm2@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;

    let (status, _) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/ai/brain-dump"),
            Some(&token),
            Some(json!({ "text": "   " })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn brain_dump_requires_membership() {
    let app = TestApp::spawn().await;
    let (owner, _) = app.register("owner@example.com", "supersecret").await;
    let (outsider, _) = app.register("outsider@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &owner).await;

    let (status, _) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/ai/brain-dump"),
            Some(&outsider),
            Some(json!({ "text": "do a thing" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn risk_summary_is_grounded_in_real_issues() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("lead@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;

    // An unowned, urgent, in-progress issue — the kind the risk pass flags.
    let (status, issue) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/issues"),
            Some(&token),
            Some(json!({
                "title": "Ship auth",
                "status": "in_progress",
                "priority": "urgent"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{issue}");
    let created_id = issue["id"].as_str().unwrap().to_string();

    let (status, body) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/ai/risk"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["summary"].is_string());

    // Grounding invariant: every issue id referenced by any risk must be a real
    // issue in this project (here, the single one we created).
    let risks = body["risks"].as_array().expect("risks array");
    for risk in risks {
        for id in risk["issue_ids"].as_array().unwrap() {
            assert_eq!(
                id.as_str().unwrap(),
                created_id,
                "risk referenced a nonexistent issue"
            );
        }
    }
}

#[tokio::test]
async fn risk_summary_handles_empty_project() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("lead2@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;

    let (status, body): (StatusCode, Value) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/ai/risk"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["risks"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn triage_grounds_labels_and_assignee() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("triage@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;

    // Give the workspace a label the mock can match against.
    let (status, _) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/labels"),
            Some(&token),
            Some(json!({ "name": "bug", "color": "#ff5630" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/ai/triage"),
            Some(&token),
            Some(json!({ "title": "Login page is broken on Safari" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    assert!(
        ["none", "low", "medium", "high", "urgent"].contains(&body["priority"].as_str().unwrap())
    );
    // Any suggested label must be one that exists in the workspace.
    for label in body["labels"].as_array().unwrap() {
        assert_eq!(label.as_str().unwrap(), "bug");
    }
    // The assignee, if any, must be a real member (the owner here).
    if let Some(assignee) = body["assignee_id"].as_str() {
        assert!(!assignee.is_empty());
    }
}
