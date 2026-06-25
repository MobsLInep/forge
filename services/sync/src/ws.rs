//! The WebSocket endpoint.
//!
//! `GET /sync?doc=project:<uuid>&token=<jwt>` — authorize at the upgrade, then
//! hand the socket to `hocuspocus-rs`'s connection loop bound to the room's
//! shared `DocHandler`. The handler does the Yjs sync protocol, presence
//! (awareness) forwarding, and broadcast fan-out to every other client in the
//! room; our background task (see `rooms.rs`) handles persistence.

use axum::{
    extract::{ws::WebSocketUpgrade, Query, State},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use serde::Deserialize;

use crate::{auth, AppState};

#[derive(Deserialize)]
pub struct ConnectParams {
    /// Room name, e.g. `project:<uuid>`.
    pub doc: String,
    /// JWT session token (same one the REST API issues).
    pub token: Option<String>,
}

pub async fn sync_ws(
    ws: WebSocketUpgrade,
    Query(params): Query<ConnectParams>,
    State(state): State<AppState>,
) -> Response {
    match auth::authorize(
        &state.pool,
        &state.config.jwt_secret,
        &params.doc,
        params.token.as_deref(),
    )
    .await
    {
        Ok(user_id) => {
            tracing::debug!("authorized {user_id} for room '{}'", params.doc);
            let rooms = state.rooms.clone();
            let pool = state.pool.clone();
            let doc = params.doc;
            ws.on_upgrade(move |socket| async move {
                let room = rooms.get_or_create(&pool, &doc).await;
                // Snapshot any catch-up state this client may push on connect.
                room.notify_dirty();
                let (sender, receiver) = socket.split();
                hocuspocus_rs::run_connection(sender, receiver, room.handler.clone(), doc, None)
                    .await;
                room.notify_dirty();
            })
        }
        Err(code) => {
            tracing::info!("rejected '{}' connection: {code}", params.doc);
            code.into_response()
        }
    }
}
