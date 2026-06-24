-- Phase 1 — users and the shared updated_at trigger.
--
-- `gen_random_uuid()` is built into Postgres 13+ (core), so no extension is
-- required. Emails are stored already-lowercased by the application and kept
-- unique. `password_hash` is nullable so OAuth-only accounts can exist without
-- a local password; `github_id` links a user to a GitHub identity.

CREATE TABLE users (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email         TEXT NOT NULL UNIQUE,
    name          TEXT NOT NULL,
    password_hash TEXT,
    avatar_url    TEXT,
    github_id     BIGINT UNIQUE,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Bump updated_at on every UPDATE. Attached to each mutable table below so the
-- application never has to remember to set it.
CREATE OR REPLACE FUNCTION set_updated_at() RETURNS trigger AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER users_set_updated_at
    BEFORE UPDATE ON users
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
