# Contributing to forge

Thanks for wanting to help build forge — the issue tracker for teams too small to
have a project manager. This guide gets you from clone to a green pull request.

By participating you agree to our [Code of Conduct](./CODE_OF_CONDUCT.md).

## Ways to contribute

- 🐛 **Report a bug** — open a [Bug report](https://github.com/MobsLInep/forge/issues/new?template=bug_report.yml).
- 💡 **Propose a feature** — open a [Feature request](https://github.com/MobsLInep/forge/issues/new?template=feature_request.yml).
  Check the [roadmap](./README.md#roadmap) and the **v1 scope boundary** in
  [`CLAUDE.md`](./CLAUDE.md) first — some things are intentionally out of scope.
- 🧑‍💻 **Write code** — grab a
  [**good first issue**](https://github.com/MobsLInep/forge/labels/good%20first%20issue).
- 📖 **Improve the docs** — the site lives in [`apps/docs`](./apps/docs) and the
  guides in [`docs/`](./docs).
- 🔒 **Report a vulnerability** — privately, per [SECURITY.md](./SECURITY.md).

## Architecture first

`CLAUDE.md` is the source of truth for how forge is built — the monorepo layout,
the **locked stack** (don't swap a tool without updating that file), the phase
plan, and the realtime / AI / GitHub designs. Read the relevant section before
starting; it'll save you a redesign in review.

## Prerequisites

- **Node** ≥ 20 and **pnpm** ≥ 11 (`corepack enable`)
- **Rust** stable (install via <https://rustup.rs>)
- **Docker** + Docker Compose (local Postgres + Redis)
- Building the **desktop** app on Linux needs system libraries — see
  [docs/desktop-builds.md](./docs/desktop-builds.md).

## Local development

```sh
pnpm install                 # JS deps (pnpm workspaces)
cp .env.example .env         # local secrets — never commit .env
docker compose up -d         # Postgres + Redis

pnpm dev                     # web app   → http://localhost:5173
cargo run -p forge-api       # REST API  → http://localhost:8080
cargo run -p forge-sync      # sync      → ws://localhost:8081/sync
```

No backend handy? Run the frontend offline with `VITE_FORGE_MOCK=1 pnpm dev` —
mocked data and a mock AI provider, so the whole flow works without a server.

## Before you open a PR

CI must stay green. Run the same checks locally:

```sh
# JavaScript / TypeScript
pnpm lint
pnpm typecheck
pnpm test
pnpm format:check

# Rust
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

Rust integration tests need Postgres via `TEST_DATABASE_URL` (point it at the
docker-compose db). AI tests run offline by default (`FORGE_AI_OFFLINE=1`).

**Add a passing test alongside new code** — a unit test for pure logic, an
integration test for an endpoint or webhook.

## Pull request guidelines

- **Branch** off `main`; keep the PR focused on one change.
- **Commits** use a conventional-ish prefix matching this repo's history:
  `feat:`, `fix:`, `docs:`, `test:`, `ci:`, `chore:`, optionally scoped
  (`feat(api): …`). The PR title becomes the squash-merge commit, so make it
  describe the change.
- **Fill in the PR template** — what changed, why, and how you verified it.
- **Stay in phase / scope.** Don't add product features during an infra task,
  and don't build anything in the v1 out-of-scope list without it being planned.
- **Keep the web and desktop UI unified.** `apps/desktop` never forks the UI;
  anything platform-specific is feature-detected at runtime.

## Questions

Open a [discussion or issue](https://github.com/MobsLInep/forge/issues) — happy
to help you land your first change.
