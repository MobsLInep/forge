//! Phase 4 — the AI layer.
//!
//! Three features, each surfaced through its own endpoint and a clean UI entry
//! point in the web app:
//!
//! * **Brain-dump → issues** ([`brain_dump`]) — a messy paragraph becomes a set
//!   of proposed issues (title, description, priority, labels, dependencies) as
//!   strict, schema-validated JSON, shown in an editable review panel before
//!   anything is created.
//! * **Smart triage** ([`triage`]) — priority/labels/assignee suggestions for an
//!   issue, grounded against the real workspace (assignee must be a member,
//!   labels must exist).
//! * **What's at risk** ([`risk`]) — a grounded summary of what's slipping, with
//!   every claim pointing back to specific issues.
//!
//! All AI logic lives server-side; only the structured, validated results reach
//! the client (any provider key stays on the server). Models sit behind the
//! [`AiProvider`] trait ([`provider`]), which by default fans out across five
//! free, key-less endpoints with automatic failover — and ends in a
//! deterministic mock, so features are tested without a network and the whole
//! app runs offline.

pub mod brain_dump;
pub mod prompts;
pub mod provider;
pub mod risk;
pub mod triage;

#[cfg(test)]
mod tests;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use axum::{extract::Path, extract::State, routing::post, Json, Router};
use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::{membership, AuthUser};
use crate::error::{AppError, AppResult};
use crate::routes::projects::load_project;
use crate::state::AppState;

pub use provider::{AiEngine, AiPrompt, AiProvider};

use brain_dump::{BrainDumpRequest, BrainDumpResult, ProposedIssue};
use triage::{TriageInputs, TriageRequest, TriageSuggestion};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces/:wid/projects/:pid/ai/brain-dump",
            post(brain_dump_handler),
        )
        .route(
            "/workspaces/:wid/projects/:pid/ai/triage",
            post(triage_handler),
        )
        .route("/workspaces/:wid/projects/:pid/ai/risk", post(risk_handler))
}

// --- Shared helpers --------------------------------------------------------

