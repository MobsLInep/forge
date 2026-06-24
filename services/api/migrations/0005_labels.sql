-- Phase 1 — labels and the issue ↔ label join table.
--
-- Labels are workspace-scoped (shared across all projects in a workspace) and
-- unique by name within a workspace. `issue_labels` is a plain many-to-many
-- join; both sides cascade so removing an issue or a label cleans up the link.

CREATE TABLE labels (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id UUID NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    color        TEXT NOT NULL DEFAULT '#6e7781',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (workspace_id, name)
);

CREATE INDEX labels_workspace_idx ON labels (workspace_id);

CREATE TABLE issue_labels (
    issue_id UUID NOT NULL REFERENCES issues (id) ON DELETE CASCADE,
    label_id UUID NOT NULL REFERENCES labels (id) ON DELETE CASCADE,
    PRIMARY KEY (issue_id, label_id)
);

CREATE INDEX issue_labels_label_idx ON issue_labels (label_id);
