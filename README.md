<div align="center">

# forge

### The issue tracker for teams too small to have a project manager.

Brain-dump a mess of thoughts and forge turns it into triaged issues. Reorder a
board and your teammate's cursor moves in real time. It's keyboard-first, ships
as a web **and** desktop app from one codebase, and runs on your own machine in
three commands — with **no AI key required**.

<img src="docs/assets/forge-demo.gif" alt="A messy note becoming triaged issues, then two people editing a board live" width="820">

[![Release](https://img.shields.io/github/v/release/MobsLInep/forge?display_name=tag&sort=semver&color=f0641e&label=release)](https://github.com/MobsLInep/forge/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/MobsLInep/forge/ci.yml?branch=main&label=CI)](https://github.com/MobsLInep/forge/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](./LICENSE)
[![Built with Rust](https://img.shields.io/badge/backend-Rust-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri](https://img.shields.io/badge/desktop-Tauri%202-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)

**[Download desktop](#download)** · **[Quickstart](#quickstart-3-commands)** · **[Docs](./docs)** · **[Why forge](#why-forge)** · **[Roadmap](#roadmap)**

</div>

---

## Why forge

Jira and Linear are built for organizations that have a **project manager** —
someone to groom the backlog, set priorities, write the tickets, and chase
what's slipping. Small teams and solo devs don't have that person. So the
backlog rots, "tickets" live in your head and a Slack thread, and the tool
becomes overhead instead of leverage.

**forge is the absent-PM wedge.** It does the project-management busywork so a
3-person team doesn't need a fourth person to run the tool:

- **Brain-dump → issues.** Paste a messy note — "auth is flaky on safari, need
  dark mode before launch, export 500s on big projects" — and get back
  schema-validated issues with titles, priorities, labels and dependencies,
  which you review before anything is committed.
- **Smart triage.** Priority, label and assignee suggestions arrive as
  accept/reject chips, grounded against the people and labels that actually
  exist in your workspace.
- **What's at risk.** A grounded, one-paragraph read on what's slipping — every
  claim cites a real issue, never a hallucinated one.

The whole thing is **keyboard-first** (everything is a `⌘K` away), **fast**
(Rust backend, CRDT realtime), and **yours** (self-host in three commands, or
download the desktop app). AI runs **key-less by default** — a fallback chain of
free models ending in a deterministic offline mock — so it works the moment you
start it, no signup, no key, no cost.

## Quickstart (3 commands)

Self-host the full stack — API, realtime sync, web app, Postgres and Redis — on
one published origin. You need Docker and Docker Compose; nothing else.

```sh
git clone https://github.com/MobsLInep/forge && cd forge
sed "s|change-me-to-a-long-random-string|$(openssl rand -hex 32)|" .env.prod.example > .env.prod
docker compose -f docker-compose.prod.yml --env-file .env.prod up --build
```

Open **http://localhost:8088**, register the first user, and you're in. No AI key
needed. See [docs/deployment.md](./docs/deployment.md) to put it behind a domain
with TLS, or the [self-host quickstart](./docs/) for the annotated version.

> **Prefer the desktop app?** [Download](#download) a native build instead — same
> app, in its own window, with a tray icon and OS notifications.

## Download

Native desktop builds (the same frontend, in a Tauri 2 shell) are published to
[**GitHub Releases**](https://github.com/MobsLInep/forge/releases/latest):

[![macOS](<https://img.shields.io/badge/macOS-.dmg%20(universal)-000000?logo=apple&logoColor=white>)](https://github.com/MobsLInep/forge/releases/latest)
[![Windows](https://img.shields.io/badge/Windows-.msi%20/%20.exe-0078D6?logo=windows&logoColor=white)](https://github.com/MobsLInep/forge/releases/latest)
[![Linux](https://img.shields.io/badge/Linux-AppImage%20/%20.deb-FCC624?logo=linux&logoColor=black)](https://github.com/MobsLInep/forge/releases/latest)

The desktop app adds a system tray, native notifications for assignments and
@mentions, and `forge://` deep links — all feature-detected, so the web build is
byte-for-byte the same. See [docs/desktop-builds.md](./docs/desktop-builds.md).

## Features

- ⌨️ **Keyboard-first** — a `⌘K` command palette drives everything; `j`/`k` to
  move, `c` to create, `s`/`p`/`a` to set status/priority/assignee. Press `?`
  for the full cheatsheet.
- 🧠 **AI woven in, not bolted on** — brain-dump, triage and risk live in the
  palette and issue panel, all server-side, **key-less by default**.
- 🟢 **Realtime collaboration** — boards and issues are Yjs CRDTs; reorders and
  edits merge without conflicts, and you see who's editing what via live cursors
  and presence avatars.
- 🖥️ **Web + desktop from one frontend** — a single React codebase ships to the
  browser and to a native Tauri 2 window; differences are feature-detected, not
  forked.
- 🔗 **GitHub that updates your tickets** — link a repo and a PR or commit
  referencing `forge-123` moves the issue itself (open → in progress, merged →
  done), with an activity log and an optional AI summary of the merge.
- 🦀 **Rust backend** — Axum REST API + a CRDT sync server; Argon2 + JWT auth,
  per-caller rate limiting, structured logging, and PII-free opt-in telemetry.
- 📦 **Yours to run** — self-host the whole stack on a single origin (no CORS),
  or grab a signed desktop installer.

## How it's built

One shared frontend, two Rust services, Postgres + Redis, and a server-side AI
layer behind a provider seam:

<div align="center">
<img src="docs/assets/architecture.svg" alt="forge architecture: a shared React frontend (web + Tauri desktop) talks to a Rust API over REST and a Rust sync server over WebSockets; the API calls a server-side AI layer and GitHub webhooks drive issue status; Postgres and Redis back the services" width="820">
</div>

| Layer    | Choice                                                       |
| -------- | ------------------------------------------------------------ |
| Frontend | React 18 + TypeScript (strict), Vite, Tailwind, TanStack     |
| Desktop  | Tauri 2 (loads the same web build)                           |
| API      | Rust + Axum — auth, CRUD, GitHub webhooks, AI endpoints      |
| Realtime | Rust + Axum sync server (Yjs / Hocuspocus-V2 CRDT, presence) |
| Data     | Postgres (durable record + CRDT snapshots), Redis (cache)    |
| AI       | `AiProvider` seam → key-less free chain → deterministic mock |

Read the [architecture deep-dive](./docs/) or `CLAUDE.md` for the full picture,
including the realtime reconciliation model and the AI grounding rules.

## forge vs Jira vs Linear

For a small team without a PM, the question isn't "which has more features" — it's
"which one runs itself."

|                                    |          **forge**           |        Jira        |    Linear     |
| ---------------------------------- | :--------------------------: | :----------------: | :-----------: |
| Built for teams **without a PM**   | ✅ AI does triage & grooming |  ❌ assumes a PM   | ⚠️ still you  |
| Messy note → triaged issues        |         ✅ built-in          |         ❌         |      ❌       |
| AI works with **no key / no cost** | ✅ free chain + offline mock |   ❌ paid add-on   | ⚠️ paid tiers |
| **Self-host** your data            |        ✅ 3 commands         | ⚠️ Data Center $$$ | ❌ cloud only |
| Native **desktop** app             |       ✅ Win/mac/Linux       |         ❌         |      ✅       |
| **Keyboard-first**                 |    ✅ everything via `⌘K`    |         ❌         |      ✅       |
| Realtime multiplayer boards        |      ✅ CRDT + presence      |         ⚠️         |      ✅       |
| GitHub auto-updates tickets        | ✅ webhook, no token stored  |         ✅         |      ✅       |
| Open source (MIT)                  |              ✅              |         ❌         |      ❌       |
| Price                              |           **free**           |     $$ / user      |   $$ / user   |

Honest about scope: Jira and Linear have years of breadth — sprints, reporting,
dozens of integrations — that forge doesn't have **yet** (see the
[roadmap](#roadmap)). forge's bet is that a small team is better served by a fast,
self-running core than by a feature surface built for a PM you don't have.

## Roadmap

forge v0.1.0 is the launch of the core. Post-v1, in rough order:

- **Sprints / cycles** — time-boxed iterations with carry-over and a burndown.
- **Reporting** — velocity, cycle-time, and a lightweight "what shipped" digest.
- **More integrations** — Slack/Discord notifications, GitLab, and a webhook-out
  surface, beyond today's GitHub-status integration.
- **Saved views & filters** — shareable, per-workspace slices of the issue list.
- **Scale-out realtime** — the documented y/hub + Redis-stream fanout path, so
  rooms aren't pinned to a single sync instance.

Want one of these sooner? Up-vote or open an issue — and see the
[good first issues](https://github.com/MobsLInep/forge/labels/good%20first%20issue)
if you'd like to build it.

## Project layout

```
forge/
├── apps/web/         # the shared React frontend (web + desktop)
├── apps/desktop/     # Tauri 2 shell — loads the web build
├── apps/docs/        # the documentation site (Nextra)
├── services/api/     # Rust + Axum REST API (forge-api)
├── services/sync/    # Rust realtime CRDT server (forge-sync)
├── packages/shared/  # shared TypeScript types + API client
└── docs/             # guides, deployment, architecture, launch notes
```

## Contributing

forge is MIT-licensed and contributions are welcome. Start with
[CONTRIBUTING.md](./CONTRIBUTING.md), be kind per the
[Code of Conduct](./CODE_OF_CONDUCT.md), and pick up a
[**good first issue**](https://github.com/MobsLInep/forge/labels/good%20first%20issue).
Found a security issue? See [SECURITY.md](./SECURITY.md).

Local dev (not the prod stack):

```sh
pnpm install            # JS deps
docker compose up -d    # Postgres + Redis for dev
pnpm dev                # web app  → http://localhost:5173
cargo run -p forge-api  # REST API → http://localhost:8080
cargo run -p forge-sync # sync     → ws://localhost:8081/sync
```

## License

[MIT](./LICENSE) © forge contributors
