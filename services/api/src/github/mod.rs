//! Phase 5 — GitHub integration: tickets that update themselves.
//!
//! A project links to one GitHub repository (`PUT .../github`). GitHub then
//! POSTs webhooks to `/github/webhook`; when a commit or pull request references
//! an issue by its ref (`forge-123`, configurable per link) we drive that
//! issue's status automatically and append an activity-log entry linking the
//! commit/PR:
//!
//! * PR opened / reopened / commit pushed → `status_on_open`  (default *in progress*)
//! * PR merged                            → `status_on_merge` (default *done*),
//!   and, when enabled, a Claude-written summary of what the PR changed.
//!
//! ## Security & robustness
//!
//! * **Signed webhooks.** Every delivery carries `X-Hub-Signature-256`, an
//!   HMAC-SHA256 of the raw body keyed by the link's per-repo secret. We verify
//!   it in constant time before trusting a single byte ([`verify_signature`]).
//! * **No stored tokens.** The integration is push-only; we never hold a GitHub
//!   access token, so a compromised link can't be used to call GitHub.
//! * **Idempotency.** GitHub delivers at-least-once and retries on failure. We
//!   record each `X-GitHub-Delivery` id and treat a repeat as a no-op, and the
//!   status transitions are idempotent anyway.
//!
//! The reference-matching ([`refs`]) and event-classification ([`classify_pr`])
//! logic is pure and unit-tested; the webhook handler is covered end-to-end by
//! an integration test that fires a signed PR-merge payload.

pub mod ai_summary;
pub mod refs;

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use uuid::Uuid;
use validator::Validate;

use crate::ai::parse_with_retry;
use crate::auth::{membership, require_owner, AuthUser};
use crate::error::{AppError, AppResult};
use crate::models::IssueStatus;
use crate::routes::projects::load_project;
use crate::state::AppState;

type HmacSha256 = Hmac<Sha256>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces/:wid/projects/:pid/github",
            get(get_link).put(put_link).delete(delete_link),
        )
        .route(
            "/workspaces/:wid/projects/:pid/issues/:iid/activity",
            get(list_activity),
        )
        // Public: authenticated by HMAC signature, not a bearer token.
        .route("/github/webhook", post(webhook))
}

// --- Link config -----------------------------------------------------------

