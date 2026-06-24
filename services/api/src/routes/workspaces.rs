//! Workspace CRUD and membership management.
//!
//! Permission model (v1): any member can read a workspace; only an **owner**
//! can rename/delete it or manage its members.

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::{membership, require_owner, AuthUser},
    error::{AppError, AppResult},
    models::{Workspace, WorkspaceRole},
    routes::slugify,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/workspaces", get(list).post(create))
        .route(
            "/workspaces/:wid",
            get(get_one).patch(update).delete(delete),
        )
        .route(
            "/workspaces/:wid/members",
            get(list_members).post(add_member),
        )
        .route(
            "/workspaces/:wid/members/:uid",
            axum::routing::patch(update_member).delete(remove_member),
        )
}

#[derive(Deserialize, Validate)]
struct CreateWorkspace {
    #[validate(length(min = 1, max = 100, message = "must be 1–100 characters"))]
    name: String,
    /// Optional explicit slug; derived from the name when omitted.
    #[validate(length(max = 100))]
    slug: Option<String>,
}

#[derive(Deserialize, Validate)]
struct UpdateWorkspace {
    #[validate(length(min = 1, max = 100, message = "must be 1–100 characters"))]
    name: Option<String>,
    #[validate(length(min = 1, max = 100))]
    slug: Option<String>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateWorkspace>,
) -> AppResult<Json<Workspace>> {
    body.validate()?;
    let name = body.name.trim().to_string();
    let slug = match body.slug {
        Some(s) => slugify(&s),
        None => slugify(&name),
    };
    if slug.is_empty() {
        return Err(AppError::BadRequest("slug cannot be empty".into()));
    }

    // Workspace + owner membership must be created together.
    let mut tx = state.pool.begin().await?;
    let ws = sqlx::query_as::<
        _,
        (
            Uuid,
            chrono::DateTime<chrono::Utc>,
            chrono::DateTime<chrono::Utc>,
        ),
    >(
        "INSERT INTO workspaces (name, slug, created_by) VALUES ($1, $2, $3)
         RETURNING id, created_at, updated_at",
    )
    .bind(&name)
    .bind(&slug)
    .bind(user.id())
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("a workspace with that slug already exists".into())
        }
        other => other.into(),
    })?;

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, 'owner')",
    )
    .bind(ws.0)
    .bind(user.id())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(Workspace {
        id: ws.0,
        name,
        slug,
        role: WorkspaceRole::Owner,
        created_by: user.id(),
        created_at: ws.1,
        updated_at: ws.2,
    }))
}

async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Workspace>>> {
    let rows = sqlx::query_as::<_, Workspace>(
        "SELECT w.id, w.name, w.slug, m.role, w.created_by, w.created_at, w.updated_at
         FROM workspaces w
         JOIN workspace_members m ON m.workspace_id = w.id
         WHERE m.user_id = $1
         ORDER BY w.created_at",
    )
    .bind(user.id())
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

/// Load a workspace together with `user`'s role, enforcing membership.
async fn load_for(state: &AppState, wid: Uuid, user_id: Uuid) -> AppResult<Workspace> {
    // Authorize first so non-members can't probe existence.
    membership(&state.pool, wid, user_id).await?;
    sqlx::query_as::<_, Workspace>(
        "SELECT w.id, w.name, w.slug, m.role, w.created_by, w.created_at, w.updated_at
         FROM workspaces w
         JOIN workspace_members m ON m.workspace_id = w.id
         WHERE w.id = $1 AND m.user_id = $2",
    )
    .bind(wid)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("workspace"))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
) -> AppResult<Json<Workspace>> {
    Ok(Json(load_for(&state, wid, user.id()).await?))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
    Json(body): Json<UpdateWorkspace>,
) -> AppResult<Json<Workspace>> {
    body.validate()?;
    require_owner(&state.pool, wid, user.id()).await?;

    if let Some(name) = body.name.as_ref() {
        sqlx::query("UPDATE workspaces SET name = $1 WHERE id = $2")
            .bind(name.trim())
            .bind(wid)
            .execute(&state.pool)
            .await?;
    }
    if let Some(slug) = body.slug.as_ref() {
        let slug = slugify(slug);
        if slug.is_empty() {
            return Err(AppError::BadRequest("slug cannot be empty".into()));
        }
        sqlx::query("UPDATE workspaces SET slug = $1 WHERE id = $2")
            .bind(&slug)
            .bind(wid)
            .execute(&state.pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(db) if db.is_unique_violation() => {
                    AppError::Conflict("a workspace with that slug already exists".into())
                }
                other => other.into(),
            })?;
    }

    Ok(Json(load_for(&state, wid, user.id()).await?))
}

