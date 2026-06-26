//! Integration-test harness for the realtime sync server.
//!
//! Each [`TestServer::spawn`] creates a fresh, uniquely-named Postgres database,
//! runs the real migrations, seeds a workspace/project/issues, and serves the
//! real `forge_sync` router on an ephemeral TCP port — so tests drive the full
//! WebSocket stack (auth at upgrade, Yjs sync, persistence) over a real socket.
//! Point the suite at a database with `TEST_DATABASE_URL` (defaults to the local
//! docker-compose Postgres). A server can be `stop()`ed and a new one spawned
//! against the same database to exercise restart/persistence.
//!
//! [`YClient`] is a minimal Yjs client that speaks the Hocuspocus-V2 framing the
//! `hocuspocus-rs` engine uses, so two clients can edit and converge in-test.

#![allow(dead_code)]

use std::env;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use sqlx::{Executor, PgPool};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use uuid::Uuid;
use yrs::encoding::read::Read as _;
use yrs::encoding::write::Write as _;
use yrs::updates::decoder::{Decode, DecoderV1};
use yrs::updates::encoder::{Encode, Encoder, EncoderV1};
use yrs::{Doc, Map, MapRef, StateVector, Transact, Update};

use forge_sync::{app, run_migrations, AppState, Config, Rooms};

/// A small connection pool sized for tests (keeps parallel runs under Postgres'
/// connection limit). Runs migrations on first connect for the database.
async fn test_pool(url: &str) -> PgPool {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .connect(url)
        .await
        .expect("connect test db");
    run_migrations(&pool).await.expect("migrate");
    pool
}

const JWT_SECRET: &str = "integration-test-secret";

/// Ids and tokens for a freshly seeded workspace.
pub struct Seed {
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    /// Room name for the project document.
    pub room: String,
    /// A workspace member's token (authorized).
    pub member_token: String,
    /// A user who is *not* a member (should be rejected).
    pub outsider_token: String,
}

pub struct TestServer {
    pub addr: SocketAddr,
    pub pool: PgPool,
    pub db_url: String,
    pub seed: Seed,
    shutdown: Option<oneshot::Sender<()>>,
    handle: Option<JoinHandle<()>>,
}

impl TestServer {
    fn base_url() -> String {
        env::var("TEST_DATABASE_URL")
            .unwrap_or_else(|_| "postgres://forge:forge@localhost:5432/forge".to_string())
    }

    /// Create a fresh database, seed it, and start a server against it.
    pub async fn spawn() -> TestServer {
        let base = Self::base_url();
        // A 1-connection admin pool: just enough to CREATE DATABASE, so parallel
        // tests don't exhaust Postgres' connection limit.
        let admin = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&base)
            .await
            .expect("connect base db");
        let db_name = format!("forge_sync_test_{}", Uuid::new_v4().simple());
        admin
            .execute(format!(r#"CREATE DATABASE "{db_name}""#).as_str())
            .await
            .expect("create test db");
        admin.close().await;

        let (prefix, _old) = base.rsplit_once('/').expect("db url has a path");
        let db_url = format!("{prefix}/{db_name}");

        let pool = test_pool(&db_url).await;
        let seed = seed_workspace(&pool).await;

        let (addr, shutdown, handle) = serve(pool.clone()).await;
        TestServer {
            addr,
            pool,
            db_url,
            seed,
            shutdown: Some(shutdown),
            handle: Some(handle),
        }
    }

    /// Stop this server but leave its database intact, then start a brand-new
    /// server (fresh in-memory room registry) against the same database — i.e.
    /// a restart. State must come back from the persisted Yjs snapshot.
    pub async fn restart(mut self) -> TestServer {
        self.stop().await;
        let pool = test_pool(&self.db_url).await;
        let (addr, shutdown, handle) = serve(pool.clone()).await;
        TestServer {
            addr,
            pool,
            db_url: self.db_url.clone(),
            seed: Seed {
                workspace_id: self.seed.workspace_id,
                project_id: self.seed.project_id,
                room: self.seed.room.clone(),
                member_token: self.seed.member_token.clone(),
                outsider_token: self.seed.outsider_token.clone(),
            },
            shutdown: Some(shutdown),
            handle: Some(handle),
        }
    }

    async fn stop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(h) = self.handle.take() {
            let _ = h.await;
        }
    }

    /// Full ws URL for the seeded project with the given token.
    pub fn ws_url(&self, token: &str) -> String {
        format!(
            "ws://{}/sync?doc={}&token={}",
            self.addr, self.seed.room, token
        )
    }

