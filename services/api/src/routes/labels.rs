//! Label CRUD, scoped to a workspace. Members manage labels; only owners may
//! delete them (deleting a label detaches it from every issue via cascade).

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
    models::Label,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/workspaces/:wid/labels", get(list).post(create))
        .route(
            "/workspaces/:wid/labels/:lid",
            axum::routing::patch(update).delete(delete),
        )
}

#[derive(Deserialize, Validate)]
struct CreateLabel {
    #[validate(length(min = 1, max = 50, message = "must be 1–50 characters"))]
    name: String,
    color: Option<String>,
}

#[derive(Deserialize, Validate)]
struct UpdateLabel {
    #[validate(length(min = 1, max = 50, message = "must be 1–50 characters"))]
    name: Option<String>,
    color: Option<String>,
}

/// Accept only `#rgb` or `#rrggbb` hex colors.
fn validate_color(color: &str) -> AppResult<()> {
    let ok = color.starts_with('#')
        && matches!(color.len(), 4 | 7)
        && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok {
        Ok(())
    } else {
        Err(AppError::BadRequest(
            "color must be a hex value like #6e7781".into(),
        ))
    }
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(wid): Path<Uuid>,
) -> AppResult<Json<Vec<Label>>> {
    membership(&state.pool, wid, user.id()).await?;
    let rows = sqlx::query_as::<_, Label>(
        "SELECT id, workspace_id, name, color, created_at FROM labels
         WHERE workspace_id = $1 ORDER BY name",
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
    Json(body): Json<CreateLabel>,
) -> AppResult<Json<Label>> {
    body.validate()?;
    membership(&state.pool, wid, user.id()).await?;
    if let Some(color) = body.color.as_deref() {
        validate_color(color)?;
    }

    let label = sqlx::query_as::<_, Label>(
        "INSERT INTO labels (workspace_id, name, color)
         VALUES ($1, $2, COALESCE($3, '#6e7781'))
         RETURNING id, workspace_id, name, color, created_at",
    )
    .bind(wid)
    .bind(body.name.trim())
    .bind(body.color.as_deref())
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("a label with that name already exists".into())
        }
        other => other.into(),
    })?;
    Ok(Json(label))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, lid)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateLabel>,
) -> AppResult<Json<Label>> {
    body.validate()?;
    membership(&state.pool, wid, user.id()).await?;
    if let Some(color) = body.color.as_deref() {
        validate_color(color)?;
    }

    let label = sqlx::query_as::<_, Label>(
        "UPDATE labels SET
            name = COALESCE($1, name),
            color = COALESCE($2, color)
         WHERE id = $3 AND workspace_id = $4
         RETURNING id, workspace_id, name, color, created_at",
    )
    .bind(body.name.as_deref().map(str::trim))
    .bind(body.color.as_deref())
    .bind(lid)
    .bind(wid)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("a label with that name already exists".into())
        }
        other => other.into(),
    })?
    .ok_or(AppError::NotFound("label"))?;
    Ok(Json(label))
}

async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, lid)): Path<(Uuid, Uuid)>,
) -> AppResult<axum::http::StatusCode> {
    require_owner(&state.pool, wid, user.id()).await?;
    let deleted = sqlx::query("DELETE FROM labels WHERE id = $1 AND workspace_id = $2")
        .bind(lid)
        .bind(wid)
        .execute(&state.pool)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("label"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
