# Launch playbook

Where and how to launch forge v0.1.0. The goal of launch day isn't a vanity
spike — it's reaching the people who actually feel the pain: **small teams and
solo devs without a project manager**, and the self-host / Rust / Tauri crowds
who'll appreciate how it's built.

## The one-liner

> **forge — the issue tracker for teams too small to have a project manager.**
> Brain-dump a mess into triaged issues, edit boards together in real time,
> self-host in three commands, no AI key required. Web + desktop, Rust + Tauri,
> MIT.

Lead with the **wedge** (no-PM small teams), not the feature list. Every post
below is a remix of that sentence for its audience.

## Pre-launch checklist

- [ ] `v0.1.0` tagged; the release workflow built signed desktop installers for
      macOS/Windows/Linux and they're attached to the GitHub Release.
- [ ] The hero GIF (`docs/assets/forge-demo.gif`) renders on the README.
- [ ] `docker compose -f docker-compose.prod.yml … up` works from a clean clone
      in three commands (re-test on a fresh machine/VM).
- [ ] Docs site builds and deploys; links in the README resolve.
- [ ] Issue templates, CONTRIBUTING, CODE_OF_CONDUCT, and 5 `good first issue`s
      are live so first-time visitors have an on-ramp.
- [ ] A 60–90s screen recording (real app, not the GIF) for Product Hunt / X.
- [ ] You can be **online and responsive for ~4 hours** after posting — replies
      in the first hour decide the rest.

## Where to post

Order matters: start where critique is highest-signal (HN), fold the feedback in,
then widen.

### Show HN — `news.ycombinator.com`

- **Title:** `Show HN: Forge – issue tracker for teams too small to have a PM (Rust, self-hostable)`
- Post **Tue–Thu, ~8–10am ET**. First comment from you: the honest backstory
  (why you built it), the wedge, and the explicit scope (what it does _not_ do
  yet vs Jira/Linear). HN rewards candor and punishes marketing.
- Reply to **every** comment. Expect "why not just use GitHub Issues / Linear?"
  — answer with the no-PM wedge and the key-less AI, not defensiveness.

### r/selfhosted

- Angle: **own your tracker.** Lead with the 3-command compose, the single
  published origin (no CORS), no telemetry by default, and that AI runs key-less
  and offline. Include the desktop screenshot and the architecture diagram.
- Flair appropriately; mods dislike thin promo — make it a write-up, not a pitch.

### r/rust

- Angle: **how it's built.** Axum REST + a Yjs/Hocuspocus-V2 CRDT sync server in
  Rust, the `AiProvider` seam with a key-less fallback chain, fractional-index
  ordering, the sync load-test and single-instance ceiling. Link to the
  architecture page. Rustaceans want internals, not features.

### Tauri Discord (`#showcase`)

- Angle: **one frontend, web + desktop.** Show the feature-detected native layer
  — tray, notifications, `forge://` deep links, auto-update — over an untouched
  web build. Great place for early, friendly feedback and Tauri-specific tips.

### "Linear alternatives" / "open-source Jira alternatives" lists

- Submit to: `awesome-selfhosted` (Software Development → Project Management),
  `awesome-opensource-alternatives`, OpenAlternative, and similar curated lists.
  These are slow burns that drive durable, intent-qualified traffic.

### Product Hunt

- Launch **12:01am PT**; line up a short demo video, the GIF, 4–5 gallery
  screenshots, and the tagline. Rally a few people to be around at the start.
  Reply to every comment. Treat upvotes as a bonus, comments as the point.

### X / Bluesky / Mastodon (`#rustlang`, `#tauri`, `#buildinpublic`)

- A short thread: the GIF, the one-liner, the 3-command quickstart, the
  comparison table image, and a "what's next" (roadmap). Tag the Tauri/Rust
  communities. Pin it for launch week.

## Sequencing

| When         | Action                                                                           |
| ------------ | -------------------------------------------------------------------------------- |
| T-3 days     | Re-test the 3-command quickstart on a clean VM; finalize the demo video.         |
| T-1 day      | Schedule the Product Hunt launch; draft every post; warm up the Discord.         |
| Day 0, AM ET | **Show HN.** Be present for 4h. Fold feedback into the README.                   |
| Day 0–1      | r/selfhosted and r/rust (separate days; tailor each, don't cross-post verbatim). |
| Day 0        | Tauri Discord `#showcase`; the X/Mastodon thread.                                |
| Day 0        | Product Hunt (12:01am PT).                                                       |
| Week 1       | Submit to the alternatives / awesome lists; reply to issues fast.                |
| Week 2+      | Ship a visible roadmap item; post the follow-up ("you asked, we built X").       |

## Talking points (keep them honest)

- **The wedge:** built for teams _without_ a PM — AI does the triage and grooming
  a PM would, so a 3-person team doesn't need a fourth to run the tool.
- **No AI key, no cost:** a key-less free-model chain ending in an offline mock.
- **Yours:** self-host in 3 commands, or download the native app. MIT.
- **Honest scope:** Jira/Linear have sprints, reporting, and dozens of
  integrations forge doesn't — yet. Point at the [roadmap](../README.md#roadmap).
  Under-promise; the candor is part of the pitch.

## After launch

- Triage every issue within a day; thank first-time contributors by name.
- Turn the best questions into FAQ entries in the docs.
- Keep a public changelog (`CHANGELOG.md`) and announce each release where you
  launched.
