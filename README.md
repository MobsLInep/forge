# forge

![status: under construction](https://img.shields.io/badge/status-under%20construction-orange)
![license: MIT](https://img.shields.io/badge/license-MIT-blue)

**forge** is an AI-native, keyboard-first work-management app for solo devs and small teams. It ships as both a web app and a native desktop app from a single shared frontend, backed by a Rust API and a real-time sync server — so your issues, projects, and notes stay fast, offline-friendly, and a Cmd-K away, with AI woven into the workflow instead of bolted on.

> ⚠️ **Under construction.** This is Phase 0 — scaffolding only. No product features yet. See [`CLAUDE.md`](./CLAUDE.md) for the architecture, locked stack, and phase plan.

## Stack

- **Frontend** (`apps/web`): React + TypeScript + Vite + Tailwind + TanStack Query/Router — serves both web and desktop.
- **Desktop** (`apps/desktop`): Tauri 2 shell loading the `apps/web` build.
- **API** (`services/api`): Rust + Axum REST API.
- **Sync** (`services/sync`): Rust real-time collaboration server.
- **Shared** (`packages/shared`): Shared TypeScript types and API client.

## Prerequisites

- **Node** ≥ 20 and **pnpm** ≥ 11 (`corepack enable`)
- **Rust** stable (`rustup` — install via <https://rustup.rs>)
- **Docker** + Docker Compose (for local Postgres + Redis)
- **Tauri (desktop) on Linux** also needs system libraries:
  ```sh
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev build-essential curl wget file libssl-dev libxdo-dev
  ```
  See <https://tauri.app/start/prerequisites/> for macOS/Windows.

## Quick start

```sh
# 1. Install JS deps
pnpm install

# 2. Copy env and bring up Postgres + Redis
cp .env.example .env
docker compose up -d

# 3. Run the web app (http://localhost:5173)
pnpm dev

# 4. Run the API health endpoint (http://localhost:8080/health)
cargo run -p forge-api

# 5. Run the desktop shell (loads the web app in a native window)
pnpm desktop:dev
```

## Verify commands

```sh
pnpm install                 # install workspace deps
pnpm lint                    # ESLint across JS/TS
pnpm typecheck               # tsc --noEmit
pnpm test                    # Vitest
pnpm build                   # build web + shared
cargo fmt --all -- --check   # Rust formatting
cargo clippy --all-targets --all-features -- -D warnings
cargo test                   # Rust tests
```

## License

[MIT](./LICENSE)