/// The full link row, including the webhook secret (never serialized directly —
/// see [`LinkView`]). Loaded by the webhook handler to verify signatures.
#[derive(Debug, Clone, sqlx::FromRow)]
struct GithubLink {
    id: Uuid,
    project_id: Uuid,
    repo_full_name: String,
    webhook_secret: String,
    ref_pattern: String,
    status_on_open: IssueStatus,
    status_on_merge: IssueStatus,
    ai_summary: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

/// What a config read returns. Deliberately **omits the secret** — members see
/// only whether one is set; the raw secret is shown once, on create/regenerate.
#[derive(Debug, Serialize)]
struct LinkView {
    id: Uuid,
    project_id: Uuid,
    repo_full_name: String,
    ref_pattern: String,
    status_on_open: IssueStatus,
    status_on_merge: IssueStatus,
    ai_summary: bool,
    has_secret: bool,
    webhook_url: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    /// Present only on the create/regenerate response, so it can be copied into
    /// the GitHub webhook settings. Absent on plain reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    webhook_secret: Option<String>,
}

impl LinkView {
    fn new(link: GithubLink, webhook_url: String, reveal_secret: bool) -> Self {
        Self {
            id: link.id,
            project_id: link.project_id,
            repo_full_name: link.repo_full_name,
            ref_pattern: link.ref_pattern,
            status_on_open: link.status_on_open,
            status_on_merge: link.status_on_merge,
            ai_summary: link.ai_summary,
            has_secret: !link.webhook_secret.is_empty(),
            webhook_url,
            created_at: link.created_at,
            updated_at: link.updated_at,
            webhook_secret: reveal_secret.then_some(link.webhook_secret),
        }
    }
}

const LINK_COLS: &str = "id, project_id, repo_full_name, webhook_secret, ref_pattern, \
     status_on_open, status_on_merge, ai_summary, created_at, updated_at";

fn webhook_url(state: &AppState) -> String {
    format!(
        "{}/github/webhook",
        state.config.public_base_url.trim_end_matches('/')
    )
}

async fn load_link_by_project(state: &AppState, pid: Uuid) -> AppResult<Option<GithubLink>> {
    Ok(sqlx::query_as::<_, GithubLink>(&format!(
        "SELECT {LINK_COLS} FROM github_links WHERE project_id = $1"
    ))
    .bind(pid)
    .fetch_optional(&state.pool)
    .await?)
}

#[derive(Deserialize, Validate)]
struct PutLink {
    /// `owner/repo`.
    #[validate(length(min = 3, max = 140, message = "must be owner/repo"))]
    repo_full_name: String,
    /// Reference pattern; `{n}` is the issue number. Defaults to `forge-{n}`.
    #[validate(length(min = 1, max = 80))]
    ref_pattern: Option<String>,
    status_on_open: Option<IssueStatus>,
    status_on_merge: Option<IssueStatus>,
    ai_summary: Option<bool>,
    /// When true (or on first link), mint a fresh webhook secret and return it.
    #[serde(default)]
    regenerate_secret: bool,
}

async fn get_link(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<LinkView>> {
    membership(&state.pool, wid, user.id()).await?;
    load_project(&state, wid, pid).await?;
    let link = load_link_by_project(&state, pid)
        .await?
        .ok_or(AppError::NotFound("github link"))?;
    let url = webhook_url(&state);
    Ok(Json(LinkView::new(link, url, false)))
}

async fn put_link(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
    Json(body): Json<PutLink>,
) -> AppResult<Json<LinkView>> {
    body.validate()?;
    membership(&state.pool, wid, user.id()).await?;
    load_project(&state, wid, pid).await?;

    let repo = body.repo_full_name.trim();
    if repo.split('/').filter(|s| !s.is_empty()).count() != 2 {
        return Err(AppError::BadRequest(
            "repo must be in the form owner/repo".into(),
        ));
    }
    if let Some(p) = &body.ref_pattern {
        if refs::compile(p).is_none() {
            return Err(AppError::BadRequest(
                "ref_pattern must contain the {n} placeholder".into(),
            ));
        }
    }

    let existing = load_link_by_project(&state, pid).await?;
    let reveal = existing.is_none() || body.regenerate_secret;
    let secret = match (&existing, body.regenerate_secret) {
        (Some(link), false) => link.webhook_secret.clone(),
        _ => generate_secret(),
    };

    // Defaults preserve the existing row's values on update, fall back to the
    // schema defaults on first create.
    let ref_pattern = body
        .ref_pattern
        .map(|s| s.trim().to_string())
        .or_else(|| existing.as_ref().map(|l| l.ref_pattern.clone()))
        .unwrap_or_else(|| "forge-{n}".to_string());
    let status_on_open = body
        .status_on_open
        .or_else(|| existing.as_ref().map(|l| l.status_on_open))
        .unwrap_or(IssueStatus::InProgress);
    let status_on_merge = body
        .status_on_merge
        .or_else(|| existing.as_ref().map(|l| l.status_on_merge))
        .unwrap_or(IssueStatus::Done);
    let ai_summary = body
        .ai_summary
        .or_else(|| existing.as_ref().map(|l| l.ai_summary))
        .unwrap_or(true);

    let link = sqlx::query_as::<_, GithubLink>(&format!(
        "INSERT INTO github_links
            (project_id, repo_full_name, webhook_secret, ref_pattern,
             status_on_open, status_on_merge, ai_summary, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (project_id) DO UPDATE SET
            repo_full_name = EXCLUDED.repo_full_name,
            webhook_secret = EXCLUDED.webhook_secret,
            ref_pattern = EXCLUDED.ref_pattern,
            status_on_open = EXCLUDED.status_on_open,
            status_on_merge = EXCLUDED.status_on_merge,
            ai_summary = EXCLUDED.ai_summary
         RETURNING {LINK_COLS}"
    ))
    .bind(pid)
    .bind(repo)
    .bind(&secret)
    .bind(&ref_pattern)
    .bind(status_on_open)
    .bind(status_on_merge)
    .bind(ai_summary)
    .bind(user.id())
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("that repository is already linked to another project".into())
        }
        other => other.into(),
    })?;

