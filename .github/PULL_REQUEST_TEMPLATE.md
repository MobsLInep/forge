<!--
Thanks for contributing to forge! Keep PRs focused on one change.
The title becomes the squash-merge commit — use a conventional prefix:
feat: / fix: / docs: / test: / ci: / chore:  (optionally scoped, e.g. feat(api): …)
-->

## What & why

<!-- What does this change, and what problem does it solve? Link issues with "Closes #123". -->

Closes #

## Type of change

- [ ] 🐛 Bug fix
- [ ] ✨ Feature
- [ ] 📖 Docs
- [ ] 🧹 Refactor / chore
- [ ] 🔧 CI / infra

## How I verified it

<!-- Commands you ran, manual steps, screenshots / GIFs for UI changes. -->

## Checklist

- [ ] I read the relevant section of `CLAUDE.md` and stayed within the **locked
      stack** and the current **phase / scope** (no out-of-scope v1 features).
- [ ] I added or updated tests alongside the change.
- [ ] `pnpm lint && pnpm typecheck && pnpm test` pass.
- [ ] `cargo fmt --all -- --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test` pass (if I touched Rust).
- [ ] The web and desktop UI stay unified (no forked desktop UI; differences are feature-detected).
- [ ] I updated docs / `CHANGELOG.md` if this is user-facing.
