-- Phase 2: identity, revocable sessions, external identity links, and user isolation.
-- Authentication provider choice and recovery policy remain outside this migration.

CREATE OR REPLACE FUNCTION app.current_user_id()
RETURNS uuid
LANGUAGE sql
STABLE
AS $$
    SELECT NULLIF(current_setting('app.user_id', true), '')::uuid
$$;

CREATE TABLE app.users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'suspended', 'deletion_pending', 'deleted')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE app.user_profiles (
    user_id uuid PRIMARY KEY REFERENCES app.users(id) ON DELETE RESTRICT,
    display_name text NOT NULL
        CHECK (length(btrim(display_name)) BETWEEN 1 AND 120),
    locale text NOT NULL DEFAULT 'fa-IR'
        CHECK (length(locale) BETWEEN 2 AND 35),
    timezone text NOT NULL DEFAULT 'UTC'
        CHECK (length(timezone) BETWEEN 1 AND 80),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE app.external_identities (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    provider text NOT NULL
        CHECK (provider ~ '^[a-z0-9][a-z0-9._-]{1,63}$'),
    provider_subject text NOT NULL
        CHECK (length(provider_subject) BETWEEN 1 AND 255),
    verified_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT external_identities_provider_subject_unique
        UNIQUE (provider, provider_subject),
    CONSTRAINT external_identities_user_provider_unique
        UNIQUE (user_id, provider)
);

CREATE TABLE app.user_sessions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    token_hash bytea NOT NULL UNIQUE
        CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    rotated_from_session_id uuid,
    device_label text
        CHECK (device_label IS NULL OR length(device_label) <= 100),
    CONSTRAINT user_sessions_expiry_after_creation
        CHECK (expires_at > created_at),
    CONSTRAINT user_sessions_revocation_after_creation
        CHECK (revoked_at IS NULL OR revoked_at >= created_at),
    CONSTRAINT user_sessions_user_id_id_unique
        UNIQUE (user_id, id),
    CONSTRAINT user_sessions_rotation_same_user_fk
        FOREIGN KEY (user_id, rotated_from_session_id)
        REFERENCES app.user_sessions(user_id, id)
);

CREATE INDEX user_sessions_active_by_user_idx
    ON app.user_sessions(user_id, expires_at)
    WHERE revoked_at IS NULL;

CREATE TABLE app.account_link_challenges (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    provider text NOT NULL
        CHECK (provider ~ '^[a-z0-9][a-z0-9._-]{1,63}$'),
    challenge_hash bytea NOT NULL
        CHECK (octet_length(challenge_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    CONSTRAINT account_link_challenges_provider_hash_unique
        UNIQUE (provider, challenge_hash),
    CONSTRAINT account_link_challenges_expiry_after_creation
        CHECK (expires_at > created_at),
    CONSTRAINT account_link_challenges_consumed_after_creation
        CHECK (consumed_at IS NULL OR consumed_at >= created_at)
);

CREATE INDEX account_link_challenges_pending_by_user_idx
    ON app.account_link_challenges(user_id, expires_at)
    WHERE consumed_at IS NULL;

CREATE TABLE app.role_assignments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    role_key text NOT NULL
        CHECK (role_key IN ('support_agent', 'admin')),
    granted_by_user_id uuid REFERENCES app.users(id) ON DELETE RESTRICT,
    granted_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    CHECK (revoked_at IS NULL OR revoked_at >= granted_at)
);

CREATE UNIQUE INDEX role_assignments_one_active_role_idx
    ON app.role_assignments(user_id, role_key)
    WHERE revoked_at IS NULL;

CREATE TABLE app.audit_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_user_id uuid REFERENCES app.users(id) ON DELETE RESTRICT,
    action text NOT NULL
        CHECK (length(action) BETWEEN 1 AND 120),
    target_type text
        CHECK (target_type IS NULL OR length(target_type) <= 80),
    target_id text
        CHECK (target_id IS NULL OR length(target_id) <= 255),
    outcome text NOT NULL
        CHECK (outcome IN ('success', 'denied', 'failure')),
    request_id uuid,
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(metadata) = 'object')
        CHECK (octet_length(metadata::text) <= 8192),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX audit_events_actor_created_idx
    ON app.audit_events(actor_user_id, created_at DESC);

-- User-owned data is default-deny when app.user_id is not set.
ALTER TABLE app.users ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.users FORCE ROW LEVEL SECURITY;
CREATE POLICY users_select_self ON app.users
    FOR SELECT USING (id = app.current_user_id());

ALTER TABLE app.user_profiles ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.user_profiles FORCE ROW LEVEL SECURITY;
CREATE POLICY user_profiles_select_self ON app.user_profiles
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY user_profiles_insert_self ON app.user_profiles
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY user_profiles_update_self ON app.user_profiles
    FOR UPDATE
    USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.external_identities ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.external_identities FORCE ROW LEVEL SECURITY;
CREATE POLICY external_identities_select_self ON app.external_identities
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY external_identities_insert_self ON app.external_identities
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY external_identities_delete_self ON app.external_identities
    FOR DELETE USING (user_id = app.current_user_id());

ALTER TABLE app.user_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.user_sessions FORCE ROW LEVEL SECURITY;
CREATE POLICY user_sessions_select_self ON app.user_sessions
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY user_sessions_insert_self ON app.user_sessions
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY user_sessions_update_self ON app.user_sessions
    FOR UPDATE
    USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.account_link_challenges ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.account_link_challenges FORCE ROW LEVEL SECURITY;
CREATE POLICY account_link_challenges_select_self ON app.account_link_challenges
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY account_link_challenges_insert_self ON app.account_link_challenges
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY account_link_challenges_update_self ON app.account_link_challenges
    FOR UPDATE
    USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

-- Privileged grants are readable by their owner but cannot be created or changed
-- through the ordinary user-scoped runtime path.
ALTER TABLE app.role_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.role_assignments FORCE ROW LEVEL SECURITY;
CREATE POLICY role_assignments_select_self ON app.role_assignments
    FOR SELECT USING (user_id = app.current_user_id());

-- Audit rows are readable by their actor. Runtime inserts are intentionally
-- reserved for a separately privileged audit-writer path.
ALTER TABLE app.audit_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.audit_events FORCE ROW LEVEL SECURITY;
CREATE POLICY audit_events_select_actor ON app.audit_events
    FOR SELECT USING (actor_user_id = app.current_user_id());