    let url = webhook_url(&state);
    Ok(Json(LinkView::new(link, url, reveal)))
}

async fn delete_link(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid)): Path<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    require_owner(&state.pool, wid, user.id()).await?;
    load_project(&state, wid, pid).await?;
    let deleted = sqlx::query("DELETE FROM github_links WHERE project_id = $1")
        .bind(pid)
        .execute(&state.pool)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("github link"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// 32 random bytes, hex-encoded — the shared HMAC secret a user pastes into the
/// repo's webhook settings.
fn generate_secret() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

// --- Activity feed ---------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
struct Activity {
    id: Uuid,
    issue_id: Uuid,
    kind: String,
    message: String,
    url: Option<String>,
    actor: Option<String>,
    metadata: Value,
    created_at: DateTime<Utc>,
}

async fn list_activity(
    State(state): State<AppState>,
    user: AuthUser,
    Path((wid, pid, iid)): Path<(Uuid, Uuid, Uuid)>,
) -> AppResult<Json<Vec<Activity>>> {
    membership(&state.pool, wid, user.id()).await?;
    load_project(&state, wid, pid).await?;
    // Confirm the issue is in this project before exposing its feed.
    let exists: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM issues WHERE id = $1 AND project_id = $2")
            .bind(iid)
            .bind(pid)
            .fetch_optional(&state.pool)
            .await?;
    if exists.is_none() {
        return Err(AppError::NotFound("issue"));
    }

    let rows = sqlx::query_as::<_, Activity>(
        "SELECT id, issue_id, kind, message, url, actor, metadata, created_at
         FROM issue_activity WHERE issue_id = $1 ORDER BY created_at DESC",
    )
    .bind(iid)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

// --- Webhook handling ------------------------------------------------------

/// Constant-time HMAC-SHA256 verification of the raw request body against the
/// link's secret. `header` is the full `X-Hub-Signature-256` value
/// (`sha256=<hex>`). Returns `true` only on an exact, valid match.
pub fn verify_signature(secret: &str, body: &[u8], header: &str) -> bool {
    let Some(hex_sig) = header.strip_prefix("sha256=") else {
        return false;
    };
    let Ok(provided) = hex::decode(hex_sig) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    // `verify_slice` compares in constant time.
    mac.verify_slice(&provided).is_ok()
}

/// What a referenced event does to an issue. Pure mapping, classified from the
/// raw GitHub action so the rule is unit-testable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefEvent {
    /// PR opened/reopened/updated, or a commit landed → "work started".
    Open,
    /// PR merged → "done".
    Merged,
}

/// Map a `pull_request` event's `action` (+ merged flag) to a [`RefEvent`].
/// Returns `None` for actions we ignore (e.g. a PR closed without merging,
/// which should not silently mark work done).
pub fn classify_pr(action: &str, merged: bool) -> Option<RefEvent> {
    match action {
        "opened" | "reopened" | "ready_for_review" | "synchronize" => Some(RefEvent::Open),
        "closed" if merged => Some(RefEvent::Merged),
        _ => None,
    }
}

fn target_status(event: RefEvent, link: &GithubLink) -> IssueStatus {
    match event {
        RefEvent::Open => link.status_on_open,
        RefEvent::Merged => link.status_on_merge,
    }
}

#[derive(Serialize)]
struct WebhookResult {
    ok: bool,
    /// Human note, handy when firing test deliveries.
    detail: String,
    actions: Vec<AppliedAction>,
}

#[derive(Serialize, Clone)]
struct AppliedAction {
    issue_id: Uuid,
    issue_number: i32,
    from: IssueStatus,
    to: IssueStatus,
    event: &'static str,
}

/// The single public webhook endpoint. Verifies the signature, dedupes the
/// delivery, then applies status transitions + activity for any referenced
/// issues. Always returns a 2xx once accepted so GitHub doesn't retry a
/// successfully-handled (or intentionally-ignored) delivery.
async fn webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<(StatusCode, Json<WebhookResult>)> {
    state.telemetry.webhooks_received.inc();
    let event = header_str(&headers, "x-github-event").unwrap_or_default();
    let delivery = header_str(&headers, "x-github-delivery").unwrap_or_default();

    // Locate the repo from the (still-unverified) payload so we can find the
    // link and its secret. An attacker can name any repo, but without the
    // secret they cannot produce a valid signature, so this is safe.
    let envelope: Envelope = serde_json::from_slice(&body)
        .map_err(|_| AppError::BadRequest("malformed webhook payload".into()))?;
    let repo = envelope.repository.full_name;

    let link = sqlx::query_as::<_, GithubLink>(&format!(
        "SELECT {LINK_COLS} FROM github_links WHERE repo_full_name = $1"
    ))
    .bind(&repo)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("github link"))?;

    // Authenticate the delivery.
    let signature = header_str(&headers, "x-hub-signature-256").unwrap_or_default();
    if !verify_signature(&link.webhook_secret, &body, &signature) {
        state.telemetry.webhooks_rejected.inc();
        return Err(AppError::Unauthorized);
    }

    // Idempotency: a repeated delivery id is a no-op.
    if !delivery.is_empty() {
        let inserted = sqlx::query(
            "INSERT INTO github_deliveries (delivery_id) VALUES ($1) ON CONFLICT DO NOTHING",
        )
        .bind(&delivery)
        .execute(&state.pool)
        .await?;
        if inserted.rows_affected() == 0 {
            return Ok((
                StatusCode::OK,
                Json(WebhookResult {
                    ok: true,
                    detail: "duplicate delivery ignored".into(),
                    actions: vec![],
                }),
            ));
        }
    }

    let result = match event.as_str() {
        "ping" => WebhookResult {
            ok: true,
            detail: "pong".into(),
            actions: vec![],
        },
        "pull_request" => handle_pull_request(&state, &link, &body).await?,
        "push" => handle_push(&state, &link, &body).await?,
        other => WebhookResult {
            ok: true,
            detail: format!("ignored event: {other}"),
            actions: vec![],
        },
    };

    Ok((StatusCode::OK, Json(result)))
}

