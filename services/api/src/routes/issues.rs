//! Issue CRUD, reordering, and label attachment.
//!
//! Nested under `/workspaces/:wid/projects/:pid/issues`. All actions require
//! workspace membership. New issues are appended to the end of the project's
//! order; `POST .../move` repositions one issue by rewriting only its
//! `order_key` to a value between its new neighbours (see [`crate::order`]).

use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::{membership, AuthUser},
    error::{AppError, AppResult},
    models::{Issue, IssuePriority, IssueResponse, IssueStatus},
    order::key_between,
    routes::projects::load_project,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces/:wid/projects/:pid/issues",
            get(list).post(create),
        )
        .route(
            "/workspaces/:wid/projects/:pid/issues/:iid",
            get(get_one).patch(update).delete(delete),
        )
        .route(
            "/workspaces/:wid/projects/:pid/issues/:iid/move",
            axum::routing::post(move_issue),
        )
        .route(
            "/workspaces/:wid/projects/:pid/issues/:iid/labels",
            axum::routing::put(set_labels),
        )
}

const ISSUE_COLS: &str = "id, project_id, number, title, description, status, priority, \
     assignee_id, created_by, order_key, created_at, updated_at";

#[derive(Deserialize, Validate)]
struct CreateIssue {
    #[validate(length(min = 1, max = 300, message = "must be 1–300 characters"))]
    title: String,
    #[validate(length(max = 20000))]
    description: Option<String>,
    status: Option<IssueStatus>,
    priority: Option<IssuePriority>,
    assignee_id: Option<Uuid>,
    #[serde(default)]
    label_ids: Vec<Uuid>,
}

#[derive(Deserialize, Validate)]
struct UpdateIssue {
    #[validate(length(min = 1, max = 300, message = "must be 1–300 characters"))]
    title: Option<String>,
    #[validate(length(max = 20000))]
    description: Option<String>,
    status: Option<IssueStatus>,
    priority: Option<IssuePriority>,
    /// `Some(Some(id))` assigns, `Some(None)` unassigns, `None` leaves it.
    #[serde(default, deserialize_with = "double_option")]
    assignee_id: Option<Option<Uuid>>,
}

/// Distinguish "field absent" from "field present and null" for PATCH.
fn double_option<'de, D, T>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Ok(Some(Option::<T>::deserialize(de)?))
}

#[derive(Deserialize)]
struct ListFilter {
    status: Option<IssueStatus>,
    assignee_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct MoveIssue {
    /// Issue that should sit immediately before this one (None = move to head).
    prev_id: Option<Uuid>,
    /// Issue that should sit immediately after this one (None = move to tail).
    next_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct SetLabels {
    label_ids: Vec<Uuid>,
}

/// Authorize membership and confirm the project belongs to the workspace.
async fn authorize(state: &AppState, wid: Uuid, pid: Uuid, user_id: Uuid) -> AppResult<()> {
    membership(&state.pool, wid, user_id).await?;
    load_project(state, wid, pid).await?;
    Ok(())
}

/// Allocate the next per-project issue number. A single UPSERT that
/// self-initializes the counter and takes a row lock on conflict, so concurrent
/// creates in the same project never collide. Runs inside the create
/// transaction so the number and the issue row commit together.
async fn next_issue_number(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pid: Uuid,
) -> AppResult<i32> {
    Ok(sqlx::query_scalar::<_, i32>(
        "INSERT INTO project_issue_seq (project_id, last_number) VALUES ($1, 1)
         ON CONFLICT (project_id)
         DO UPDATE SET last_number = project_issue_seq.last_number + 1
         RETURNING last_number",
    )
    .bind(pid)
    .fetch_one(&mut **tx)
    .await?)
}

async fn fetch_issue(state: &AppState, pid: Uuid, iid: Uuid) -> AppResult<Issue> {
    sqlx::query_as::<_, Issue>(&format!(
        "SELECT {ISSUE_COLS} FROM issues WHERE id = $1 AND project_id = $2"
    ))
    .bind(iid)
    .bind(pid)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("issue"))
}

async fn label_ids_for(state: &AppState, issue_id: Uuid) -> AppResult<Vec<Uuid>> {
    Ok(
        sqlx::query_scalar::<_, Uuid>("SELECT label_id FROM issue_labels WHERE issue_id = $1")
            .bind(issue_id)
            .fetch_all(&state.pool)
            .await?,
    )
}

/// Ensure an assignee (when given) is a member of the workspace.
async fn validate_assignee(state: &AppState, wid: Uuid, assignee: Option<Uuid>) -> AppResult<()> {
    if let Some(uid) = assignee {
        membership(&state.pool, wid, uid).await.map_err(|_| {
            AppError::BadRequest("assignee is not a member of this workspace".into())
        })?;
    }
    Ok(())
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
    Query(filter): Query<ListFilter>,
) -> AppResult<Json<Vec<IssueResponse>>> {
    authorize(&state, wid, pid, user.id()).await?;

    let issues = sqlx::query_as::<_, Issue>(&format!(
        "SELECT {ISSUE_COLS} FROM issues
         WHERE project_id = $1
           AND ($2::issue_status IS NULL OR status = $2)
           AND ($3::uuid IS NULL OR assignee_id = $3)
         ORDER BY order_key"
    ))
    .bind(pid)
    .bind(filter.status)
    .bind(filter.assignee_id)
    .fetch_all(&state.pool)
    .await?;

    // One round-trip for all labels, then group by issue.
    let ids: Vec<Uuid> = issues.iter().map(|i| i.id).collect();
    let pairs = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT issue_id, label_id FROM issue_labels WHERE issue_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&state.pool)
    .await?;
    let mut by_issue: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (issue_id, label_id) in pairs {
        by_issue.entry(issue_id).or_default().push(label_id);
    }