async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
) -> AppResult<axum::http::StatusCode> {
    require_owner(&state.pool, wid, user.id()).await?;
    sqlx::query("DELETE FROM workspaces WHERE id = $1")
        .bind(wid)
        .execute(&state.pool)
        .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

// --- Members ---------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
struct Member {
    user_id: Uuid,
    email: String,
    name: String,
    avatar_url: Option<String>,
    role: WorkspaceRole,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Deserialize, Validate)]
struct AddMember {
    #[validate(email(message = "must be a valid email"))]
    email: String,
    role: Option<WorkspaceRole>,
}

#[derive(Deserialize)]
struct UpdateMember {
    role: WorkspaceRole,
}

async fn list_members(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
) -> AppResult<Json<Vec<Member>>> {
    membership(&state.pool, wid, user.id()).await?;
    let rows = sqlx::query_as::<_, Member>(
        "SELECT m.user_id, u.email, u.name, u.avatar_url, m.role, m.created_at
         FROM workspace_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = $1
         ORDER BY m.created_at",
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn add_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
    Json(body): Json<AddMember>,
) -> AppResult<Json<Member>> {
    body.validate()?;
    require_owner(&state.pool, wid, user.id()).await?;
    let email = body.email.trim().to_lowercase();
    let role = body.role.unwrap_or(WorkspaceRole::Member);

    let target_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(AppError::NotFound("user"))?;

    sqlx::query("INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, $3)")
        .bind(wid)
        .bind(target_id)
        .bind(role)
        .execute(&state.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                AppError::Conflict("user is already a member".into())
            }
            other => other.into(),
        })?;

    let member = sqlx::query_as::<_, Member>(
        "SELECT m.user_id, u.email, u.name, u.avatar_url, m.role, m.created_at
         FROM workspace_members m JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = $1 AND m.user_id = $2",
    )
    .bind(wid)
    .bind(target_id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(member))
}

async fn update_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, uid)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateMember>,
) -> AppResult<Json<Member>> {
    require_owner(&state.pool, wid, user.id()).await?;

    // Don't allow demoting the last remaining owner.
    if body.role == WorkspaceRole::Member {
        ensure_not_last_owner(&state, wid, uid).await?;
    }

    let updated = sqlx::query(
        "UPDATE workspace_members SET role = $1 WHERE workspace_id = $2 AND user_id = $3",
    )
    .bind(body.role)
    .bind(wid)
    .bind(uid)
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::NotFound("member"));
    }

    let member = sqlx::query_as::<_, Member>(
        "SELECT m.user_id, u.email, u.name, u.avatar_url, m.role, m.created_at
         FROM workspace_members m JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = $1 AND m.user_id = $2",
    )
    .bind(wid)
    .bind(uid)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(member))
}

async fn remove_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, uid)): Path<(Uuid, Uuid)>,
) -> AppResult<axum::http::StatusCode> {
    require_owner(&state.pool, wid, user.id()).await?;
    ensure_not_last_owner(&state, wid, uid).await?;

    let deleted =
        sqlx::query("DELETE FROM workspace_members WHERE workspace_id = $1 AND user_id = $2")
            .bind(wid)
            .bind(uid)
            .execute(&state.pool)
            .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("member"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// Reject an operation that would remove or demote the workspace's last owner,
/// which would leave it unmanageable.
async fn ensure_not_last_owner(state: &AppState, wid: Uuid, uid: Uuid) -> AppResult<()> {
    let target_is_owner: Option<WorkspaceRole> = sqlx::query_scalar(
        "SELECT role FROM workspace_members WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(wid)
    .bind(uid)
    .fetch_optional(&state.pool)
    .await?;

    if target_is_owner != Some(WorkspaceRole::Owner) {
        return Ok(());
    }
    let owner_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM workspace_members WHERE workspace_id = $1 AND role = 'owner'",
    )
    .bind(wid)
    .fetch_one(&state.pool)
    .await?;
    if owner_count <= 1 {
        return Err(AppError::BadRequest(
            "cannot remove or demote the last owner".into(),
        ));
    }
    Ok(())
}
