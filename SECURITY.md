# Security Policy

forge takes the security of the project and its users seriously. This document
covers how to report a vulnerability and the security properties the project
maintains. For the full attacker-oriented analysis, see
[`THREAT_MODEL.md`](./THREAT_MODEL.md).

## Reporting a vulnerability

**Please do not open a public issue for security problems.**

Report privately via GitHub's **[Report a vulnerability](../../security/advisories/new)**
(Security → Advisories) so we can triage and fix before disclosure.

Include, where possible:

- a description of the issue and its impact,
- the affected component (`forge-api`, `forge-sync`, `apps/web`, desktop shell, CI),
- steps to reproduce or a proof of concept,
- any suggested remediation.

We aim to acknowledge a report within **3 business days** and to provide a
remediation plan or fix timeline within **10 business days**. We'll credit
reporters who want acknowledgement once a fix ships.

## Supported versions

forge is pre-1.0 and ships from `main`. Security fixes land on `main` and in the
latest tagged release. Older tags are not separately patched.

## Security properties

These are the guarantees the codebase is built to uphold; the test suite
(`services/api/tests/security.rs`, `services/api/tests/github.rs`,
`services/sync/tests/`) and the threat model exercise them.

- **Authentication.** All non-public endpoints require a valid HS256 JWT
  (`auth/jwt.rs`); the `AuthUser` extractor rejects missing, malformed, expired,
  and foreign-signed tokens with `401` before any handler runs. WebSocket sync
  connections authenticate at the upgrade from the `token` query param.
- **Workspace isolation (multi-tenancy).** Every workspace-scoped route confirms
  the caller is a member (`membership` / `require_owner`) and that the resource
  belongs to the named workspace/project. A valid token for workspace A cannot
  read or mutate workspace B's data, even by substituting real ids into the path.
  Non-members get `403` (existence is never revealed).
- **Webhooks fail closed.** GitHub webhooks are verified by constant-time
  HMAC-SHA256 over the raw body (`github::verify_signature`); a missing/forged
  signature is rejected `401` before any side effect. Deliveries are idempotent
  on `X-GitHub-Delivery`. No GitHub access token is ever stored.
- **Secrets stay server-side.** AI provider keys, the JWT secret, and webhook
  secrets never reach the browser. The webhook secret is shown exactly once on
  link/regenerate and omitted from every subsequent read. Structured logs and
  the rate-limiter key callers by a **hash** of their token, never the token.
- **Rate limiting.** The API enforces a per-caller fixed-window limit, with a
  tighter budget on the expensive AI endpoints; over-limit callers get `429` +
  `Retry-After` (`rate_limit.rs`).
- **AI inputs are untrusted.** AI features are advisory and grounded: outputs are
  schema-validated and filtered against real workspace data (labels must exist,
  assignees must be members, risk claims must reference real issues). A model
  cannot cause a privileged action or invent entities. See
  [`THREAT_MODEL.md`](./THREAT_MODEL.md) § Prompt injection.
- **Telemetry is opt-in and PII-free.** `/metrics` is hidden unless
  `FORGE_TELEMETRY=1` and exposes only aggregate counters — no per-user,
  per-workspace, or per-request identifiers.

## Automated assurance

- **CI gates (`.github/workflows/`)**: `cargo clippy -D warnings`, `cargo test`,
  frontend lint/typecheck/test, and the Phase-7 security suite.
- **`security.yml`**: `cargo audit` (Rust advisories), `pnpm audit` (JS
  advisories, high/critical gating), and an `llvm-cov` coverage job.
- **`codeql.yml`**: CodeQL static analysis for TypeScript and GitHub Actions.
- **Dependabot** (`.github/dependabot.yml`): weekly dependency + base-image
  updates across Cargo, npm, Actions, and Docker, plus automatic security PRs.

## Operational guidance

- Set a strong, unique `JWT_SECRET`; rotating it invalidates all sessions.
- Terminate TLS at the single published origin (the web container's nginx
  reverse-proxies `/api` and `/sync`, so there is no CORS surface in production).
- Keep `FORGE_AI_OFFLINE` / provider configuration server-side; never embed keys
  in the web build.
- Never commit `.env*` files (they are git-ignored).
