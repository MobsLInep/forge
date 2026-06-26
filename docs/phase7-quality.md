# Phase 7 — Production hardening: quality evidence

This document captures the three artefacts Phase 7 set out to produce — a
**coverage report**, a **load-test result**, and **security-lint output** — plus
how to reproduce each. See `SECURITY.md` and `THREAT_MODEL.md` for the security
posture they support.

## How to run everything locally

The backend tests need Postgres. Either use the docker-compose db, or a throwaway
instance:

```sh
docker run -d --name forge-test-pg -e POSTGRES_USER=forge -e POSTGRES_PASSWORD=forge \
  -e POSTGRES_DB=forge -p 5433:5432 postgres:16-alpine
export TEST_DATABASE_URL=postgres://forge:forge@localhost:5433/forge

cargo test --all                 # full suite (api + sync, incl. security + load)
cargo clippy --all-targets --all-features -- -D warnings   # security/quality lint
```

## 1. Coverage report (backend)

Source-based coverage via `llvm-tools` (the CI `Security → coverage` job uses
`cargo llvm-cov`). Headline for `forge-api`:

```
TOTAL: 73.1% lines (3477 lines, 934 missed), 71.2% functions, 72.7% regions
```

Coverage is concentrated on the security-critical and core paths:

| Area | File | Line cover |
| --- | --- | --- |
| JWT verification | `auth/jwt.rs` | 97% |
| Auth extractor + membership | `auth/mod.rs` | 98% |
| Rate limiting | `rate_limit.rs` | 94% |
| Telemetry | `telemetry.rs` | 100% |
| Issue lifecycle/CRUD | `routes/issues.rs` | 94% |
| Fractional ordering | `order.rs` | 100% |
| GitHub webhook handling | `github/mod.rs` | 76% |
| Webhook ref matching | `github/refs.rs` | 98% |
| Request middleware + router | `routes/mod.rs` | 98% |

Deliberately-low areas: `config.rs` (env parsing — tests build `Config`
directly), `auth/github.rs` (GitHub OAuth — requires a live GitHub, exercised
manually), and `routes/comments.rs` / `routes/labels.rs` (CRUD parallel to the
covered issue routes). None are on the multi-tenant isolation path.

Reproduce:

```sh
rm -rf target/coverage && mkdir -p target/coverage
RUSTFLAGS="-C instrument-coverage" \
LLVM_PROFILE_FILE="$PWD/target/coverage/cov-%p-%m.profraw" \
TEST_DATABASE_URL=postgres://forge:forge@localhost:5433/forge \
  cargo test -p forge-api
# merge + report with llvm-profdata / llvm-cov against the test binaries,
# or simply: cargo llvm-cov --workspace   (CI path)
```

## 2. Load-test result (sync server)

`services/sync/tests/load.rs` connects N concurrent Yjs clients to one project,
has a writer mutate an issue, and measures fan-out latency + convergence.
`FORGE_LOAD_CLIENTS` overrides N (default 50). Representative local run:

```
=== sync load test ===   (N=50)
converged                : 50/50
fan-out latency  avg     : 1.3 ms
fan-out latency  p50     : 1.1 ms
fan-out latency  p95     : 1.8 ms
fan-out latency  max     : 9.8 ms
time to full convergence : 10.1 ms

=== sync load test ===   (N=200)
converged                : 200/200
fan-out latency  p50     : 1.7 ms
fan-out latency  p95     : 5.4 ms
fan-out latency  max     : 6.2 ms
time to full convergence : 6.8 ms
```

**Convergence holds and fan-out stays sub-10ms into the low hundreds of clients
per project.** The limiting factor is topology, not latency: rooms live in one
process's memory and fan out over an in-process broadcast channel, so a project
is pinned to a single sync instance. **Where y/hub becomes necessary:** to run
more than one sync instance (horizontal scale / HA), or to serve a single
extremely-hot project beyond one box's connection budget, the per-room broadcast
must be replaced with Redis-stream pub/sub (the y/hub model) so any instance can
serve any room. Redis is already provisioned for this. Below that — a single
instance, hundreds of clients per project — the current design is sufficient.

Reproduce:

```sh
TEST_DATABASE_URL=postgres://forge:forge@localhost:5433/forge \
  cargo test -p forge-sync --test load -- --nocapture
FORGE_LOAD_CLIENTS=200 TEST_DATABASE_URL=... cargo test -p forge-sync --test load -- --nocapture
```

## 3. Security-lint output

`cargo clippy --all-targets --all-features -- -D warnings` is the Rust
security/quality gate (it flags unwrap-on-error, integer pitfalls, footguns) and
runs clean:

```
Checking forge-api v0.0.0
Checking forge-sync v0.0.0
Finished `dev` profile [...] in 3.45s
=== exit: 0 ===
```

Layered with it in CI (`.github/workflows/`):

- **`security.yml`** — `cargo audit` (Rust RUSTSEC advisories), `pnpm audit`
  (JS advisories, gating high/critical), and the `llvm-cov` coverage job above.
- **`codeql.yml`** — CodeQL static analysis for TypeScript + GitHub Actions.
- **`ci.yml`** — `clippy -D warnings`, `cargo test`, frontend lint/typecheck/test.
- **Dependabot** — weekly Cargo/npm/Actions/Docker updates + security PRs.

## 4. Dedicated security test suite

`services/api/tests/security.rs` (12 tests) asserts the cross-cutting guarantees:

- cross-workspace isolation under valid-token id substitution; issue↔project scoping,
- forged / expired / malformed JWT rejection,
- general + AI-specific rate limits, per-caller independence, `429` + `Retry-After`,
- opt-in PII-free `/metrics`; `x-request-id` correlation,
- webhook fail-closed (unknown repo `404`, unsigned `401`).

Plus `services/sync/tests/` for sync auth, convergence, persistence/reconciliation,
and load; and `services/api/tests/github.rs` for the signed-webhook rules.
