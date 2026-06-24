# @forge/web

The shared forge frontend — React + TypeScript + Vite + Tailwind, served as both
the web app and (unchanged) inside the Tauri desktop shell. Phase 2 builds the
product UI on top of the Phase 1 API: auth, a workspace/project sidebar, dense
list and kanban board views, an issue detail panel, a command palette, and a
global keyboard layer.

## Run

```sh
pnpm --filter @forge/web dev          # against the real API at :8080
VITE_FORGE_MOCK=1 pnpm --filter @forge/web dev   # offline, seeded demo data
```

`VITE_API_BASE_URL` overrides the API origin (defaults to `http://localhost:8080`).

## Mock mode

With `VITE_FORGE_MOCK=1`, the app runs against an in-memory client
(`src/lib/mockClient.ts`) that mirrors the backend's observable behaviour —
workspace-scoped CRUD, fractional-index ordering, labels and comments — and
persists to `localStorage`. It seeds a workspace, two projects, members, labels
and a dozen issues so every screen is populated. This is what the e2e flows and
offline screenshots run against; no Postgres required. Feature code only ever
talks to the `Api` interface, so the same UI runs against the real `ForgeClient`.

## Design language

forge uses a "tempered iron + forge-heat" system: a cool blue-grey dark chrome
with a functional heat ramp reserved for **priority** (the hotter the bar, the
more urgent — like glowing metal), and cool, monochrome glyphs for workflow
**status**. Type pairs Geist (UI) with JetBrains Mono (wordmark, refs, keycaps,
metadata). Tokens live in `tailwind.config.js` and `src/index.css`.

## Keyboard

`⌘/Ctrl-K` command palette · `?` shortcuts cheatsheet · `c` create · `j/k`
move selection · `↵` open · `s/p/a` edit status/priority/assignee · `x` delete ·
`b/l` board/list · `/` focus search.

## Tests

```sh
pnpm --filter @forge/web test          # Vitest unit + component tests
```

End-to-end flows (create / move / edit) live in `e2e/` with a Playwright config.
Playwright is intentionally not in the lockfile yet (so CI's `--frozen-lockfile`
install stays valid); add it, install browsers, then run:

```sh
pnpm --filter @forge/web add -D @playwright/test
pnpm --filter @forge/web exec playwright install --with-deps
pnpm --filter @forge/web test:e2e
```
