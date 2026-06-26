//! Authentication and workspace scoping.
//!
//! * [`AuthUser`] is an Axum extractor that authenticates every request from a
//!   `Authorization: Bearer <jwt>` header — it is the "auth middleware": any
//!   handler that takes an `AuthUser` argument is automatically protected, and
//!   requests without a valid token are rejected with 401 before the handler
//!   body runs.
//! * [`membership`] / [`require_owner`] scope a request to a workspace: they
//!   confirm the authenticated user belongs to the workspace (and, for
//!   owner-only actions, that they own it) and yield their role.

pub mod github;
pub mod jwt;
pub mod password;

use axum::{
    async_trait,
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{User, WorkspaceRole},
    state::AppState,
};

/// The authenticated caller. Extracting it verifies the bearer token and loads
/// the (still-existing) user from the database.
#[derive(Debug, Clone)]
pub struct AuthUser(pub User);

impl AuthUser {
    pub fn id(&self) -> Uuid {
        self.0.id
    }

    /// Verify the bearer token and load the (still-existing) user. Split out so
    /// the extractor can record an `auth_failures` telemetry tick on rejection.
    async fn authenticate(parts: &Parts, state: &AppState) -> Result<Self, AppError> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(AppError::Unauthorized)?;

        let token = header
            .strip_prefix("Bearer ")
            .or_else(|| header.strip_prefix("bearer "))
            .ok_or(AppError::Unauthorized)?
            .trim();

        let claims =
            jwt::verify(token, &state.config.jwt_secret).map_err(|_| AppError::Unauthorized)?;

        // Confirm the user still exists (token could outlive the account).
        let user = sqlx::query_as::<_, User>(
            "SELECT id, email, name, avatar_url, created_at FROM users WHERE id = $1",
        )
        .bind(claims.sub)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(AppError::Unauthorized)?;

        Ok(AuthUser(user))
    }
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match Self::authenticate(parts, state).await {
            Ok(user) => Ok(user),
            Err(err) => {
                // Count rejected authentications (no identifying detail recorded).
                if matches!(err, AppError::Unauthorized) {
                    state.telemetry.auth_failures.inc();
                }
                Err(err)
            }
        }
    }
}

/// Return the user's role in a workspace, or `Forbidden` if they are not a
/// member. We return `Forbidden` (not `NotFound`) for non-members so the API
/// never reveals whether a workspace id exists to people outside it.
pub async fn membership(
    pool: &PgPool,
    workspace_id: Uuid,
    user_id: Uuid,
) -> AppResult<WorkspaceRole> {
    sqlx::query_scalar::<_, WorkspaceRole>(
        "SELECT role FROM workspace_members WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(workspace_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::Forbidden)
}

/// Like [`membership`] but additionally requires the `owner` role.
pub async fn require_owner(pool: &PgPool, workspace_id: Uuid, user_id: Uuid) -> AppResult<()> {
    match membership(pool, workspace_id, user_id).await? {
        WorkspaceRole::Owner => Ok(()),
        WorkspaceRole::Member => Err(AppError::Forbidden),
    }
}
