//! Postgres persistence for the realtime layer.
//!
//! Two distinct concerns, matching the source-of-truth split in CLAUDE.md:
//!
//! * **Yjs snapshot** (`yjs_documents`): the opaque CRDT blob, so a document
//!   survives a sync-server restart and keeps merging correctly afterwards.
//! * **Write-through** (`issues`): the durable relational record. After edits
//!   settle, the mutable issue fields from the live document are written back to
//!   `issues`, so REST/list views converge to the collaborative state.
//!
//! Existence (creating/deleting issues) stays authoritative in `issues` via the
//! REST API — write-through only ever `UPDATE`s rows that already exist.

use sqlx::PgPool;
use uuid::Uuid;

use crate::ydoc::BoardIssue;

/// Load a document's stored Yjs snapshot, if any.
pub async fn load_snapshot(pool: &PgPool, doc_name: &str) -> anyhow::Result<Option<Vec<u8>>> {
    let row: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT state FROM yjs_documents WHERE doc_name = $1")
            .bind(doc_name)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|r| r.0))
}

/// Upsert a document's Yjs snapshot.
pub async fn save_snapshot(pool: &PgPool, doc_name: &str, state: &[u8]) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO yjs_documents (doc_name, state) VALUES ($1, $2)
         ON CONFLICT (doc_name) DO UPDATE SET state = EXCLUDED.state",
    )
    .bind(doc_name)
    .bind(state)
    .execute(pool)
    .await?;
    Ok(())
}

/// Load a project's issues from the relational record (to seed a fresh doc).
pub async fn load_board_issues(pool: &PgPool, project_id: Uuid) -> anyhow::Result<Vec<BoardIssue>> {
    let rows = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            Option<String>,
            String,
            String,
            Option<Uuid>,
            String,
        ),
    >(
        "SELECT id, title, description, status::text, priority::text, assignee_id, order_key
         FROM issues WHERE project_id = $1 ORDER BY order_key",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, title, description, status, priority, assignee_id, order_key)| BoardIssue {
                id: id.to_string(),
                title,
                description,
                status,
                priority,
                assignee_id: assignee_id.map(|u| u.to_string()),
                order_key,
            },
        )
        .collect())
}

/// Write the document's mutable issue fields back to `issues` (idempotent).
/// Rows that don't exist (or have unparsable ids) are skipped — existence is
/// owned by the REST API.
pub async fn write_through(pool: &PgPool, issues: &[BoardIssue]) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;
    for iss in issues {
        let Ok(id) = Uuid::parse_str(&iss.id) else {
            continue;
        };
        let assignee = iss
            .assignee_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());
        sqlx::query(
            "UPDATE issues
             SET title = $2,
                 description = $3,
                 status = $4::issue_status,
                 priority = $5::issue_priority,
                 assignee_id = $6,
                 order_key = $7
             WHERE id = $1",
        )
        .bind(id)
        .bind(&iss.title)
        .bind(&iss.description)
        .bind(&iss.status)
        .bind(&iss.priority)
        .bind(assignee)
        .bind(&iss.order_key)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
