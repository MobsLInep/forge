//! Integration tests for issue CRUD, ordering, and permission boundaries.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::{json, Value};

/// Create a workspace (caller becomes owner) and a project in it. Returns
/// `(workspace_id, project_id)`.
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
    assert_eq!(ws["role"], "owner");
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

async fn create_issue(app: &TestApp, token: &str, wid: &str, pid: &str, title: &str) -> Value {
    let (status, issue) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/issues"),
            Some(token),
            Some(json!({ "title": title })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "create issue failed: {issue}");
    issue
}

#[tokio::test]
async fn full_issue_lifecycle() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("owner@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;

    // Create.
    let issue = create_issue(&app, &token, &wid, &pid, "First issue").await;
    let iid = issue["id"].as_str().unwrap().to_string();
    assert_eq!(issue["status"], "backlog");
    assert_eq!(issue["priority"], "none");
    assert_eq!(issue["label_ids"].as_array().unwrap().len(), 0);

    // Read.
    let (status, got) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{iid}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["title"], "First issue");

    // Update status + priority + description.
    let (status, updated) = app
        .call(
            "PATCH",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{iid}"),
            Some(&token),
            Some(json!({ "status": "in_progress", "priority": "high", "description": "details" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["status"], "in_progress");
    assert_eq!(updated["priority"], "high");
    assert_eq!(updated["description"], "details");

    // Delete.
    let (status, _) = app
        .call(
            "DELETE",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{iid}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{iid}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn issues_keep_insertion_order_and_can_be_reordered() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("owner@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;

    let a = create_issue(&app, &token, &wid, &pid, "A").await;
    let b = create_issue(&app, &token, &wid, &pid, "B").await;
    let c = create_issue(&app, &token, &wid, &pid, "C").await;

    // Appended issues come back in creation order, with ascending order keys.
    let titles = list_titles(&app, &token, &wid, &pid).await;
    assert_eq!(titles, vec!["A", "B", "C"]);
    assert!(a["order_key"].as_str().unwrap() < b["order_key"].as_str().unwrap());
    assert!(b["order_key"].as_str().unwrap() < c["order_key"].as_str().unwrap());

    // Move C to the very front (no prev, next = A).
    let cid = c["id"].as_str().unwrap();
    let (status, moved) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{cid}/move"),
            Some(&token),
            Some(json!({ "prev_id": null, "next_id": a["id"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");

    let titles = list_titles(&app, &token, &wid, &pid).await;
    assert_eq!(titles, vec!["C", "A", "B"]);

    // Move A between B and (end): prev = B, next = none → A goes last.
    let aid = a["id"].as_str().unwrap();
    app.call(
        "POST",
        &format!("/workspaces/{wid}/projects/{pid}/issues/{aid}/move"),
        Some(&token),
        Some(json!({ "prev_id": b["id"], "next_id": null })),
    )
    .await;
    let titles = list_titles(&app, &token, &wid, &pid).await;
    assert_eq!(titles, vec!["C", "B", "A"]);
}

async fn list_titles(app: &TestApp, token: &str, wid: &str, pid: &str) -> Vec<String> {
    let (status, body) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body.as_array()
        .unwrap()
        .iter()
        .map(|i| i["title"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn labels_can_be_attached_and_workspace_isolation_is_enforced() {
    let app = TestApp::spawn().await;
    let (token, _) = app.register("owner@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &token).await;
    let issue = create_issue(&app, &token, &wid, &pid, "Tagged").await;
    let iid = issue["id"].as_str().unwrap();

    let (status, label) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/labels"),
            Some(&token),
            Some(json!({ "name": "bug", "color": "#ff0000" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{label}");
    let lid = label["id"].as_str().unwrap();

    let (status, tagged) = app
        .call(
            "PUT",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{iid}/labels"),
            Some(&token),
            Some(json!({ "label_ids": [lid] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tagged}");
    assert_eq!(tagged["label_ids"].as_array().unwrap(), &vec![json!(lid)]);

    // A random/foreign label id must be rejected as a bad request.
    let (status, _) = app
        .call(
            "PUT",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{iid}/labels"),
            Some(&token),
            Some(json!({ "label_ids": ["00000000-0000-0000-0000-000000000000"] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn non_members_are_blocked_and_members_are_scoped() {
    let app = TestApp::spawn().await;
    let (owner, _) = app.register("owner@example.com", "supersecret").await;
    let (outsider, _) = app.register("outsider@example.com", "supersecret").await;
    let (wid, pid) = workspace_with_project(&app, &owner).await;
    let issue = create_issue(&app, &owner, &wid, &pid, "Secret").await;
    let iid = issue["id"].as_str().unwrap();

    // Outsider cannot read the workspace, list issues, or read the issue.
    let (status, _) = app
        .call("GET", &format!("/workspaces/{wid}"), Some(&outsider), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues"),
            Some(&outsider),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Outsider cannot create an issue.
    let (status, _) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/projects/{pid}/issues"),
            Some(&outsider),
            Some(json!({ "title": "hijack" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Owner adds the outsider as a plain member.
    let (status, _) = app
        .call(
            "POST",
            &format!("/workspaces/{wid}/members"),
            Some(&owner),
            Some(json!({ "email": "outsider@example.com" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Now they can read the issue...
    let (status, _) = app
        .call(
            "GET",
            &format!("/workspaces/{wid}/projects/{pid}/issues/{iid}"),
            Some(&outsider),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // ...but a plain member cannot delete a project (owner-only).
    let (status, _) = app
        .call(
            "DELETE",
            &format!("/workspaces/{wid}/projects/{pid}"),
            Some(&outsider),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // ...nor rename the workspace (owner-only).
    let (status, _) = app
        .call(
            "PATCH",
            &format!("/workspaces/{wid}"),
            Some(&outsider),
            Some(json!({ "name": "Renamed" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
