-- Phase 5 — human-readable, per-project issue numbers.
--
-- Issues are keyed by UUID internally, but people (and external systems like
-- GitHub commit messages and PR titles) need a short, stable handle: `forge-123`.
-- This migration gives every issue a per-project sequential `number`, so the
-- GitHub integration can resolve a reference like `forge-42` back to a real
-- issue.
--
-- The counter lives in its own table (`project_issue_seq`) rather than a column
-- on `projects`, so bumping it on each new issue doesn't touch the project row
-- (and its `updated_at` trigger). Allocation is a single race-safe UPSERT that
-- takes a row lock on conflict — see `routes/issues.rs::next_issue_number`.

ALTER TABLE issues ADD COLUMN number INTEGER;

CREATE TABLE project_issue_seq (
    project_id  UUID PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE,
    last_number INTEGER NOT NULL DEFAULT 0
);

-- Backfill: number existing issues per project in creation order, oldest = 1.
WITH numbered AS (
    SELECT id,
           row_number() OVER (PARTITION BY project_id ORDER BY created_at, id) AS n
    FROM issues
)
UPDATE issues SET number = numbered.n
FROM numbered
WHERE issues.id = numbered.id;

-- Seed the counters from the high-water mark of each project's backfilled rows.
INSERT INTO project_issue_seq (project_id, last_number)
SELECT project_id, max(number) FROM issues GROUP BY project_id;

ALTER TABLE issues ALTER COLUMN number SET NOT NULL;
ALTER TABLE issues ADD CONSTRAINT issues_project_number_key UNIQUE (project_id, number);