async fn handle_pull_request(
    state: &AppState,
    link: &GithubLink,
    body: &[u8],
) -> AppResult<WebhookResult> {
    let ev: PrEvent = serde_json::from_slice(body)
        .map_err(|_| AppError::BadRequest("malformed pull_request payload".into()))?;

    let Some(ref_event) = classify_pr(&ev.action, ev.pull_request.merged) else {
        return Ok(WebhookResult {
            ok: true,
            detail: format!("pull_request action '{}' ignored", ev.action),
            actions: vec![],
        });
    };

    let Some(re) = refs::compile(&link.ref_pattern) else {
        return Ok(WebhookResult {
            ok: true,
            detail: "link has no valid ref pattern".into(),
            actions: vec![],
        });
    };
    let body_text = ev.pull_request.body.clone().unwrap_or_default();
    let numbers = refs::extract_all(
        &re,
        [
            ev.pull_request.title.as_str(),
            body_text.as_str(),
            ev.pull_request.head.r#ref.as_str(),
        ],
    );

    let target = target_status(ref_event, link);
    let actor = ev.pull_request.user.as_ref().map(|u| u.login.clone());
    let (kind, verb) = match ref_event {
        RefEvent::Open => ("github_pr_opened", "referenced by"),
        RefEvent::Merged => ("github_pr_merged", "completed by merged"),
    };
    let dedup_phase = match ref_event {
        RefEvent::Open => "open",
        RefEvent::Merged => "merged",
    };

    let mut actions = Vec::new();
    for number in numbers {
        let message = format!("Issue {verb} PR #{}: {}", ev.number, ev.pull_request.title);
        let dedup = format!("pr-{}-{dedup_phase}", ev.number);
        if let Some(action) = apply_to_issue(
            state,
            link.project_id,
            number,
            target,
            ref_event,
            kind,
            &message,
            Some(ev.pull_request.html_url.as_str()),
            actor.as_deref(),
            &dedup,
        )
        .await?
        {
            // On merge, optionally append a Claude summary of what changed.
            if ref_event == RefEvent::Merged && link.ai_summary {
                append_pr_summary(state, action.issue_id, link, &ev, ev.number).await;
            }
            actions.push(action);
        }
    }

    Ok(WebhookResult {
        ok: true,
        detail: format!(
            "pull_request {} → {} issue(s) updated",
            ev.action,
            actions.len()
        ),
        actions,
    })
}

