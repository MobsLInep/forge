# Changelog

All notable changes to forge are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

- See the [roadmap](./README.md#roadmap): sprints/cycles, reporting, more
  integrations, saved views, and scale-out realtime.

## [0.1.0] — 2026-06-26

The first public release of forge — the issue tracker for teams too small to
have a project manager. One shared frontend ships as a web **and** desktop app,
backed by a Rust API and a realtime sync server, with AI woven in and **no AI
key required**.

### Added

**Core work-management**

- Workspaces, projects, and issues with workspace-scoped, member-authorized CRUD.
- Board and list views with fractional-index ordering (drag-to-reorder that
  merges cleanly between collaborators).
- Labels, comments, priorities, statuses, and assignees.
- A **keyboard-first `⌘K` command palette** and a `?` shortcut cheatsheet —
  create, navigate, and act on issues without leaving the keyboard.

**Auth**

- GitHub OAuth sign-in and Argon2 + JWT sessions, with a workspace-scoping
  request extractor.

**Realtime collaboration**

- `forge-sync`, a Rust + Axum server speaking the Yjs / Hocuspocus-V2 CRDT
  protocol: live board/issue editing and reordering that merge without conflicts.
- Presence — live cursors, "who's editing" indicators, and connection status —
  over Yjs awareness.
- Postgres write-through so CRDT state survives restarts and stays the durable
  record.

**AI-native assist (key-less by default)**

- **Brain-dump → issues**: a messy note becomes schema-validated proposed issues
  with priorities, labels and dependencies, reviewed before commit.
- **Smart triage**: priority/label/assignee suggestions as accept/reject chips,
  grounded against the real workspace.
- **What's at risk**: a grounded summary where every claim cites a real issue.
- A key-less `FallbackProvider` chain across free models (Pollinations, g4f,
  Ollama) ending in a deterministic offline mock — works offline, CI runs
  key-free. An Anthropic key, if set, is prepended and never leaves the server.

**GitHub integration**

- Link a repo so PRs/commits referencing `forge-123` drive issue status (open →
  in progress, merged → done), with an activity log and an optional AI summary
  of the merge. Webhooks are HMAC-verified, idempotent on redelivery, and store
  **no** GitHub token.

**Desktop & deploy**

- Tauri 2 desktop builds for Windows (MSI/NSIS), macOS (.dmg, universal) and
  Linux (AppImage/deb), with system tray, native notifications, `forge://` deep
  links, and best-effort auto-update — all feature-detected; the web build is
  untouched.
- Containerized API, sync and web; `docker-compose.prod.yml` runs the whole
  stack on a single published origin (nginx reverse-proxies `/api` + `/sync`, no
  CORS). One-command bring-up at `http://localhost:8088`.

**Production hardening**

- Per-caller fixed-window rate limiting (`429` + `Retry-After`, keyed by a hash
  of the token), structured logging with an `x-request-id` span, and opt-in,
  PII-free telemetry at `/metrics`.
- A dedicated security test suite (cross-workspace isolation, forged/expired JWT
  rejection, webhook fail-closed), a sync load test, and a real-stack multi-user
  Playwright happy path.
- Supply-chain CI: CodeQL, `cargo audit` / `pnpm audit`, coverage, and
  Dependabot. `SECURITY.md` and `THREAT_MODEL.md`.

**Docs & launch**

- A documentation site (`apps/docs`) — quickstart, concepts, guides, and an
  architecture page with a diagram.
- A polished landing README, issue/PR templates, Code of Conduct, contributing
  guide, seeded good-first-issues, and launch notes.

[Unreleased]: https://github.com/MobsLInep/forge/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/MobsLInep/forge/releases/tag/v0.1.0
