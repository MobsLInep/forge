-- Phase 1 — issues.
--
-- `order_key` is a LexoRank / fractional-index string: to reorder an issue we
-- only rewrite that one row's key to a value lexicographically between its new
-- neighbours, never renumbering the rest. The column uses the "C" collation so
-- Postgres orders it by raw byte value, matching the ASCII-ascending alphabet
-- the application generates keys from (see src/order.rs). This is the property
-- the realtime board (Phase 3) will lean on for cheap drag-and-drop reordering.

CREATE TYPE issue_status   AS ENUM ('backlog', 'todo', 'in_progress', 'done', 'canceled');
CREATE TYPE issue_priority AS ENUM ('none', 'low', 'medium', 'high', 'urgent');

CREATE TABLE issues (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id  UUID NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    description TEXT,
    status      issue_status   NOT NULL DEFAULT 'backlog',
    priority    issue_priority NOT NULL DEFAULT 'none',
    assignee_id UUID REFERENCES users (id) ON DELETE SET NULL,
    created_by  UUID NOT NULL REFERENCES users (id),
    order_key   TEXT COLLATE "C" NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Board/list reads are "all issues in a project, ordered" and "a single status
-- column, ordered" — this index serves both.
CREATE INDEX issues_project_order_idx ON issues (project_id, order_key);
CREATE INDEX issues_project_status_order_idx ON issues (project_id, status, order_key);
CREATE INDEX issues_assignee_idx ON issues (assignee_id);

CREATE TRIGGER issues_set_updated_at
    BEFORE UPDATE ON issues
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