async fn handle_push(state: &AppState, link: &GithubLink, body: &[u8]) -> AppResult<WebhookResult> {
    let ev: PushEvent = serde_json::from_slice(body)
        .map_err(|_| AppError::BadRequest("malformed push payload".into()))?;

    let Some(re) = refs::compile(&link.ref_pattern) else {
        return Ok(WebhookResult {
            ok: true,
            detail: "link has no valid ref pattern".into(),
            actions: vec![],
        });
    };

    let target = target_status(RefEvent::Open, link);
    let mut actions = Vec::new();
    for commit in &ev.commits {
        let numbers = refs::extract(&re, &commit.message);
        let actor = commit
            .author
            .as_ref()
            .and_then(|a| a.username.clone().or_else(|| a.name.clone()));
        let short = commit.id.chars().take(7).collect::<String>();
        for number in numbers {
            let first_line = commit.message.lines().next().unwrap_or_default();
            let message = format!("Commit {short}: {first_line}");
            let dedup = format!("commit-{}", commit.id);
            if let Some(action) = apply_to_issue(
                state,
                link.project_id,
                number,
                target,
                RefEvent::Open,
                "github_commit",
                &message,
                Some(commit.url.as_str()),
                actor.as_deref(),
                &dedup,
            )
            .await?
            {
                actions.push(action);
            }
        }
    }

    Ok(WebhookResult {
        ok: true,
        detail: format!("push → {} issue(s) updated", actions.len()),
        actions,
    })
}

/// Apply one event to one referenced issue: record the transition (if the
/// status actually changes) and append an activity entry. Returns `None` when
/// the referenced number doesn't match a real issue in the project (a typo'd
/// `forge-999` is ignored, never invented).
#[allow(clippy::too_many_arguments)]
async fn apply_to_issue(
    state: &AppState,
    project_id: Uuid,
    number: i32,
    target: IssueStatus,
    event: RefEvent,
    kind: &str,
    message: &str,
    url: Option<&str>,
    actor: Option<&str>,
    dedup_key: &str,
) -> AppResult<Option<AppliedAction>> {
    let mut tx = state.pool.begin().await?;

    let Some((issue_id, from)): Option<(Uuid, IssueStatus)> =
        sqlx::query_as("SELECT id, status FROM issues WHERE project_id = $1 AND number = $2")
            .bind(project_id)
            .bind(number)
            .fetch_optional(&mut *tx)
            .await?
    else {
        return Ok(None);
    };

    if from != target {
        sqlx::query("UPDATE issues SET status = $1 WHERE id = $2")
            .bind(target)
            .bind(issue_id)
            .execute(&mut *tx)
            .await?;
    }

    // Activity is deduped per (issue, dedup_key): a retried/duplicated event
    // never double-logs even though delivery-level dedup usually catches it.
    sqlx::query(
        "INSERT INTO issue_activity (issue_id, kind, message, url, actor, metadata, dedup_key)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (issue_id, dedup_key) WHERE dedup_key IS NOT NULL DO NOTHING",
    )
    .bind(issue_id)
    .bind(kind)
    .bind(message)
    .bind(url)
    .bind(actor)
    .bind(json!({ "from": from, "to": target }))
    .bind(dedup_key)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Some(AppliedAction {
        issue_id,
        issue_number: number,
        from,
        to: target,
        event: match event {
            RefEvent::Open => "open",
            RefEvent::Merged => "merged",
        },
    }))
}