    let out = issues
        .into_iter()
        .map(|i| {
            let labels = by_issue.remove(&i.id).unwrap_or_default();
            IssueResponse::new(i, labels)
        })
        .collect();
    Ok(Json(out))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
    Json(body): Json<CreateIssue>,
) -> AppResult<Json<IssueResponse>> {
    body.validate()?;
    authorize(&state, wid, pid, user.id()).await?;
    validate_assignee(&state, wid, body.assignee_id).await?;

    // Append: new key sits after the current largest key in the project.
    let last: Option<String> = sqlx::query_scalar(
        "SELECT order_key FROM issues WHERE project_id = $1 ORDER BY order_key DESC LIMIT 1",
    )
    .bind(pid)
    .fetch_optional(&state.pool)
    .await?;
    let order_key = key_between(last.as_deref(), None);

    let mut tx = state.pool.begin().await?;
    let number = next_issue_number(&mut tx, pid).await?;
    let issue = sqlx::query_as::<_, Issue>(&format!(
        "INSERT INTO issues (project_id, number, title, description, status, priority, assignee_id, created_by, order_key)
         VALUES ($1, $2, $3, $4, COALESCE($5, 'backlog'), COALESCE($6, 'none'), $7, $8, $9)
         RETURNING {ISSUE_COLS}"
    ))
    .bind(pid)
    .bind(number)
    .bind(body.title.trim())
    .bind(body.description.as_deref().map(str::trim))
    .bind(body.status)
    .bind(body.priority)
    .bind(body.assignee_id)
    .bind(user.id())
    .bind(&order_key)
    .fetch_one(&mut *tx)
    .await?;

    if !body.label_ids.is_empty() {
        attach_labels(&mut tx, wid, issue.id, &body.label_ids).await?;
    }
    tx.commit().await?;

    let labels = label_ids_for(&state, issue.id).await?;
    Ok(Json(IssueResponse::new(issue, labels)))
}

async fn get_one(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
) -> AppResult<Json<IssueResponse>> {
    authorize(&state, wid, pid, user.id()).await?;
    let issue = fetch_issue(&state, pid, iid).await?;
    let labels = label_ids_for(&state, iid).await?;
    Ok(Json(IssueResponse::new(issue, labels)))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
    Json(body): Json<UpdateIssue>,
) -> AppResult<Json<IssueResponse>> {
    body.validate()?;
    authorize(&state, wid, pid, user.id()).await?;
    fetch_issue(&state, pid, iid).await?; // 404 if not in this project

    if let Some(Some(assignee)) = body.assignee_id {
        validate_assignee(&state, wid, Some(assignee)).await?;
    }

    let issue = sqlx::query_as::<_, Issue>(&format!(
        "UPDATE issues SET
            title = COALESCE($1, title),
            description = CASE WHEN $2 THEN $3 ELSE description END,
            status = COALESCE($4, status),
            priority = COALESCE($5, priority),
            assignee_id = CASE WHEN $6 THEN $7 ELSE assignee_id END
         WHERE id = $8 AND project_id = $9
         RETURNING {ISSUE_COLS}"
    ))
    .bind(body.title.as_deref().map(str::trim))
    .bind(body.description.is_some())
    .bind(body.description.as_deref().map(str::trim))
    .bind(body.status)
    .bind(body.priority)
    .bind(body.assignee_id.is_some())
    .bind(body.assignee_id.flatten())
    .bind(iid)
    .bind(pid)
    .fetch_one(&state.pool)
    .await?;

    let labels = label_ids_for(&state, iid).await?;
    Ok(Json(IssueResponse::new(issue, labels)))
}

