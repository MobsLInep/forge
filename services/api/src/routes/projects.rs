//! Project CRUD, nested under a workspace.
//!
//! Any workspace member may create, read, and update projects; deleting a
//! project (which cascades to its issues) is restricted to owners.

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::{membership, require_owner, AuthUser},
    error::{AppError, AppResult},
    models::Project,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/workspaces/:wid/projects", get(list).post(create))
        .route(
            "/workspaces/:wid/projects/:pid",
            get(get_one).patch(update).delete(delete),
        )
}

#[derive(Deserialize, Validate)]
struct CreateProject {
    #[validate(length(min = 1, max = 100, message = "must be 1–100 characters"))]
    name: String,
    #[validate(length(max = 2000))]
    description: Option<String>,
}

#[derive(Deserialize, Validate)]
struct UpdateProject {
    #[validate(length(min = 1, max = 100, message = "must be 1–100 characters"))]
    name: Option<String>,
    #[validate(length(max = 2000))]
    description: Option<String>,
}

/// Fetch a project, confirming it lives in the given workspace.
pub(crate) async fn load_project(state: &AppState, wid: Uuid, pid: Uuid) -> AppResult<Project> {
    sqlx::query_as::<_, Project>(
        "SELECT id, workspace_id, name, description, created_by, created_at, updated_at
         FROM projects WHERE id = $1 AND workspace_id = $2",
    )
    .bind(pid)
    .bind(wid)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("project"))
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
) -> AppResult<Json<Vec<Project>>> {
    membership(&state.pool, wid, user.id()).await?;
    let rows = sqlx::query_as::<_, Project>(
        "SELECT id, workspace_id, name, description, created_by, created_at, updated_at
         FROM projects WHERE workspace_id = $1 ORDER BY created_at",
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
    Json(body): Json<CreateProject>,
) -> AppResult<Json<Project>> {
    body.validate()?;
    membership(&state.pool, wid, user.id()).await?;

    let project = sqlx::query_as::<_, Project>(
        "INSERT INTO projects (workspace_id, name, description, created_by)
         VALUES ($1, $2, $3, $4)
         RETURNING id, workspace_id, name, description, created_by, created_at, updated_at",
    )
    .bind(wid)
    .bind(body.name.trim())
    .bind(body.description.as_deref().map(str::trim))
    .bind(user.id())
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(project))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<Project>> {
    membership(&state.pool, wid, user.id()).await?;
    Ok(Json(load_project(&state, wid, pid).await?))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateProject>,
) -> AppResult<Json<Project>> {
    body.validate()?;
    membership(&state.pool, wid, user.id()).await?;
    load_project(&state, wid, pid).await?; // 404 if not in this workspace

    let project = sqlx::query_as::<_, Project>(
        "UPDATE projects SET
            name = COALESCE($1, name),
            description = CASE WHEN $2 THEN $3 ELSE description END
         WHERE id = $4 AND workspace_id = $5
         RETURNING id, workspace_id, name, description, created_by, created_at, updated_at",
    )
    .bind(body.name.as_deref().map(str::trim))
    .bind(body.description.is_some())
    .bind(body.description.as_deref().map(str::trim))
    .bind(pid)
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(project))
}

async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
) -> AppResult<axum::http::StatusCode> {
    require_owner(&state.pool, wid, user.id()).await?;
    let deleted = sqlx::query("DELETE FROM projects WHERE id = $1 AND workspace_id = $2")
        .bind(pid)
        .bind(wid)
        .execute(&state.pool)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("project"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