/// Generate and append a Claude summary of a merged PR. Best-effort: a failure
/// here never fails the webhook (the transition + link already landed).
async fn append_pr_summary(
    state: &AppState,
    issue_id: Uuid,
    link: &GithubLink,
    ev: &PrEvent,
    pr_number: i64,
) {
    let body = ev.pull_request.body.clone().unwrap_or_default();
    let author = ev
        .pull_request
        .user
        .as_ref()
        .map(|u| u.login.as_str())
        .unwrap_or("a contributor");
    let facts = ai_summary::PrFacts {
        repo: &link.repo_full_name,
        number: pr_number,
        title: &ev.pull_request.title,
        body: &body,
        branch: &ev.pull_request.head.r#ref,
        author,
        additions: ev.pull_request.additions,
        deletions: ev.pull_request.deletions,
        changed_files: ev.pull_request.changed_files,
    };
    let prompt = ai_summary::build_prompt(&facts);
    let parsed: AppResult<(ai_summary::PrSummary, &'static str)> =
        parse_with_retry(&state.ai, prompt, |_| Ok(())).await;
    let Ok((summary, provider)) = parsed else {
        tracing::warn!(%issue_id, "PR summary generation failed; skipping");
        return;
    };

    let dedup = format!("pr-{pr_number}-summary");
    let _ = sqlx::query(
        "INSERT INTO issue_activity (issue_id, kind, message, url, actor, metadata, dedup_key)
         VALUES ($1, 'github_pr_summary', $2, $3, $4, $5, $6)
         ON CONFLICT (issue_id, dedup_key) WHERE dedup_key IS NOT NULL DO NOTHING",
    )
    .bind(issue_id)
    .bind(&summary.summary)
    .bind(&ev.pull_request.html_url)
    .bind(Some("forge-ai"))
    .bind(json!({ "provider": provider }))
    .bind(&dedup)
    .execute(&state.pool)
    .await
    .map_err(|e| tracing::warn!(error = ?e, "failed to store PR summary"));
}

fn header_str(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
}

// --- Webhook payload subsets ----------------------------------------------
// Only the fields we use; `serde` ignores the rest of GitHub's large payloads.

#[derive(Deserialize)]
struct Envelope {
    repository: Repo,
}

#[derive(Deserialize)]
struct Repo {
    #[serde(default)]
    full_name: String,
}

#[derive(Deserialize)]
struct PrEvent {
    #[serde(default)]
    action: String,
    #[serde(default)]
    number: i64,
    pull_request: PullRequest,
}

#[derive(Deserialize)]
struct PullRequest {
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    merged: bool,
    #[serde(default)]
    head: Head,
    #[serde(default)]
    additions: i64,
    #[serde(default)]
    deletions: i64,
    #[serde(default)]
    changed_files: i64,
    #[serde(default)]
    user: Option<UserLogin>,
}

#[derive(Deserialize, Default)]
struct Head {
    #[serde(default, rename = "ref")]
    r#ref: String,
}

#[derive(Deserialize)]
struct UserLogin {
    #[serde(default)]
    login: String,
}

#[derive(Deserialize)]
struct PushEvent {
    #[serde(default)]
    commits: Vec<Commit>,
}

#[derive(Deserialize)]
struct Commit {
    #[serde(default)]
    id: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    author: Option<CommitAuthor>,
}

#[derive(Deserialize)]
struct CommitAuthor {
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_pr_rules() {
        assert_eq!(classify_pr("opened", false), Some(RefEvent::Open));
        assert_eq!(classify_pr("reopened", false), Some(RefEvent::Open));
        assert_eq!(classify_pr("synchronize", false), Some(RefEvent::Open));
        assert_eq!(classify_pr("closed", true), Some(RefEvent::Merged));
        // Closed without merging must NOT mark the issue done.
        assert_eq!(classify_pr("closed", false), None);
        assert_eq!(classify_pr("assigned", false), None);
    }

    #[test]
    fn signature_round_trips() {
        let secret = "topsecret";
        let body = br#"{"hello":"world"}"#;
        let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(body);
        let sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
        assert!(verify_signature(secret, body, &sig));
        // Wrong secret, tampered body, and malformed headers all fail closed.
        assert!(!verify_signature("wrong", body, &sig));
        assert!(!verify_signature(secret, b"tampered", &sig));
        assert!(!verify_signature(secret, body, "sha256=zzzz"));
        assert!(!verify_signature(secret, body, "garbage"));
    }
}
