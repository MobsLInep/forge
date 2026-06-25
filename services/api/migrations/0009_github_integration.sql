-- Phase 5 — GitHub integration: close the loop so tickets update themselves.
--
-- A project links to one GitHub repo. Incoming webhooks (PRs, pushes) that
-- reference an issue by its ref (`forge-123`, configurable) drive the issue's
-- status automatically and append an activity-log entry linking the commit/PR.
--
-- We deliberately store **no GitHub access token**: the integration is
-- push-only (webhooks) and authenticated per-link with an HMAC secret, which is
-- the tightest possible scoping — a leaked link can forge events for one repo,
-- never call the GitHub API on the user's behalf.

CREATE TABLE github_links (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    -- One repo per project, and one project per repo: the webhook handler
    -- resolves an incoming event to exactly one link by repo full name.
    project_id     UUID NOT NULL UNIQUE REFERENCES projects (id) ON DELETE CASCADE,
    repo_full_name TEXT NOT NULL UNIQUE,
    -- Shared secret for X-Hub-Signature-256 HMAC verification. Per-link.
    webhook_secret TEXT NOT NULL,
    -- Configurable mapping. `{n}` in the pattern is the issue number; the rest
    -- is matched literally (case-insensitively). Default: `forge-123`.
    ref_pattern    TEXT NOT NULL DEFAULT 'forge-{n}',
    -- Which status a referenced issue moves to when a PR opens / a commit lands,
    -- and when a PR merges. Configurable so teams can map to their own columns.
    status_on_open issue_status NOT NULL DEFAULT 'in_progress',
    status_on_merge issue_status NOT NULL DEFAULT 'done',
    -- Append a Claude-written summary of what a merged PR changed.
    ai_summary     BOOLEAN NOT NULL DEFAULT true,
    created_by     UUID NOT NULL REFERENCES users (id),
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TRIGGER github_links_set_updated_at
    BEFORE UPDATE ON github_links
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Per-issue activity feed. The GitHub integration writes here when it links a
-- commit/PR or auto-transitions an issue; other producers (comments, manual
-- changes) can use it later. `dedup_key`, when set, makes reprocessing the same
-- logical event a no-op (defense-in-depth alongside delivery-level idempotency).
CREATE TABLE issue_activity (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_id   UUID NOT NULL REFERENCES issues (id) ON DELETE CASCADE,
    -- e.g. 'github_pr_opened', 'github_pr_merged', 'github_commit'.
    kind       TEXT NOT NULL,
    message    TEXT NOT NULL,
    -- Link to the commit/PR on GitHub.
    url        TEXT,
    actor      TEXT,
    metadata   JSONB NOT NULL DEFAULT '{}'::jsonb,
    dedup_key  TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX issue_activity_issue_idx ON issue_activity (issue_id, created_at DESC);
CREATE UNIQUE INDEX issue_activity_dedup_idx
    ON issue_activity (issue_id, dedup_key) WHERE dedup_key IS NOT NULL;

-- Webhook idempotency: GitHub delivers at-least-once and retries on non-2xx.
-- We record each X-GitHub-Delivery id and treat a repeat as an already-handled
-- no-op, so a retry never double-applies a transition or double-logs activity.
CREATE TABLE github_deliveries (
    delivery_id TEXT PRIMARY KEY,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
