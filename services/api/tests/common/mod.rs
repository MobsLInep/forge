//! Integration-test harness.
//!
//! Each call to [`TestApp::spawn`] creates a brand-new, uniquely-named Postgres
//! database, runs the real migrations against it, and builds the real router —
//! so tests exercise the full stack (routing, extractors, SQL) in isolation
//! from one another. Point the suite at a database with `TEST_DATABASE_URL`;
//! it defaults to the local docker-compose Postgres
//! (`postgres://forge:forge@localhost:5432/forge`).

use std::env;

use axum::{
    body::Body,
    http::{
        header::{AUTHORIZATION, CONTENT_TYPE},
        Request, StatusCode,
    },
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::Executor;
use tower::ServiceExt;
use uuid::Uuid;

use forge_api::{
    app,
    config::{Config, RateLimitConfig},
    connect_pool, run_migrations, AppState,
};

pub struct TestApp {
    router: Router,
}

impl TestApp {
    /// Create an isolated database + router for one test.
    pub async fn spawn() -> TestApp {
        Self::spawn_with(|_| {}).await
    }

    /// Like [`TestApp::spawn`] but lets a test tweak the [`Config`] before the
    /// router is built — used to exercise the rate-limit and telemetry toggles
    /// the default harness leaves off so the rest of the suite is unaffected.
    pub async fn spawn_with(customize: impl FnOnce(&mut Config)) -> TestApp {
        let base = env::var("TEST_DATABASE_URL")
            .unwrap_or_else(|_| "postgres://forge:forge@localhost:5432/forge".to_string());

        // Create a fresh database off the maintenance connection.
        let admin = connect_pool(&base).await.expect("connect to base db");
        let db_name = format!("forge_test_{}", Uuid::new_v4().simple());
        admin
            .execute(format!(r#"CREATE DATABASE "{db_name}""#).as_str())
            .await
            .expect("create test database");
        admin.close().await;

        let mut url = reqwest::Url::parse(&base).expect("valid TEST_DATABASE_URL");
        url.set_path(&db_name);
        let test_url = url.to_string();

        let pool = connect_pool(&test_url).await.expect("connect to test db");
        run_migrations(&pool).await.expect("run migrations");

        let mut config = Config {
            database_url: test_url,
            jwt_secret: "integration-test-secret".to_string(),
            jwt_ttl_secs: 3600,
            bind_addr: "127.0.0.1:0".to_string(),
            public_base_url: "http://localhost:8080".to_string(),
            github: None,
            // Force the deterministic mock provider: the suite asserts on its
            // grounded fixtures and must never touch the network or a real model.
            ai_offline: true,
            anthropic: None,
            // Default off so the rest of the suite (which fires many requests per
            // test under one token) isn't throttled; the rate-limit test opts in.
            rate_limit: RateLimitConfig {
                enabled: false,
                ..RateLimitConfig::default()
            },
            // On by default so the telemetry test can read `/metrics`.
            telemetry_enabled: true,
        };
        customize(&mut config);
        let state = AppState::new(pool, config);
        let router = app(state);
        TestApp { router }
    }

    /// Issue an HTTP request against the in-process router and decode the JSON
    /// response (or `Null` for an empty body).
    pub async fn call(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            builder = builder.header(AUTHORIZATION, format!("Bearer {t}"));
        }
        let request = match body {
            Some(b) => builder
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&b).unwrap()))
                .unwrap(),
            None => builder.body(Body::empty()).unwrap(),
        };

        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        (status, value)
    }

    /// Like [`TestApp::call`] but also returns the response headers, so tests
    /// can assert on `Retry-After`, `x-request-id`, etc. `allow(dead_code)`
    /// because not every test binary exercises headers.
    #[allow(dead_code)]
    pub async fn call_headers(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, axum::http::HeaderMap, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            builder = builder.header(AUTHORIZATION, format!("Bearer {t}"));
        }
        let request = match body {
            Some(b) => builder
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&b).unwrap()))
                .unwrap(),
            None => builder.body(Body::empty()).unwrap(),
        };
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        (status, headers, value)
    }

    /// Issue a request and return the body as raw text (for non-JSON responses
    /// like the Prometheus `/metrics` exposition).
    #[allow(dead_code)]
    pub async fn call_text(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
    ) -> (StatusCode, String) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            builder = builder.header(AUTHORIZATION, format!("Bearer {t}"));
        }
        let request = builder.body(Body::empty()).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Issue a request with arbitrary headers and a raw body — used to simulate
    /// GitHub webhook deliveries (custom `X-GitHub-*` headers, an HMAC signature,
    /// and no bearer token). `common` is compiled into every test binary, so this
    /// is `allow(dead_code)` for the suites that don't exercise webhooks.
    #[allow(dead_code)]
    pub async fn call_raw(
        &self,
        method: &str,
        uri: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        let request = builder.body(Body::from(body)).unwrap();

        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        (status, value)
    }

    /// Register a user and return `(token, user_id)`.
    pub async fn register(&self, email: &str, password: &str) -> (String, Uuid) {
        let (status, body) = self
            .call(
                "POST",
                "/auth/register",
                None,
                Some(json!({ "email": email, "name": email, "password": password })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register failed: {body}");
        let token = body["token"].as_str().unwrap().to_string();
        let id = Uuid::parse_str(body["user"]["id"].as_str().unwrap()).unwrap();
        (token, id)
    }
}
