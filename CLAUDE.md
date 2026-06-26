# forge — architecture & working agreement

This file is the source of truth for how forge is built. Read it before starting work so sessions don't drift. If you change the architecture or stack, update this file in the same change.

## What forge is

An **AI-native, keyboard-first work-management app** for solo devs and small teams. One shared frontend ships as **both** a web app and a Tauri desktop app. A Rust backend provides a REST API and a real-time sync server. Think: fast issue/project tracking with a command palette and AI woven into the workflow.

## Monorepo layout

```
forge/
├── apps/
│   ├── web/         # React + TS + Vite + Tailwind + TanStack Query/Router.
│   │                #   The shared frontend — serves BOTH web and desktop.
│   └── desktop/     # Tauri 2 shell. Loads the apps/web build; no separate UI.
├── services/
│   ├── api/         # Rust + Axum REST API (crate: forge-api).
│   └── sync/        # Rust real-time collaboration server (crate: forge-sync).
├── packages/
│   └── shared/      # Shared TS types + API client (@forge/shared). Consumed by web.
├── Cargo.toml       # Rust workspace (members: services/*).
├── pnpm-workspace.yaml
└── docker-compose.yml  # Postgres + Redis for local dev.
```

**Key invariant:** `apps/desktop` never duplicates UI. It is a thin Tauri shell that renders the exact same `apps/web` build. Anything that must differ between web and desktop is feature-detected at runtime, not forked.

## Locked stack — do not swap without updating this file

| Layer            | Choice                                              |
| ---------------- | --------------------------------------------------- |
| Frontend         | React 18, TypeScript (strict), Vite                 |
| Styling          | Tailwind CSS                                         |
| Data/routing     | TanStack Query + TanStack Router                    |
| Desktop          | Tauri 2                                              |
| Backend          | Rust, Axum                                          |
| Database         | Postgres                                            |
| Realtime/cache   | Redis (pub/sub, presence) + WebSocket sync server  |
| Frontend tests   | Vitest                                              |
| Rust tooling     | cargo fmt, clippy (`-D warnings`), cargo test       |
| Lint/format (JS) | ESLint flat config + Prettier                       |
| Package managers | pnpm workspaces (JS), Cargo workspace (Rust)        |
| Runtimes         | Node ≥ 20, Rust stable                              |

## v1 scope boundary

**In scope for v1:** projects, issues/tasks, a keyboard-first command palette, real-time collaboration, GitHub OAuth sign-in, and AI assist (Anthropic). Web + desktop from one frontend.

**Out of scope for v1 (do not build until explicitly planned):** mobile/native apps, self-serve billing, plugin/extension marketplace, on-prem/self-host distribution, analytics dashboards, integrations beyond GitHub OAuth, multi-tenant org administration. Keep these out so the core stays sharp.

## Phase plan

- **Phase 0 — Scaffolding (done).** Monorepo, toolchains, CI, empty health endpoint, docker-compose, docs. No features. Everything green.
- **Phase 1 — Foundations (current).** DB schema + migrations, auth (GitHub OAuth + JWT), shared API client wired to a real `users`/`projects` endpoint, app shell with routing. _Backend slice landed:_ SQLx migrations (`services/api/migrations`), Argon2 + JWT auth with a workspace-scoping extractor, workspace-scoped CRUD for workspaces/projects/issues/labels/comments, fractional-index issue ordering (`src/order.rs`), shared TS types + client (`packages/shared`), and Postgres integration tests. The web app shell/routing is the remaining Phase 1 work. New backend deps (consistent with the locked stack): `sqlx`, `argon2`, `jsonwebtoken`, `reqwest`, `validator`. Integration tests need Postgres via `TEST_DATABASE_URL` (CI runs a `postgres:16` service; locally use the docker-compose db).
- **Phase 2 — Core work-management.** Projects, issues/tasks CRUD, list/board views, keyboard-first command palette.
- **Phase 3 — Realtime (done).** `services/sync` is a Rust + Axum WebSocket server speaking the Yjs / Hocuspocus-V2 protocol via the `hocuspocus-rs` crate; the web app collaborates through Yjs + `@hocuspocus/provider`. Live board/issue editing and ordering merge as CRDT changes, presence (live avatars + who's-editing) rides Yjs awareness, and the server persists to Postgres and writes through to the relational `issues` table. See **Realtime architecture** below. (Redis-backed fanout is the documented scale-up path, not yet built.)
- **Phase 4 — AI-native (done).** AI assist, all server-side (provider keys never reach the client), surfaced through the command palette and issue panel. Three features: **brain-dump → issues** (a messy note becomes schema-validated proposed issues with priority/labels/dependencies, reviewed before commit), **smart triage** (priority/labels/assignee suggestions as accept/reject chips), and **what's at risk** (a grounded summary of what's slipping). Everything sits behind the `AiProvider` trait (`services/api/src/ai`). The default runs **key-less**: a `FallbackProvider` fans out across five free models (Pollinations, g4f.dev, Ollama) with automatic failover, ending in a deterministic mock so the whole stack runs offline and CI runs key-free. An Anthropic key, if set, is prepended to the chain. See **AI architecture** below.
- **Phase 5 — GitHub integration (done) + desktop polish & release.** _GitHub
  integration landed:_ a project links to a repo and commits/PRs that reference an
  issue (`forge-123`, configurable) drive its status automatically — open PR /
  commit → in progress, merged PR → done — each with an activity-log entry linking
  the commit/PR and, optionally, a Claude summary of what a merged PR changed.
  Webhooks are HMAC-verified, idempotent on redelivery, and store no GitHub token.
  See **GitHub integration** below.
