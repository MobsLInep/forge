-- Phase 3 — Yjs document snapshots for the realtime sync server.
--
-- The realtime layer (services/sync) keeps each project's live board/issue
-- state as a Yjs CRDT document. This table is the document's *durable* binary
-- snapshot: it lets a Yjs document survive a sync-server restart and keep
-- merging correctly afterwards (a fresh CRDT doc could not reconcile with
-- clients that still hold history).
--
-- Source-of-truth split (see CLAUDE.md):
--   * the relational tables (issues, …) remain the durable record queried by
--     the REST API and list views;
--   * this `state` blob is the live editing/ordering layer; the sync server
--     writes the mutable issue fields back through to `issues` on settle.
--
-- `doc_name` is the room name, e.g. "project:<uuid>". The blob is an opaque
-- Yjs v1 update (`encode_state_as_update_v1`), so it is stored as BYTEA and
-- never interpreted by SQL.

CREATE TABLE yjs_documents (
    doc_name   TEXT PRIMARY KEY,
    state      BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TRIGGER yjs_documents_set_updated_at
    BEFORE UPDATE ON yjs_documents
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