    /// Attempt a bare WebSocket handshake; returns `Ok(())` on upgrade or the
    /// HTTP status code the server rejected with.
    pub async fn connect_status(&self, url: &str) -> Result<(), u16> {
        match tokio_tungstenite::connect_async(url).await {
            Ok((mut ws, _)) => {
                let _ = ws.close(None).await;
                Ok(())
            }
            Err(tokio_tungstenite::tungstenite::Error::Http(resp)) => Err(resp.status().as_u16()),
            Err(e) => panic!("unexpected ws error: {e:?}"),
        }
    }
}

async fn serve(pool: PgPool) -> (SocketAddr, oneshot::Sender<()>, JoinHandle<()>) {
    let config = Config {
        database_url: String::new(),
        jwt_secret: JWT_SECRET.to_string(),
        bind_addr: String::new(),
    };
    let rooms = Arc::new(Rooms::new());
    let state = AppState {
        pool,
        config,
        rooms,
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app(state))
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });
    (addr, tx, handle)
}

/// Insert a user, workspace+membership, project and two issues.
async fn seed_workspace(pool: &PgPool) -> Seed {
    let owner = insert_user(pool, "owner").await;
    let outsider = insert_user(pool, "outsider").await;

    let workspace_id: Uuid = sqlx::query_scalar(
        "INSERT INTO workspaces (name, slug, created_by) VALUES ('Acme', $1, $2) RETURNING id",
    )
    .bind(format!("acme-{}", Uuid::new_v4().simple()))
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO workspace_members (workspace_id, user_id, role) VALUES ($1, $2, 'owner')",
    )
    .bind(workspace_id)
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();

    let project_id: Uuid = sqlx::query_scalar(
        "INSERT INTO projects (workspace_id, name, created_by) VALUES ($1, 'Web', $2) RETURNING id",
    )
    .bind(workspace_id)
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();

    for (i, (title, key)) in [("A", "a0"), ("B", "a1")].into_iter().enumerate() {
        // `number` is a per-project sequential handle (Phase 5); seed it directly.
        sqlx::query(
            "INSERT INTO issues (project_id, number, title, created_by, order_key) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(project_id)
        .bind(i as i32 + 1)
        .bind(title)
        .bind(owner)
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
    }

    Seed {
        workspace_id,
        project_id,
        room: format!("project:{project_id}"),
        member_token: forge_api::auth::jwt::issue(owner, JWT_SECRET, 3600).unwrap(),
        outsider_token: forge_api::auth::jwt::issue(outsider, JWT_SECRET, 3600).unwrap(),
    }
}

async fn insert_user(pool: &PgPool, prefix: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO users (email, name) VALUES ($1, $2) RETURNING id")
        .bind(format!("{prefix}-{}@example.com", Uuid::new_v4().simple()))
        .bind(prefix)
        .fetch_one(pool)
        .await
        .unwrap()
}

// ---- Minimal Yjs client over the Hocuspocus-V2 protocol -------------------

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub struct YClient {
    ws: Ws,
    pub doc: Doc,
    room: String,
}

impl YClient {
    /// Connect, authenticate (via the URL), and pull the current document state.
    pub async fn connect(server: &TestServer, token: &str) -> YClient {
        Self::connect_raw(server.ws_url(token), server.seed.room.clone()).await
    }