- **Phase 6 — Packaging & deploy (done).** Make forge installable and deployable
  everywhere. _Desktop:_ the Tauri shell now bundles for Windows (MSI/NSIS),
  macOS (.dmg, universal), and Linux (AppImage/deb), with system tray, native
  notifications (assignments/mentions), `forge://` deep links, and best-effort
  auto-update — all feature-detected so the web build is untouched. _SaaS:_
  `forge-api`/`forge-sync`/`forge-web` are containerized; `docker-compose.prod.yml`
  runs the full stack (single published origin, nginx reverse-proxies `/api` +
  `/sync`, no CORS), healthcheck-ordered. CI gains `release.yml` (signed cross-OS
  desktop artifacts → GitHub Release on tag) and `deploy.yml` (images → GHCR). See
  **Packaging & deploy** below and `docs/deployment.md` + `docs/desktop-builds.md`.
- **Phase 7 — Production hardening (done).** Make forge production-solid without
  new product features. _Backend coverage_ rose with a dedicated security suite
  (`services/api/tests/security.rs`): cross-workspace/cross-project isolation
  under valid-token id substitution, forged/expired/malformed JWT rejection,
  rate-limit behaviour, telemetry, and webhook fail-closed. _Hardening:_ a
  per-caller fixed-window **rate limiter** (`src/rate_limit.rs`: a general budget
  + a tighter AI budget, `429` + `Retry-After`, keyed by a *hash* of the token,
  config via `FORGE_RATE_LIMIT*`), **structured logging** with an `x-request-id`
  span per request (`routes::request_context`), and **opt-in, PII-free
  telemetry** at `/metrics` (`src/telemetry.rs`, hidden unless
  `FORGE_TELEMETRY=1`). _Sync load test_ (`services/sync/tests/load.rs`): N
  concurrent Yjs clients on one project, asserting convergence + sub-10ms fan-out
  into the low hundreds, documenting the single-instance ceiling where y/hub
  becomes necessary. _E2e:_ a real-stack multi-user Playwright happy path
  (`apps/web/e2e/multiuser.realstack.spec.ts` + `playwright.realstack.config.ts`,
  CI `e2e.yml`). _Supply chain & CI:_ `codeql.yml` (TS + Actions), `security.yml`
  (`cargo audit`, `pnpm audit`, `llvm-cov` coverage), and `.github/dependabot.yml`.
  _Docs:_ `SECURITY.md`, `THREAT_MODEL.md`, and `docs/phase7-quality.md`
  (coverage / load / lint evidence).

## Realtime architecture (Phase 3)

**Transport.** `services/sync` (crate `forge-sync`) serves one WebSocket endpoint,
`GET /sync?doc=project:<uuid>&token=<jwt>`. It wraps the `hocuspocus-rs`
`DocHandler` (the Yjs / Hocuspocus-V2 protocol engine + per-room broadcast hub)
and adds the two layers that crate leaves to the app: auth and Postgres
persistence. The web client connects with `@hocuspocus/provider` (see
`apps/web/src/lib/collab.ts`); `packages/shared` builds the URL (`projectSyncUrl`).

**Auth.** The provider sends its JWT as a protocol "Auth" message that the engine
only logs, so we authorize at the WebSocket *upgrade* instead, from the `token` +
`doc` query params (`services/sync/src/auth.rs`): verify the JWT (same secret as
`forge-api`, reusing `forge_api::auth::jwt`), then confirm the caller is a member
of the project's workspace. Non-members and unknown projects both get `403`.

