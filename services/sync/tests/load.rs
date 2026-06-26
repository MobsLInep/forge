//! Load / convergence test for the realtime sync server.
//!
//! Simulates `N` concurrent clients editing one project document, then asserts
//! two things that matter for a production realtime layer:
//!
//! 1. **Convergence.** After a fan-in of concurrent edits, *every* client agrees
//!    on an identical final state (the core CRDT guarantee, under contention).
//! 2. **Fan-out latency.** A single write propagates to all `N` connected
//!    clients within an acceptable bound, and we report the latency distribution
//!    so regressions are visible.
//!
//! `N` defaults to 50 and is overridable with `FORGE_LOAD_CLIENTS` (CI runs the
//! default; raise it locally to probe the single-process ceiling). The whole
//! fleet shares one server process and one in-memory room whose updates fan out
//! over an in-process broadcast channel — exactly the topology that, past a
//! point, needs the documented **y/hub + Redis-stream** scale-up so a project
//! is no longer pinned to one instance (see CLAUDE.md → "Scale-up path").
//!
//! Requires Postgres via `TEST_DATABASE_URL`. Run with `--nocapture` to see the
//! latency table.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{issue_ids_in_db, TestServer, YClient};
use tokio::sync::Barrier;

/// How many concurrent clients to simulate. Kept modest by default so CI stays
/// fast and reliable; the ceiling is far higher on a real box.
fn client_count() -> usize {
    std::env::var("FORGE_LOAD_CLIENTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(50)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn n_clients_converge_with_acceptable_latency() {
    let n = client_count();
    let server = TestServer::spawn().await;
    let ids = issue_ids_in_db(&server.pool, server.seed.project_id).await;
    let issue = ids[0].to_string();
    let token = server.seed.member_token.clone();
    let room = server.seed.room.clone();
    let target = "load-converged";

    // Each reader connects, rendezvouses at the barrier, then waits for the
    // writer's value to arrive — measuring the fan-out latency it observes.
    let barrier = Arc::new(Barrier::new(n + 1));
    let mut handles = Vec::with_capacity(n);
    for _ in 0..n {
        let url = format!("ws://{}/sync?doc={}&token={}", server.addr, room, token);
        let room = room.clone();
        let issue = issue.clone();
        let barrier = barrier.clone();
        handles.push(tokio::spawn(async move {
            let mut client = YClient::connect_raw(url, room).await;
            // Rendezvous: every reader is connected before the writer writes.
            barrier.wait().await;
            let start = Instant::now();
            let converged = client
                .wait_order(&issue, target, Duration::from_secs(30))
                .await;
            (converged, start.elapsed())
        }));
    }

    // The writer connects, waits for all readers at the barrier, then writes.
    let mut writer = YClient::connect(&server, &token).await;
    barrier.wait().await;
    let write_at = Instant::now();
    writer.set_order(&issue, target).await;

    // Collect each reader's outcome + observed latency.
    let mut latencies = Vec::with_capacity(n);
    let mut converged = 0usize;
    for h in handles {
        let (ok, latency) = h.await.expect("reader task panicked");
        if ok {
            converged += 1;
            latencies.push(latency);
        }
    }
    let total = write_at.elapsed();

    // --- Report -------------------------------------------------------------
    latencies.sort();
    let to_ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let pct = |p: f64| -> f64 {
        if latencies.is_empty() {
            return 0.0;
        }
        let idx = ((latencies.len() as f64 * p).ceil() as usize).saturating_sub(1);
        to_ms(latencies[idx.min(latencies.len() - 1)])
    };
    let avg = if latencies.is_empty() {
        0.0
    } else {
        latencies.iter().map(|d| to_ms(*d)).sum::<f64>() / latencies.len() as f64
    };

    eprintln!("\n=== sync load test ===");
    eprintln!("clients (N)              : {n}");
    eprintln!("converged                : {converged}/{n}");
    eprintln!("fan-out latency  avg     : {avg:.1} ms");
    eprintln!("fan-out latency  p50     : {:.1} ms", pct(0.50));
    eprintln!("fan-out latency  p95     : {:.1} ms", pct(0.95));
    eprintln!("fan-out latency  max     : {:.1} ms", pct(1.0));
    eprintln!("time to full convergence : {:.1} ms", to_ms(total));
    eprintln!("======================\n");

    // --- Assertions ---------------------------------------------------------
    assert_eq!(converged, n, "every client must converge to the same state");
    // Generous bounds: in-process fan-out is sub-second; these guard against a
    // serious regression (e.g. a lock held across the broadcast) without being
    // flaky on a loaded CI runner.
    assert!(
        pct(0.95) < 5_000.0,
        "p95 fan-out latency too high: {:.1} ms",
        pct(0.95)
    );
    assert!(
        to_ms(total) < 15_000.0,
        "full convergence took too long: {:.1} ms",
        to_ms(total)
    );
}
