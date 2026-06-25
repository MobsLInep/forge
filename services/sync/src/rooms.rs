//! In-memory room registry: one live Yjs document per project.
//!
//! A [`Room`] owns the `hocuspocus-rs` [`DocHandler`] (the protocol engine /
//! broadcast hub) plus a background task that debounces persistence: when edits
//! settle, it snapshots the document to `yjs_documents` and writes the mutable
//! issue fields through to the relational `issues` table.
//!
//! Scale-up note (see CLAUDE.md): rooms live in this process's memory and fan
//! out via an in-process broadcast channel, so today a project must be served by
//! a single sync instance. The documented path to horizontal scale is y/hub with
//! Redis-stream fanout, which replaces this registry's broadcast with shared
//! pub/sub — out of scope for now.

use std::sync::Arc;
use std::time::Duration;

use dashmap::DashMap;
use hocuspocus_rs::DocHandler;
use sqlx::PgPool;
use tokio::sync::{Mutex, Notify};

use crate::{auth, db, ydoc};

/// How long edits must be quiet before a snapshot + write-through runs.
const PERSIST_DEBOUNCE: Duration = Duration::from_millis(600);

pub struct Room {
    pub doc_name: String,
    pub handler: Arc<DocHandler>,
    pool: PgPool,
    /// Signalled on any activity to (re)arm the debounced persistence task.
    dirty: Arc<Notify>,
}

impl Room {
    /// Load (or initialise) a room: build the handler, seed it from the stored
    /// Yjs snapshot if present, else from the relational record, then spawn the
    /// persistence and broadcast-bridge background tasks.
    async fn load(pool: PgPool, doc_name: String) -> Arc<Room> {
        let handler = Arc::new(
            DocHandler::new_with_update_hook(doc_name.clone(), Some(ydoc::order_repair_hook()))
                .await,
        );

        match db::load_snapshot(&pool, &doc_name).await {
            Ok(Some(state)) => {
                if let Err(e) = handler.apply_update(&state) {
                    tracing::error!("failed to seed '{doc_name}' from snapshot: {e:?}");
                }
                tracing::info!(
                    "room '{doc_name}' restored from snapshot ({} bytes)",
                    state.len()
                );
            }
            Ok(None) => {
                if let Some(pid) = auth::parse_project_id(&doc_name) {
                    match db::load_board_issues(&pool, pid).await {
                        Ok(rows) if !rows.is_empty() => {
                            let seed = ydoc::seed_update(&rows);
                            if let Err(e) = handler.apply_update(&seed) {
                                tracing::error!("failed to seed '{doc_name}' from issues: {e:?}");
                            }
                            tracing::info!(
                                "room '{doc_name}' seeded from {} relational issue(s)",
                                rows.len()
                            );
                        }
                        Ok(_) => tracing::info!("room '{doc_name}' started empty"),
                        Err(e) => tracing::error!("failed to load issues for '{doc_name}': {e:?}"),
                    }
                }
            }
            Err(e) => tracing::error!("failed to load snapshot for '{doc_name}': {e:?}"),
        }

        let dirty = Arc::new(Notify::new());
        let room = Arc::new(Room {
            doc_name: doc_name.clone(),
            handler: handler.clone(),
            pool: pool.clone(),
            dirty: dirty.clone(),
        });

        spawn_persist_task(
            pool.clone(),
            doc_name.clone(),
            handler.clone(),
            dirty.clone(),
        );
        spawn_broadcast_bridge(handler.clone(), dirty.clone());

        room
    }

    /// Signal that the document may have changed (call on connect/disconnect to
    /// also capture catch-up updates that aren't broadcast).
    pub fn notify_dirty(&self) {
        self.dirty.notify_one();
    }

    /// Snapshot + write-through immediately (used on shutdown).
    pub async fn force_persist(&self) {
        persist_once(&self.pool, &self.doc_name, &self.handler).await;
    }
}

/// Debounced persistence loop: wake on `dirty`, wait for quiet, then persist.
fn spawn_persist_task(
    pool: PgPool,
    doc_name: String,
    handler: Arc<DocHandler>,
    dirty: Arc<Notify>,
) {
    tokio::spawn(async move {
        loop {
            dirty.notified().await;
            tokio::time::sleep(PERSIST_DEBOUNCE).await;
            persist_once(&pool, &doc_name, &handler).await;
        }
    });
}

/// Bridge every broadcast (incoming update / repair) into a `dirty` signal.
fn spawn_broadcast_bridge(handler: Arc<DocHandler>, dirty: Arc<Notify>) {
    let mut rx = handler.subscribe();
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(_) => dirty.notify_one(),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => dirty.notify_one(),
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

async fn persist_once(pool: &PgPool, doc_name: &str, handler: &DocHandler) {
    let Some(state) = ydoc::snapshot_handler(handler).await else {
        return;
    };
    if let Err(e) = db::save_snapshot(pool, doc_name, &state).await {
        tracing::error!("snapshot persist failed for '{doc_name}': {e:?}");
    }
    if auth::parse_project_id(doc_name).is_some() {
        let doc = ydoc::doc_from_snapshot(&state);
        let issues = ydoc::read_issues(&doc);
        if let Err(e) = db::write_through(pool, &issues).await {
            tracing::error!("write-through failed for '{doc_name}': {e:?}");
        } else {
            tracing::debug!("persisted '{doc_name}' ({} issues)", issues.len());
        }
    }
}

/// Registry of live rooms.
pub struct Rooms {
    rooms: DashMap<String, Arc<Room>>,
    /// Serializes room creation so a racing pair of connections to a new room
    /// can't spawn two sets of background tasks.
    create_lock: Mutex<()>,
}

impl Rooms {
    pub fn new() -> Self {
        Self {
            rooms: DashMap::new(),
            create_lock: Mutex::new(()),
        }
    }

    /// Get the room for `doc_name`, loading and seeding it on first use.
    pub async fn get_or_create(&self, pool: &PgPool, doc_name: &str) -> Arc<Room> {
        if let Some(room) = self.rooms.get(doc_name) {
            return room.clone();
        }
        let _guard = self.create_lock.lock().await;
        if let Some(room) = self.rooms.get(doc_name) {
            return room.clone();
        }
        let room = Room::load(pool.clone(), doc_name.to_string()).await;
        self.rooms.insert(doc_name.to_string(), room.clone());
        room
    }

    /// Flush every open room (graceful shutdown).
    pub async fn force_persist_all(&self) {
        let rooms: Vec<Arc<Room>> = self.rooms.iter().map(|r| r.value().clone()).collect();
        for room in rooms {
            room.force_persist().await;
        }
    }
}

impl Default for Rooms {
    fn default() -> Self {
        Self::new()
    }
}