**Document model.** One Yjs doc per project (room `project:<uuid>`). A root
`Y.Map "issues"` maps `issueId -> Y.Map { title, description, status, priority,
assignee_id, order_key }`. `order_key` reuses the Phase-1 fractional index
(`order.rs` / `order.ts`): a reorder rewrites only that field, and because each
drag computes a key *between* neighbours, two people reordering different cards
never clobber each other (CRDT last-writer-wins per field).

**Source of truth / reconciliation.**
- **Relational tables = durable record** for existence + immutable fields
  (labels, timestamps), queried by the REST API and list views. Creating and
  deleting issues still goes through REST; the client then reflects the change
  into the Yjs doc so peers see it live.
- **Yjs = the live editing/ordering layer.** On settle (debounced ~600ms +
  on shutdown) the sync server snapshots the doc to `yjs_documents` (so CRDT
  state survives a restart and keeps merging) **and writes the mutable issue
  fields through to `issues`** (`services/sync/src/{rooms,db}.rs`). A room loads
  from its snapshot if present, else seeds from the relational rows.

**Presence.** Yjs awareness (forwarded by the engine, no server state): each
client publishes `{ user, editingIssueId }`; the toolbar shows live avatars + a
connection-status dot, and board cards show who's editing them
(`apps/web/src/components/Presence.tsx`).

**Offline/mock mode.** With `VITE_FORGE_MOCK=1` (no sync server) `useCollabProject`
falls back to the Phase-2 REST mutations, so the e2e suite and offline
screenshots are unaffected (status shows "Offline").

**Scale-up path (not built): y/hub + Redis-stream fanout.** Today rooms live in
one process's memory and fan out via an in-process broadcast channel, so a given
project must be pinned to a single sync instance. To scale horizontally, replace
that per-room broadcast with shared pub/sub over Redis streams (the y/hub model):
each instance subscribes to a project's stream, publishes local updates to it,
and applies remote ones to its in-memory doc — turning the registry into a shared
bus so any instance can serve any room. Persistence/write-through stays as is.
Redis is already provisioned in `docker-compose.yml` (`REDIS_URL`) for this.

## AI architecture (Phase 4)

**All AI logic is server-side** in `services/api/src/ai`. The browser only ever
sends inputs and receives structured, validated results — any provider key stays
in the API process.

**Provider seam + key-less fallback chain.** Every feature talks to the
`AiProvider` trait (`ai/provider.rs`), never a backend directly. forge runs on
**free, key-less** models by default and survives any one of them being down via
a `FallbackProvider`: a prioritized list tried in order, falling through on the
first error. Implementations:
- `OpenAiCompatProvider` — a generic client for any OpenAI-compatible
  `chat/completions` endpoint (`{model, messages}` → `choices[0].message.content`).
  The default chain wires **five key-less models across three independent
  backends**: Pollinations (`openai`, `mistral`), g4f.dev (`gpt-4o-mini`,
  `deepseek-v3`), and a local Ollama (`llama3.2`, address via `OLLAMA_BASE_URL`).
  These don't support structured outputs, so the JSON schema is folded into the
  prompt and recovered with `extract_json` + `parse_with_retry`.
- `AnthropicProvider` — raw HTTP to `POST /v1/messages` (model `claude-opus-4-8`,
  structured outputs via `output_config.format`; there's no official Anthropic
  Rust SDK, so raw HTTP is correct). Only built — and *prepended* to the chain —
  when `ANTHROPIC_API_KEY` is set. Optional; the key never leaves the server.
- `MockProvider` — deterministic, grounded fixtures, **always last in the chain**
  so a request can never hard-fail (and dev/CI/offline need no network at all).

`AiEngine` wraps the chain with a small in-memory response cache and is built in
`AppState::new` from config. `FORGE_AI_OFFLINE=1` collapses the chain to just the
mock (fast + deterministic — the integration suite and CI set this). Because the
answering provider isn't known until the call returns, `complete` yields a
`Completion { text, provider }` and the `provider` reported to the UI names
whichever provider actually answered (`"pollinations"`, `"g4f"`, …, or `"mock"`).
The fallback behavior is unit-tested with stub providers (skip-on-failure,
short-circuit-on-success, fall-through-to-mock, order, all-fail-errors).

**Endpoints** (workspace-scoped, member-authorized, under
`/workspaces/:wid/projects/:pid/ai`): `POST .../brain-dump`, `POST .../triage`,
`POST .../risk`.

