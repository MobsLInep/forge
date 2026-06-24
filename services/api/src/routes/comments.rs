//! Comment CRUD on an issue.
//!
//! Any workspace member can read and post comments. Editing is restricted to
//! the comment's author; deletion is allowed for the author or a workspace
//! owner (light moderation).

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::{membership, AuthUser},
    error::{AppError, AppResult},
    models::{Comment, WorkspaceRole},
    routes::projects::load_project,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces/:wid/projects/:pid/issues/:iid/comments",
            get(list).post(create),
        )
        .route(
            "/workspaces/:wid/projects/:pid/issues/:iid/comments/:cid",
            axum::routing::patch(update).delete(delete),
        )
}

#[derive(Deserialize, Validate)]
struct CommentBody {
    #[validate(length(min = 1, max = 20000, message = "must be 1–20000 characters"))]
    body: String,
}

/// Confirm membership and that the workspace → project → issue chain is intact.
async fn authorize(
    state: &AppState,
    wid: Uuid,
    pid: Uuid,
    iid: Uuid,
    user_id: Uuid,
) -> AppResult<WorkspaceRole> {
    let role = membership(&state.pool, wid, user_id).await?;
    load_project(state, wid, pid).await?;
    let exists: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM issues WHERE id = $1 AND project_id = $2")
            .bind(iid)
            .bind(pid)
            .fetch_optional(&state.pool)
            .await?;
    exists.ok_or(AppError::NotFound("issue"))?;
    Ok(role)
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
) -> AppResult<Json<Vec<Comment>>> {
    authorize(&state, wid, pid, iid, user.id()).await?;
    let rows = sqlx::query_as::<_, Comment>(
        "SELECT id, issue_id, author_id, body, created_at, updated_at
         FROM comments WHERE issue_id = $1 ORDER BY created_at",
    )
    .bind(iid)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
    Json(body): Json<CommentBody>,
) -> AppResult<Json<Comment>> {
    body.validate()?;
    authorize(&state, wid, pid, iid, user.id()).await?;
    let comment = sqlx::query_as::<_, Comment>(
        "INSERT INTO comments (issue_id, author_id, body) VALUES ($1, $2, $3)
         RETURNING id, issue_id, author_id, body, created_at, updated_at",
    )
    .bind(iid)
    .bind(user.id())
    .bind(body.body.trim())
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(comment))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid, cid)): Path<(Uuid, Uuid, Uuid, Uuid)>,
    Json(body): Json<CommentBody>,
) -> AppResult<Json<Comment>> {
    body.validate()?;
    authorize(&state, wid, pid, iid, user.id()).await?;

    let author: Uuid =
        sqlx::query_scalar("SELECT author_id FROM comments WHERE id = $1 AND issue_id = $2")
            .bind(cid)
            .bind(iid)
            .fetch_optional(&state.pool)
            .await?
            .ok_or(AppError::NotFound("comment"))?;
    if author != user.id() {
        return Err(AppError::Forbidden); // only the author may edit
    }

    let comment = sqlx::query_as::<_, Comment>(
        "UPDATE comments SET body = $1 WHERE id = $2
         RETURNING id, issue_id, author_id, body, created_at, updated_at",
    )
    .bind(body.body.trim())
    .bind(cid)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(comment))
}

async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid, cid)): Path<(Uuid, Uuid, Uuid, Uuid)>,
) -> AppResult<axum::http::StatusCode> {
    let role = authorize(&state, wid, pid, iid, user.id()).await?;

    let author: Uuid =
        sqlx::query_scalar("SELECT author_id FROM comments WHERE id = $1 AND issue_id = $2")
            .bind(cid)
            .bind(iid)
            .fetch_optional(&state.pool)
            .await?
            .ok_or(AppError::NotFound("comment"))?;
    // Author can always delete their own; owners can moderate any.
    if author != user.id() && role != WorkspaceRole::Owner {
        return Err(AppError::Forbidden);
    }

    sqlx::query("DELETE FROM comments WHERE id = $1")
        .bind(cid)
        .execute(&state.pool)
        .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
