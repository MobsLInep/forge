//! Unified API error type. Every handler returns `Result<T, AppError>`, and
//! `AppError` knows how to render itself as a JSON HTTP response with a stable
//! shape: `{ "error": { "code": "...", "message": "..." } }`.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),
    #[error("invalid email or password")]
    InvalidCredentials,
    #[error("authentication required")]
    Unauthorized,
    #[error("you do not have permission to do that")]
    Forbidden,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0}")]
    Conflict(String),
    /// The caller exceeded a rate limit. Carries the number of seconds the
    /// client should wait before retrying (surfaced as a `Retry-After` header).
    #[error("rate limit exceeded")]
    RateLimited { retry_after_secs: u64 },
    /// An upstream dependency (e.g. the Anthropic API) failed or returned
    /// something we can't use. Unlike [`AppError::Internal`], the message is
    /// safe to show the client (it never contains secrets or raw upstream
    /// payloads — just a stable explanation).
    #[error("{0}")]
    Upstream(String),
    /// Anything unexpected (DB failure, hashing failure, etc.). The detail is
    /// logged but never sent to the client.
    #[error("internal error")]
    Internal(anyhow::Error),
}

impl AppError {
    fn parts(&self) -> (StatusCode, &'static str, String) {
        match self {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, "bad_request", m.clone()),
            AppError::InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                "invalid_credentials",
                self.to_string(),
            ),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized", self.to_string()),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "forbidden", self.to_string()),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found", self.to_string()),
            AppError::Conflict(m) => (StatusCode::CONFLICT, "conflict", m.clone()),
            AppError::RateLimited { .. } => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "rate limit exceeded; slow down".to_string(),
            ),
            AppError::Upstream(m) => (StatusCode::BAD_GATEWAY, "upstream", m.clone()),
            AppError::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "internal error".to_string(),
            ),
        }
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Internal(err) = &self {
            tracing::error!(error = ?err, "internal error");
        }
        let retry_after = match &self {
            AppError::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
        let (status, code, message) = self.parts();
        let mut response = (
            status,
            Json(ErrorBody {
                error: ErrorDetail { code, message },
            }),
        )
            .into_response();
        if let Some(secs) = retry_after {
            if let Ok(value) = secs.to_string().parse() {
                response.headers_mut().insert("retry-after", value);
            }
        }
        response
    }
}

/// Map sqlx errors: a missing row is a 404; a unique-violation is a 409;
/// everything else is an opaque 500.
impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::RowNotFound => AppError::NotFound("resource"),
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                AppError::Conflict("that already exists".to_string())
            }
            other => AppError::Internal(other.into()),
        }
    }
}

impl From<anyhow::Error> for AppError {
    fn from(err: anyhow::Error) -> Self {
        AppError::Internal(err)
    }
}

impl From<validator::ValidationErrors> for AppError {
    fn from(err: validator::ValidationErrors) -> Self {
        AppError::BadRequest(flatten_validation(&err))
    }
}

/// Turn validator's nested error map into one human-readable sentence.
fn flatten_validation(errs: &validator::ValidationErrors) -> String {
    let mut msgs = Vec::new();
    for (field, kind) in errs.field_errors() {
        for e in kind {
            let detail = e
                .message
                .as_ref()
                .map(|m| m.to_string())
                .unwrap_or_else(|| format!("is invalid ({})", e.code));
            msgs.push(format!("{field} {detail}"));
        }
    }
    if msgs.is_empty() {
        "invalid input".to_string()
    } else {
        msgs.join("; ")
    }
}

pub type AppResult<T> = Result<T, AppError>;