**Validation & grounding.** Brain-dump output is parsed with serde and validated
(non-empty issues, in-range dependency indices); on malformed output the model is
nudged once and retried, then a clean `502` rather than a leaked payload
(`ai/mod.rs::parse_with_retry`). Triage suggestions are grounded against the real
workspace — labels filtered to ones that exist, assignee confirmed a member
(`triage::ground`). Risk claims reference issues by short refs (`i1`, `i2`, …)
that map to real ids server-side; any ref the model invents is dropped and a
claim left without support is discarded (`risk::ground`), so a summary can never
cite a nonexistent issue. The grounding functions are pure and unit-tested.

**Client.** `@forge/shared` adds the AI types + `ForgeClient.brainDump/triage/risk`;
the `AiProvider` union is open-ended (`"mock" | "pollinations" | "g4f" | ...`) and
`AiBadge` shows "AI · demo" only for the mock, else "AI · <provider>". The web app
surfaces the features through the command palette (**Brain-dump to issues**,
**What's at risk?**) and the issue detail panel (triage chips):
`apps/web/src/components/ai/`. The offline mock (`VITE_FORGE_MOCK=1`) mirrors the
Rust mock provider so the whole flow works without a backend.

## GitHub integration (Phase 5)

**Goal: tickets that update themselves.** A project links to one GitHub repo;
commits and PRs that reference an issue drive its status and feed an activity
log. All server-side in `services/api/src/github`.

**Issue refs.** Issues now carry a per-project sequential `number` (migration
`0008`, allocated by a race-safe UPSERT on `project_issue_seq` in
`routes/issues.rs::next_issue_number`), so a human/commit can name one as
`forge-123`. The ref pattern is configurable per link (`{n}` = number); `refs.rs`
compiles it to a regex and extracts referenced numbers from PR titles, bodies,
branch names, and commit messages (pure + unit-tested).

**Linking + config.** `PUT /workspaces/:wid/projects/:pid/github` links a repo
(`owner/repo`) and mints a per-repo HMAC `webhook_secret`, returned **once** for
the user to paste into GitHub's webhook settings (plain reads omit it). The
status mapping is configurable: `status_on_open` (PR opened/reopened/commit →
*in progress* by default) and `status_on_merge` (merged PR → *done*), plus an
`ai_summary` toggle. `GET` returns the config; `DELETE` (owner-only) unlinks.

**Webhook.** `POST /github/webhook` is public — authenticated by signature, not a
bearer token. The handler (`github/mod.rs`):
1. reads the repo from the (unverified) body only to locate the link + secret;
2. **verifies `X-Hub-Signature-256`** (HMAC-SHA256 over the raw bytes, constant-
   time) and rejects a bad/forged signature with `401` before any side effect;
3. **dedupes on `X-GitHub-Delivery`** (`github_deliveries` table) so GitHub's
   at-least-once retries are no-ops; transitions are idempotent anyway;
4. classifies the event (`classify_pr`, pure/tested), resolves referenced issue
   numbers to real issues *in that project only* (an invented `forge-999` is
   ignored), updates each issue's status, and appends an `issue_activity` row
   (deduped per `(issue, dedup_key)`) linking the commit/PR.

**AI summary.** On a merged PR, when enabled, the PR's title/body/diff-stats
(all from the payload — **no GitHub API call, no token**) go through the existing
`AiEngine` (`AiFeature::Summary`, `github/ai_summary.rs`) and the one-paragraph
result is appended as a `github_pr_summary` activity entry. Best-effort: a
failure never fails the webhook. Offline/CI hit the deterministic mock arm.

**Token scoping.** The integration is push-only: forge stores **no GitHub access
token**, only the per-repo webhook secret. A leaked link can at worst forge
events for that one repo (and only with the secret) — it can never act on the
user's GitHub account.

**Activity feed.** `GET .../issues/:iid/activity` returns the per-issue log
(`issue_activity`), newest first. Shared client adds `getGithubLink` /
`putGithubLink` / `deleteGithubLink` / `listIssueActivity` and the
`GithubLink` / `IssueActivity` types. Covered by `services/api/tests/github.rs`
(signed PR-merge → done + linked activity + AI summary, idempotent redelivery,
forged-signature `401`, PR-open → in progress, unknown-ref ignored, ping).

## Packaging & deploy (Phase 6)

**Desktop bundling.** `apps/desktop/src-tauri/tauri.conf.json` bundles per OS —
Windows `msi`+`nsis`, macOS `app`+`dmg` (universal in CI), Linux `appimage`+`deb`
(deb depends on `libwebkit2gtk-4.1-0`, `libgtk-3-0`). Full icon set
(`.ico`/`.icns`/PNGs) lives in `src-tauri/icons/`. `createUpdaterArtifacts` is
**false** in the committed config so unsigned local builds never need a signing
key; the release workflow flips it on only when the key secret is present.

**Native features** (`src-tauri/src/lib.rs`, additive — the web UI never forks).
single-instance (first plugin) + deep-link register the `forge://` scheme and
forward URLs; a tray gives show / check-updates / quit; the updater checks on
startup and from the tray (best-effort, swallows errors). The JS half is
`apps/web/src/lib/desktop.ts`, which feature-detects Tauri via the global API
(`app.withGlobalTauri`) and no-ops in the browser: `notifyDesktop` raises OS
toasts (issue assigned to me; comment that @mentions me — `extractMentions`),
`initDesktopBridge` listens for `forge://deep-link` (parse `forge://issue/<wid>/
<pid>/<iid>` → navigate + open) and `forge://update-available`. Notification
permission is granted via the `notification:default` capability.

**Containers.** Three multi-stage Dockerfiles, all built from the **repo root**
context (api/sync share `Cargo.lock`; forge-sync depends on forge-api by path;
web is a pnpm workspace): `services/api/Dockerfile` + `services/sync/Dockerfile`
(Rust → `debian:bookworm-slim`, non-root, embedded migrations, `/health`
healthcheck) and `apps/web/Dockerfile` (Vite build on `node:22` → `nginx:alpine`).
Runtime queries (no `sqlx::query!` macros) mean no DB is needed at image-build
time. `API_BIND_ADDR` (new, default `127.0.0.1:8080`) is set to `0.0.0.0:8080` in
containers.

**Prod compose.** `docker-compose.prod.yml` (env from `.env.prod`, see
`.env.prod.example`) runs api+sync+web+Postgres+Redis. **Single published
origin:** only `forge-web` exposes a port; its nginx (`apps/web/nginx.conf`)
reverse-proxies `/api/` → api and `/sync` (WebSocket-upgraded) → sync, so there's
**no CORS surface** and TLS terminates once. The web image is origin-agnostic:
built with `VITE_API_BASE_URL=/api` and `VITE_SYNC_BASE_URL=auto` (collab.ts
derives `ws(s)://<host>/sync` at runtime — works behind any hostname/TLS without
a rebuild). Healthcheck-gated `depends_on` orders startup (postgres → api/sync →
web). One-command bring-up: `docker compose -f docker-compose.prod.yml --env-file
.env.prod up --build` → http://localhost:8088.

**CI/CD.** `.github/workflows/release.yml` (tag `v*`) builds the desktop app on
mac/win/linux via `tauri-action`, signs+notarizes when secrets are present (else
unsigned), and publishes installers to a GitHub Release.
`.github/workflows/deploy.yml` builds+pushes `forge-{api,sync,web}` images to
GHCR (`docker/build-push-action`, gha cache) on `main` and tags. Both degrade
gracefully without optional signing secrets. Docs: `docs/deployment.md`,
`docs/desktop-builds.md` (the latter documents code-signing costs honestly).

## Conventions

- **Ports (dev):** web `5173`, API `8080`, sync `8081`, Postgres `5432`, Redis `6379`.
- **Rust crates** are named `forge-*` and live under `services/`. The Cargo workspace root is the repo root.
- **TS packages** are scoped `@forge/*`.
- **Secrets** come from `.env` (see `.env.example`); never commit `.env`.
- **CI must stay green:** frontend lint + typecheck + test, and `cargo clippy -D warnings` + `cargo test`. Add a passing test alongside new code.
- Don't add product features during a scaffolding/infra task. Respect the current phase.

## Common commands

```sh
pnpm install            # install JS deps
pnpm dev                # web app at :5173
pnpm lint / typecheck / test / build
pnpm desktop:dev        # Tauri desktop shell
cargo run -p forge-api  # API health endpoint at :8080/health
cargo run -p forge-sync # realtime sync server at ws://:8081/sync
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
docker compose up -d    # Postgres + Redis (dev)
pnpm desktop:build      # build OS installers (needs webkit2gtk etc. — see docs/desktop-builds.md)

# Full prod stack (api + sync + web + Postgres + Redis), single origin at :8088:
cp .env.prod.example .env.prod   # then set JWT_SECRET
docker compose -f docker-compose.prod.yml --env-file .env.prod up --build
```
