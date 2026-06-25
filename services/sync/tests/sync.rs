//! End-to-end tests for the realtime sync server over real WebSockets.
//!
//! Requires Postgres via `TEST_DATABASE_URL` (defaults to the docker-compose db,
//! matching the API integration tests). Each test gets an isolated database.

mod common;

use std::time::Duration;

use common::{db_order_key, issue_ids_in_db, TestServer, YClient};

const T: Duration = Duration::from_secs(3);

/// Two clients editing the same board converge to the same state, even when each
/// edits a *different* issue concurrently (the core CRDT property).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_clients_converge() {
    let server = TestServer::spawn().await;
    let ids = issue_ids_in_db(&server.pool, server.seed.project_id).await;
    let (a, b) = (ids[0].to_string(), ids[1].to_string());

    let mut c1 = YClient::connect(&server, &server.seed.member_token).await;
    let mut c2 = YClient::connect(&server, &server.seed.member_token).await;

    // Both clients start from the seeded relational state.
    assert_eq!(c1.order_of(&a).as_deref(), Some("a0"));
    assert_eq!(c2.order_of(&b).as_deref(), Some("a1"));

    // Concurrent edits to different issues.
    c1.set_order(&a, "a5").await;
    c2.set_order(&b, "a8").await;

    // Each must observe the other's change.
    assert!(c1.wait_order(&b, "a8", T).await, "c1 missed c2's edit");
    assert!(c2.wait_order(&a, "a5", T).await, "c2 missed c1's edit");

    // Converged: identical view on both sides.
    assert_eq!(c1.order_of(&a).as_deref(), Some("a5"));
    assert_eq!(c1.order_of(&b).as_deref(), Some("a8"));
    assert_eq!(c2.order_of(&a).as_deref(), Some("a5"));
    assert_eq!(c2.order_of(&b).as_deref(), Some("a8"));
}

/// A client that connects *after* edits have happened catches up to the current
/// state (server replays the live document, not the stale relational seed).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn late_client_catches_up() {
    let server = TestServer::spawn().await;
    let ids = issue_ids_in_db(&server.pool, server.seed.project_id).await;
    let a = ids[0].to_string();

    let mut c1 = YClient::connect(&server, &server.seed.member_token).await;
    c1.set_order(&a, "z9").await;
    // Let the server apply the update.
    assert!(c1.wait_order(&a, "z9", T).await);

    let late = YClient::connect(&server, &server.seed.member_token).await;
    assert_eq!(
        late.order_of(&a).as_deref(),
        Some("z9"),
        "late client should see the live value"
    );
}

/// A client that drops and reconnects catches back up to the latest state.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reconnecting_client_catches_up() {
    let server = TestServer::spawn().await;
    let ids = issue_ids_in_db(&server.pool, server.seed.project_id).await;
    let a = ids[0].to_string();

    let mut editor = YClient::connect(&server, &server.seed.member_token).await;
    let dropper = YClient::connect(&server, &server.seed.member_token).await;
    drop(dropper); // simulate a dropped connection

    editor.set_order(&a, "m4").await;
    assert!(editor.wait_order(&a, "m4", T).await);

    // Reconnect a fresh client (same as the dropped one coming back).
    let reconnected = YClient::connect(&server, &server.seed.member_token).await;
    assert_eq!(reconnected.order_of(&a).as_deref(), Some("m4"));
}

/// Connections are authorized: no token → 401, non-member → 403, member → ok.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn permission_denied_connections_are_rejected() {
    let server = TestServer::spawn().await;

    let no_token = format!("ws://{}/sync?doc={}", server.addr, server.seed.room);
    assert_eq!(server.connect_status(&no_token).await, Err(401));

    let outsider = server.ws_url(&server.seed.outsider_token);
    assert_eq!(server.connect_status(&outsider).await, Err(403));

    let bad_token = format!(
        "ws://{}/sync?doc={}&token=not-a-jwt",
        server.addr, server.seed.room
    );
    assert_eq!(server.connect_status(&bad_token).await, Err(401));

    let member = server.ws_url(&server.seed.member_token);
    assert_eq!(server.connect_status(&member).await, Ok(()));
}

/// Edits are written through to the relational record AND survive a restart:
/// after a debounce the snapshot + `issues` row reflect the change, and a new
/// server (fresh registry) rebuilds the document from the persisted snapshot.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn persists_and_survives_restart() {
    let server = TestServer::spawn().await;
    let ids = issue_ids_in_db(&server.pool, server.seed.project_id).await;
    let a = ids[0];
    let a_str = a.to_string();

    {
        let mut c1 = YClient::connect(&server, &server.seed.member_token).await;
        c1.set_order(&a_str, "kk").await;
        assert!(c1.wait_order(&a_str, "kk", T).await);
    }

    // Wait past the persistence debounce (600ms) + write-through.
    tokio::time::sleep(Duration::from_millis(1200)).await;

    // Snapshot stored…
    let snap_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM yjs_documents WHERE doc_name = $1")
            .bind(&server.seed.room)
            .fetch_one(&server.pool)
            .await
            .unwrap();
    assert_eq!(snap_count, 1, "a Yjs snapshot should be persisted");

    // …and written through to the durable record.
    assert_eq!(db_order_key(&server.pool, a).await, "kk");

    // Restart: a brand-new server with an empty room registry must rebuild the
    // document from the snapshot, so a client sees the persisted value.
    let server = server.restart().await;
    let fresh = YClient::connect(&server, &server.seed.member_token).await;
    assert_eq!(fresh.order_of(&a_str).as_deref(), Some("kk"));
}
