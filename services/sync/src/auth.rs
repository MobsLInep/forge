//! WebSocket authentication & authorization.
//!
//! The `@hocuspocus/provider` client sends its JWT as a protocol "Auth" message
//! that the `hocuspocus-rs` engine merely logs, so forge authenticates at the
//! WebSocket *upgrade* instead: the client puts `?token=<jwt>&doc=<room>` on the
//! connection URL, and we verify both before the socket is ever upgraded.
//!
//! Authorization is per-document: a room is `project:<uuid>`, and a caller may
//! connect only if they are a member of the project's workspace. Non-members and
//! unknown projects both get `403` so the API never reveals which projects exist.

use axum::http::StatusCode;
use forge_api::auth::jwt;
use sqlx::PgPool;
use uuid::Uuid;

/// Verify the token and authorize access to `doc_name`. Returns the caller's
/// user id on success, or the HTTP status to reject the upgrade with.
pub async fn authorize(
    pool: &PgPool,
    jwt_secret: &str,
    doc_name: &str,
    token: Option<&str>,
) -> Result<Uuid, StatusCode> {
    let token = token.ok_or(StatusCode::UNAUTHORIZED)?;
    let claims = jwt::verify(token, jwt_secret).map_err(|_| StatusCode::UNAUTHORIZED)?;
    let user_id = claims.sub;

    let project_id = parse_project_id(doc_name).ok_or(StatusCode::BAD_REQUEST)?;

    let workspace: Option<(Uuid,)> =
        sqlx::query_as("SELECT workspace_id FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_optional(pool)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    // Unknown project → Forbidden (don't leak existence to outsiders).
    let (workspace_id,) = workspace.ok_or(StatusCode::FORBIDDEN)?;

    let member: Option<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM workspace_members WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(workspace_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    member.ok_or(StatusCode::FORBIDDEN)?;

    Ok(user_id)
}

/// Parse a `project:<uuid>` room name into the project id.
pub fn parse_project_id(doc_name: &str) -> Option<Uuid> {
    doc_name
        .strip_prefix("project:")
        .and_then(|s| Uuid::parse_str(s).ok())
}

#[cfg(test)]
mod tests {
    use super::parse_project_id;

    #[test]
    fn parses_valid_room() {
        let id = "11111111-1111-1111-1111-111111111111";
        assert_eq!(
            parse_project_id(&format!("project:{id}")).map(|u| u.to_string()),
            Some(id.to_string())
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_project_id("project:nope").is_none());
        assert!(parse_project_id("nope").is_none());
        assert!(parse_project_id("workspace:11111111-1111-1111-1111-111111111111").is_none());
    }
}