/// A short, stable hash of `s`, for cache keys.
pub(crate) fn digest(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Structured context for the offline mock provider (the real provider ignores
/// it). Centralized here so the shape stays consistent across features.
pub(crate) struct AiContext;

impl AiContext {
    pub fn brain_dump(text: &str) -> Value {
        json!({ "text": text })
    }

    pub fn triage(input: &TriageInputs) -> Value {
        json!({
            "title": input.title,
            "description": input.description,
            "labels": input.labels,
            "members": input.members.iter()
                .map(|(id, name)| json!({ "id": id, "name": name }))
                .collect::<Vec<_>>(),
        })
    }
}

/// Pull the JSON object out of a model response. With structured outputs the
/// body is already clean JSON, but this also tolerates a model that wraps it in
/// a ```json fence or surrounds it with prose.
fn extract_json(raw: &str) -> &str {
    let trimmed = raw.trim();
    let trimmed = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .unwrap_or(trimmed)
        .trim_start_matches('\n');
    let trimmed = trimmed.strip_suffix("```").unwrap_or(trimmed).trim();
    match (trimmed.find('{'), trimmed.rfind('}')) {
        (Some(start), Some(end)) if end >= start => &trimmed[start..=end],
        _ => trimmed,
    }
}

fn parse_validated<T, F>(raw: &str, validate: &F) -> Result<T, String>
where
    T: DeserializeOwned,
    F: Fn(&T) -> Result<(), String>,
{
    let value: T = serde_json::from_str(extract_json(raw)).map_err(|e| e.to_string())?;
    validate(&value)?;
    Ok(value)
}

/// Run a completion and parse it; on malformed/invalid output, nudge the model
/// once (cache bypassed) and try again. After a second failure, surface a clean
/// upstream error rather than leaking a bad payload. Returns the parsed value
/// alongside the name of the provider that actually answered (which, behind the
/// fallback chain, isn't known until the call returns).
pub(crate) async fn parse_with_retry<T, F>(
    engine: &AiEngine,
    mut prompt: AiPrompt,
    validate: F,
) -> AppResult<(T, &'static str)>
where
    T: DeserializeOwned,
    F: Fn(&T) -> Result<(), String>,
{
    let completion = engine.complete(&prompt).await?;
    if let Ok(value) = parse_validated::<T, F>(&completion.text, &validate) {
        return Ok((value, completion.provider));
    }

    prompt.user.push_str(
        "\n\nIMPORTANT: your previous response was not valid. Respond with ONLY the \
         JSON described by the schema — no prose, no code fences.",
    );
    prompt.cache_key = None; // never serve the bad answer from cache
    let completion = engine.complete(&prompt).await?;
    let value = parse_validated::<T, F>(&completion.text, &validate)
        .map_err(|e| AppError::Upstream(format!("the AI returned malformed output ({e})")))?;
    Ok((value, completion.provider))
}

/// Authorize: caller is a workspace member and the project lives in it.
async fn authorize(state: &AppState, wid: Uuid, pid: Uuid, user_id: Uuid) -> AppResult<()> {
    membership(&state.pool, wid, user_id).await?;
    load_project(state, wid, pid).await?;
    Ok(())
}

// --- Brain-dump ------------------------------------------------------------

#[derive(Serialize)]
struct BrainDumpResponse {
    issues: Vec<ProposedIssue>,
    /// Which provider actually answered (e.g. `"pollinations"`, `"g4f"`,
    /// `"anthropic"`, or `"mock"` when offline / fallen through to the net).
    provider: &'static str,
}

async fn brain_dump_handler(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
    Json(body): Json<BrainDumpRequest>,
) -> AppResult<Json<BrainDumpResponse>> {
    authorize(&state, wid, pid, user.id()).await?;
    let text = body.text.trim();
    if text.is_empty() {
        return Err(AppError::BadRequest("nothing to turn into issues".into()));
    }

    let labels = label_names(&state, wid).await?;
    let prompt = brain_dump::build_prompt(text, &labels);
    let (result, provider): (BrainDumpResult, _) =
        parse_with_retry(&state.ai, prompt, brain_dump::validate).await?;

    Ok(Json(BrainDumpResponse {
        issues: result.issues,
        provider,
    }))
}

// --- Triage ----------------------------------------------------------------

#[derive(Serialize)]
struct TriageResponse {
    #[serde(flatten)]
    suggestion: triage::GroundedTriage,
    provider: &'static str,
}

async fn triage_handler(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
    Json(body): Json<TriageRequest>,
) -> AppResult<Json<TriageResponse>> {
    authorize(&state, wid, pid, user.id()).await?;
    if body.title.trim().is_empty() {
        return Err(AppError::BadRequest("an issue title is required".into()));
    }

    let labels = label_names(&state, wid).await?;
    let members = member_list(&state, wid).await?;
    let history = recent_history(&state, pid).await?;

    let inputs = TriageInputs {
        title: body.title.trim(),
        description: body.description.as_deref(),
        labels: &labels,
        members: &members,
        history: &history,
    };
    let prompt = triage::build_prompt(&inputs);
    // Triage has no hard structural invariant beyond valid enums; serde parsing
    // is the validation, and we still get one retry on a malformed payload.
    let (suggestion, provider): (TriageSuggestion, _) =
        parse_with_retry(&state.ai, prompt, |_| Ok(())).await?;

    // Ground the suggestion against the real workspace (see `triage::ground`).
    let member_ids: Vec<Uuid> = members.iter().map(|(id, _)| *id).collect();
    let grounded = triage::ground(suggestion, &labels, &member_ids);

    Ok(Json(TriageResponse {
        suggestion: grounded,
        provider,
    }))
}

// --- Risk ------------------------------------------------------------------

#[derive(Serialize)]
struct RiskResponse {
    summary: String,
    risks: Vec<risk::GroundedRisk>,
    provider: &'static str,
}

async fn risk_handler(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<RiskResponse>> {
    authorize(&state, wid, pid, user.id()).await?;

    let open = open_issues(&state, pid).await?;
    if open.is_empty() {
        return Ok(Json(RiskResponse {
            summary: "No open issues — nothing to flag.".into(),
            risks: vec![],
            provider: state.ai.provider_name(),
        }));
    }

    // Map short refs (i1, i2, …) ↔ real issue ids. The model only ever sees the
    // refs; we re-attach the ids on the way out and use the ref→id map as the
    // grounding gate.
    let mut by_ref: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    let issues: Vec<risk::RiskIssue> = open
        .iter()
        .enumerate()
        .map(|(idx, row)| {
            let ref_id = format!("i{}", idx + 1);
            by_ref.insert(ref_id.clone(), row.id);
            let stale_days = (Utc::now() - row.updated_at).num_days().max(0);
            risk::RiskIssue {
                ref_id,
                title: row.title.clone(),
                status: row.status.clone(),
                priority: row.priority.clone(),
                assignee: row.assignee.clone(),
                stale_days,
            }
        })
        .collect();

    let prompt = risk::build_prompt(&issues);
    let (report, provider): (risk::ModelRiskReport, _) =
        parse_with_retry(&state.ai, prompt, |_| Ok(())).await?;
    let summary = report.summary.clone();

    // Grounding gate: drop any ref the model invented; a summary can never cite
    // an issue that isn't in this snapshot. See `risk::ground`.
    let risks = risk::ground(report, &by_ref);

    Ok(Json(RiskResponse {
        summary,
        risks,
        provider,
    }))
}

// --- Workspace data loads --------------------------------------------------

async fn label_names(state: &AppState, wid: Uuid) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar::<_, String>(
        "SELECT name FROM labels WHERE workspace_id = $1 ORDER BY name",
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?)
}

async fn member_list(state: &AppState, wid: Uuid) -> AppResult<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as::<_, (Uuid, String)>(
        "SELECT u.id, u.name FROM workspace_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = $1
         ORDER BY u.name",
    )
    .bind(wid)
    .fetch_all(&state.pool)
    .await?)
}

async fn recent_history(state: &AppState, pid: Uuid) -> AppResult<Vec<(String, Option<String>)>> {
    Ok(sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT i.title, u.name FROM issues i
         LEFT JOIN users u ON u.id = i.assignee_id
         WHERE i.project_id = $1
         ORDER BY i.created_at DESC
         LIMIT 40",
    )
    .bind(pid)
    .fetch_all(&state.pool)
    .await?)
}

/// A row for the risk review: open issues only (not done/canceled).
struct OpenIssue {
    id: Uuid,
    title: String,
    status: String,
    priority: String,
    assignee: Option<String>,
    updated_at: DateTime<Utc>,
}

async fn open_issues(state: &AppState, pid: Uuid) -> AppResult<Vec<OpenIssue>> {
    let rows = sqlx::query_as::<_, (Uuid, String, String, String, Option<String>, DateTime<Utc>)>(
        "SELECT i.id, i.title, i.status::text, i.priority::text, u.name, i.updated_at
         FROM issues i
         LEFT JOIN users u ON u.id = i.assignee_id
         WHERE i.project_id = $1 AND i.status NOT IN ('done', 'canceled')
         ORDER BY i.updated_at ASC",
    )
    .bind(pid)
    .fetch_all(&state.pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, title, status, priority, assignee, updated_at)| OpenIssue {
                id,
                title,
                status,
                priority,
                assignee,
                updated_at,
            },
        )
        .collect())
}
