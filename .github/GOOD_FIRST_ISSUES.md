# Seeded good first issues

Five small, well-scoped tasks to make a great first contribution to forge. Each
is self-contained, mostly frontend, and shippable in an afternoon. Maintainers:
open these as issues (labelled `good first issue`) — e.g. with the GitHub CLI:

```sh
gh issue create --label "good first issue" --title "<title>" --body "<body>"
```

The label is linked from the README and CONTRIBUTING. Each issue below lists the
context, acceptance criteria, and where to start.

---

## 1. Copy an issue's link from the command palette

**Why:** Sharing an issue in chat means hand-copying the URL. A one-keystroke
"copy link" makes forge feel fast.

**Acceptance criteria**

- A "Copy issue link" command appears in the `⌘K` palette when an issue is
  selected/open, and on the issue detail panel.
- It copies the deep link (`/<wid>/<pid>/<iid>`, absolute URL) to the clipboard
  and shows a brief confirmation.
- Works in the browser and in the desktop app.

**Where to start:** `apps/web/src/components/CommandPalette.tsx`,
`apps/web/src/routes/ProjectView.tsx`, and the deep-link format in
`apps/web/src/lib/desktop.ts`.

**Good first issue · area: web · ~S**

---

## 2. Relative timestamps with an absolute-time tooltip

**Why:** Activity entries and issue metadata show raw timestamps. "2h ago" reads
faster, with the exact time on hover.

**Acceptance criteria**

- A small `formatRelative(date)` helper (`just now`, `5m`, `2h`, `3d`, then a
  date) with a unit test.
- Applied to the issue activity feed and issue created/updated times.
- The element's `title` (and an accessible label) shows the absolute timestamp.

**Where to start:** add `apps/web/src/lib/time.ts` (+ a Vitest test); use it in
the activity list and issue panel.

**Good first issue · area: web · ~S**

---

## 3. Friendly empty state for a project with no issues

**Why:** A brand-new project shows a blank board/list. A first-run empty state
should point the user at "Create issue" and "Brain-dump".

**Acceptance criteria**

- When a project has zero issues, both board and list views show an empty state
  with a one-line explainer and two CTAs: **Create issue** (`c`) and
  **Brain-dump to issues**.
- It disappears as soon as an issue exists. Covered by a component test.

**Where to start:** `apps/web/src/routes/ProjectView.tsx` and the board/list
components; reuse the brain-dump entry in `apps/web/src/components/ai/`.

**Good first issue · area: web · ~M**

---

## 4. Show the app version in an "About" affordance

**Why:** Bug reports ask for a version; users have no easy way to see it.

**Acceptance criteria**

- A small version string (from `package.json`, injected at build via Vite
  `define`) is visible — e.g. in the help overlay footer.
- In the desktop app, it also shows the Tauri app version.
- No layout shift; looks at home in the existing UI.

**Where to start:** `apps/web/vite.config.ts` (define `__APP_VERSION__`),
`apps/web/src/components/HelpOverlay.tsx`, and `apps/web/src/lib/desktop.ts` for
the Tauri version.

**Good first issue · area: web/desktop · ~S**

---

## 5. Remember the last-used view (board vs list) per project

**Why:** forge resets to the default view on every visit. Respecting the user's
last choice per project is a small, delightful touch.

**Acceptance criteria**

- Switching between board (`b`) and list (`l`) persists per project in
  `localStorage`.
- Re-opening a project restores its last view; a project never seen before uses
  the current default.
- A unit test around the persistence helper.

**Where to start:** `apps/web/src/routes/ProjectView.tsx` and the UI state in
`apps/web/src/lib/ui.tsx`.

**Good first issue · area: web · ~S**