    /// Connect from owned URL + room strings (no borrow of the server), so many
    /// clients can be driven from independent spawned tasks — used by the load
    /// test where one server fans out to a fleet of concurrent connections.
    pub async fn connect_raw(url: String, room: String) -> YClient {
        let (ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .expect("ws connect");
        let mut client = YClient {
            ws,
            doc: Doc::new(),
            room,
        };
        client.sync().await;
        client
    }

    /// Request and apply the full server state (and any in-flight updates).
    async fn sync(&mut self) {
        let sv = StateVector::default();
        let payload = encode_sync_step1(&sv);
        self.send(MSG_SYNC, &payload).await;
        // Drain for a short window, applying everything that arrives.
        let _ = self
            .recv_until(|doc| !issue_ids(doc).is_empty(), Duration::from_secs(2))
            .await;
    }

    /// Set an issue's `order_key` and broadcast the change.
    pub async fn set_order(&mut self, issue_id: &str, key: &str) {
        let update = {
            let issues = self.doc.get_or_insert_map(forge_sync::ydoc::ISSUES_MAP);
            let mut txn = self.doc.transact_mut();
            let m: MapRef = issues
                .get(&txn, issue_id)
                .expect("issue present")
                .cast()
                .expect("issue is a map");
            m.insert(&mut txn, "order_key", key.to_string());
            txn.encode_update_v1()
        };
        self.send(MSG_SYNC, &encode_sync_update(&update)).await;
    }

    /// Read an issue's `order_key` from the local document.
    pub fn order_of(&self, issue_id: &str) -> Option<String> {
        order_of(&self.doc, issue_id)
    }

    /// Receive until an issue reaches `expected` order_key (or timeout).
    pub async fn wait_order(&mut self, issue_id: &str, expected: &str, timeout: Duration) -> bool {
        let id = issue_id.to_string();
        let expected = expected.to_string();
        self.recv_until(
            move |doc| order_of(doc, &id).as_deref() == Some(expected.as_str()),
            timeout,
        )
        .await
    }

    /// Receive/apply messages until `pred` holds or `timeout` elapses.
    pub async fn recv_until<F: Fn(&Doc) -> bool>(&mut self, pred: F, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        if pred(&self.doc) {
            return true;
        }
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return pred(&self.doc);
            }
            match tokio::time::timeout(remaining, self.ws.next()).await {
                Ok(Some(Ok(Message::Binary(data)))) => {
                    self.apply_incoming(&data);
                    if pred(&self.doc) {
                        return true;
                    }
                }
                Ok(Some(Ok(_))) => {}
                Ok(Some(Err(_))) | Ok(None) => return pred(&self.doc),
                Err(_) => return pred(&self.doc),
            }
        }
    }

    fn apply_incoming(&mut self, data: &[u8]) {
        let Some((rest, _name)) = hocuspocus_rs::DocHandler::read_and_skip_doc_name(data) else {
            return;
        };
        if rest.is_empty() {
            return;
        }
        let msg_type = rest[0];
        if msg_type != MSG_SYNC {
            return; // ignore awareness/auth in tests
        }
        let mut dec = DecoderV1::from(&rest[1..]);
        while let Ok(tag) = dec.read_var::<u32>() {
            match tag {
                0 => {
                    // server SyncStep1 — ignore (we already requested full state)
                    if dec.read_buf().is_err() {
                        break;
                    }
                }
                1 | 2 => match dec.read_buf() {
                    Ok(update) if !update.is_empty() => {
                        if let Ok(u) = Update::decode_v1(update) {
                            let mut txn = self.doc.transact_mut();
                            txn.apply_update(u);
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                },
                _ => break,
            }
        }
    }

    async fn send(&mut self, msg_type: u8, payload: &[u8]) {
        let framed = frame(&self.room, msg_type, payload);
        self.ws.send(Message::binary(framed)).await.expect("send");
    }
}

// ---- protocol encoding (mirrors hocuspocus-rs) ----------------------------

const MSG_SYNC: u8 = 0;

fn frame(room: &str, msg_type: u8, payload: &[u8]) -> Vec<u8> {
    let mut enc = EncoderV1::new();
    enc.write_string(room);
    enc.write_var(msg_type as u32);
    let mut v = enc.to_vec();
    v.extend_from_slice(payload);
    v
}

fn encode_sync_step1(sv: &StateVector) -> Vec<u8> {
    let mut sv_enc = EncoderV1::new();
    sv.encode(&mut sv_enc);
    let sv_bytes = sv_enc.to_vec();
    let mut enc = EncoderV1::new();
    enc.write_var(0u32);
    enc.write_buf(&sv_bytes);
    enc.to_vec()
}

fn encode_sync_update(update: &[u8]) -> Vec<u8> {
    let mut enc = EncoderV1::new();
    enc.write_var(2u32);
    enc.write_buf(update);
    enc.to_vec()
}

fn order_of(doc: &Doc, issue_id: &str) -> Option<String> {
    let issues = doc.get_or_insert_map(forge_sync::ydoc::ISSUES_MAP);
    let txn = doc.transact();
    let m: MapRef = issues.get(&txn, issue_id)?.cast().ok()?;
    m.get_as::<_, String>(&txn, "order_key").ok()
}

fn issue_ids(doc: &Doc) -> Vec<String> {
    let issues = doc.get_or_insert_map(forge_sync::ydoc::ISSUES_MAP);
    let txn = doc.transact();
    issues.keys(&txn).map(|k| k.to_string()).collect()
}

/// Look up the durable `order_key` for an issue straight from Postgres.
pub async fn db_order_key(pool: &PgPool, issue_id: Uuid) -> String {
    sqlx::query_scalar("SELECT order_key FROM issues WHERE id = $1")
        .bind(issue_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// First/second seeded issue ids, ordered by their original key.
pub async fn issue_ids_in_db(pool: &PgPool, project_id: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM issues WHERE project_id = $1 ORDER BY order_key")
        .bind(project_id)
        .fetch_all(pool)
        .await
        .unwrap()
}
