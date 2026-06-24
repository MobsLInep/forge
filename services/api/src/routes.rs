//! HTTP routes for forge-api.

use axum::{routing::get, Json, Router};
use serde::Serialize;

/// Build the application router. Kept separate from `main` so it can be
/// exercised directly in tests without binding a socket.
pub fn app() -> Router {
    Router::new().route("/health", get(health))
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    service: &'static str,
}

/// Liveness probe. Phase 0 placeholder — always reports healthy.
async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        service: "forge-api",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_returns_ok() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], "ok");
        assert_eq!(json["service"], "forge-api");
    }
}
