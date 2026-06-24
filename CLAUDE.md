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
- **Phase 3 — Realtime.** `services/sync` WebSocket server, Redis-backed presence/pub-sub, optimistic updates and conflict handling.
- **Phase 4 — AI-native.** Anthropic-powered assist (triage, summarize, draft), surfaced through the command palette.
- **Phase 5 — Desktop polish & release.** Tauri packaging, auto-update, native menus/shortcuts, signed builds.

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
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
docker compose up -d    # Postgres + Redis
```
