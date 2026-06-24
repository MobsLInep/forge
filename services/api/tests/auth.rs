//! Integration tests for the authentication flows.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::json;

#[tokio::test]
async fn register_then_access_me() {
    let app = TestApp::spawn().await;
    let (token, id) = app.register("alice@example.com", "supersecret").await;

    let (status, body) = app.call("GET", "/auth/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"].as_str().unwrap(), id.to_string());
    assert_eq!(body["email"], "alice@example.com");
    // The public user view must never expose the password hash.
    assert!(body.get("password_hash").is_none());
}

#[tokio::test]
async fn register_normalizes_email_and_rejects_duplicates() {
    let app = TestApp::spawn().await;
    app.register("Bob@Example.com", "supersecret").await;

    // Same address, different case → conflict (emails are lowercased).
    let (status, body) = app
        .call(
            "POST",
            "/auth/register",
            None,
            Some(json!({ "email": "bob@example.com", "name": "Bob", "password": "supersecret" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[tokio::test]
async fn register_rejects_invalid_input() {
    let app = TestApp::spawn().await;

    let (status, _) = app
        .call(
            "POST",
            "/auth/register",
            None,
            Some(json!({ "email": "not-an-email", "name": "X", "password": "supersecret" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = app
        .call(
            "POST",
            "/auth/register",
            None,
            Some(json!({ "email": "x@example.com", "name": "X", "password": "short" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn login_succeeds_and_rejects_wrong_password() {
    let app = TestApp::spawn().await;
    app.register("carol@example.com", "supersecret").await;

    let (status, body) = app
        .call(
            "POST",
            "/auth/login",
            None,
            Some(json!({ "email": "carol@example.com", "password": "supersecret" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["token"].is_string());

    let (status, _) = app
        .call(
            "POST",
            "/auth/login",
            None,
            Some(json!({ "email": "carol@example.com", "password": "wrong" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn protected_route_requires_valid_token() {
    let app = TestApp::spawn().await;

    let (status, _) = app.call("GET", "/auth/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = app
        .call("GET", "/auth/me", Some("garbage.token.here"), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