async fn move_issue(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
    Json(body): Json<MoveIssue>,
) -> AppResult<Json<IssueResponse>> {
    authorize(&state, wid, pid, user.id()).await?;
    fetch_issue(&state, pid, iid).await?;

    // Neighbour keys must belong to the same project.
    let prev_key = neighbour_key(&state, pid, body.prev_id).await?;
    let next_key = neighbour_key(&state, pid, body.next_id).await?;
    let order_key = key_between(prev_key.as_deref(), next_key.as_deref());

    let issue = sqlx::query_as::<_, Issue>(&format!(
        "UPDATE issues SET order_key = $1 WHERE id = $2 AND project_id = $3 RETURNING {ISSUE_COLS}"
    ))
    .bind(&order_key)
    .bind(iid)
    .bind(pid)
    .fetch_one(&state.pool)
    .await?;

    let labels = label_ids_for(&state, iid).await?;
    Ok(Json(IssueResponse::new(issue, labels)))
}

async fn neighbour_key(state: &AppState, pid: Uuid, id: Option<Uuid>) -> AppResult<Option<String>> {
    match id {
        None => Ok(None),
        Some(id) => sqlx::query_scalar::<_, String>(
            "SELECT order_key FROM issues WHERE id = $1 AND project_id = $2",
        )
        .bind(id)
        .bind(pid)
        .fetch_optional(&state.pool)
        .await?
        .map(Some)
        .ok_or(AppError::BadRequest(
            "neighbour issue not found in project".into(),
        )),
    }
}

async fn set_labels(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
    Json(body): Json<SetLabels>,
) -> AppResult<Json<IssueResponse>> {
    authorize(&state, wid, pid, user.id()).await?;
    let issue = fetch_issue(&state, pid, iid).await?;

    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM issue_labels WHERE issue_id = $1")
        .bind(iid)
        .execute(&mut *tx)
        .await?;
    if !body.label_ids.is_empty() {
        attach_labels(&mut tx, wid, iid, &body.label_ids).await?;
    }
    tx.commit().await?;

    let labels = label_ids_for(&state, iid).await?;
    Ok(Json(IssueResponse::new(issue, labels)))
}

/// Insert issue↔label rows after verifying every label belongs to `wid`.
/// Rejects unknown/foreign labels so issues can't reference another
/// workspace's labels.
async fn attach_labels(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    wid: Uuid,
    issue_id: Uuid,
    label_ids: &[Uuid],
) -> AppResult<()> {
    let valid: i64 =
        sqlx::query_scalar("SELECT count(*) FROM labels WHERE workspace_id = $1 AND id = ANY($2)")
            .bind(wid)
            .bind(label_ids)
            .fetch_one(&mut **tx)
            .await?;
    if valid as usize != unique_count(label_ids) {
        return Err(AppError::BadRequest(
            "one or more labels do not belong to this workspace".into(),
        ));
    }
    sqlx::query(
        "INSERT INTO issue_labels (issue_id, label_id)
         SELECT $1, unnest($2::uuid[]) ON CONFLICT DO NOTHING",
    )
    .bind(issue_id)
    .bind(label_ids)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

fn unique_count(ids: &[Uuid]) -> usize {
    let mut v: Vec<Uuid> = ids.to_vec();
    v.sort();
    v.dedup();
    v.len()
}

async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
) -> AppResult<axum::http::StatusCode> {
    authorize(&state, wid, pid, user.id()).await?;
    let deleted = sqlx::query("DELETE FROM issues WHERE id = $1 AND project_id = $2")
        .bind(iid)
        .bind(pid)
        .execute(&state.pool)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("issue"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
