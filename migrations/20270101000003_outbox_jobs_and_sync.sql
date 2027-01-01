-- Phase 3: durable security-event delivery and Phase 4 job/sync foundations.

ALTER TABLE app.audit_events
    ADD COLUMN source_outbox_id uuid;
CREATE UNIQUE INDEX audit_events_source_outbox_unique
    ON app.audit_events(source_outbox_id)
    WHERE source_outbox_id IS NOT NULL;

-- Receipt and audit insert commit atomically. The audit writer needs INSERT only;
-- it never needs SELECT access to audit history or RLS bypass.
CREATE TABLE app.audit_delivery_receipts (
    source_outbox_id uuid PRIMARY KEY,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE app.security_event_outbox (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    event_type text NOT NULL
        CHECK (event_type ~ '^[a-z][a-z0-9_.-]{2,119}$'),
    actor_user_id uuid REFERENCES app.users(id) ON DELETE RESTRICT,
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
    dedupe_key text NOT NULL UNIQUE
        CHECK (length(dedupe_key) BETWEEN 8 AND 200),
    created_at timestamptz NOT NULL DEFAULT now(),
    available_at timestamptz NOT NULL DEFAULT now(),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    max_attempts integer NOT NULL DEFAULT 12 CHECK (max_attempts BETWEEN 1 AND 50),
    locked_at timestamptz,
    lease_token uuid,
    delivered_at timestamptz,
    dead_lettered_at timestamptz,
    last_error_code text
        CHECK (last_error_code IS NULL OR length(last_error_code) <= 80),
    CHECK ((locked_at IS NULL) = (lease_token IS NULL)),
    CHECK (delivered_at IS NULL OR dead_lettered_at IS NULL),
    CHECK (delivered_at IS NULL OR locked_at IS NULL),
    CHECK (dead_lettered_at IS NULL OR locked_at IS NULL)
);

CREATE INDEX security_event_outbox_ready_idx
    ON app.security_event_outbox(available_at, created_at)
    WHERE delivered_at IS NULL AND dead_lettered_at IS NULL;

CREATE INDEX security_event_outbox_expired_lease_idx
    ON app.security_event_outbox(locked_at)
    WHERE locked_at IS NOT NULL AND delivered_at IS NULL;

-- Durable queue primitive for Phase 4 connector and sync jobs.
CREATE TABLE app.durable_jobs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    queue_name text NOT NULL
        CHECK (queue_name ~ '^[a-z][a-z0-9_.-]{1,63}$'),
    job_type text NOT NULL
        CHECK (job_type ~ '^[a-z][a-z0-9_.-]{2,119}$'),
    payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(payload) = 'object')
        CHECK (octet_length(payload::text) <= 32768),
    dedupe_key text NOT NULL UNIQUE
        CHECK (length(dedupe_key) BETWEEN 8 AND 200),
    status text NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'leased', 'succeeded', 'dead')),
    run_at timestamptz NOT NULL DEFAULT now(),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    max_attempts integer NOT NULL DEFAULT 8 CHECK (max_attempts BETWEEN 1 AND 50),
    lease_token uuid,
    leased_until timestamptz,
    last_error_code text
        CHECK (last_error_code IS NULL OR length(last_error_code) <= 80),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    completed_at timestamptz,
    CHECK ((status = 'leased') = (lease_token IS NOT NULL)),
    CHECK ((status = 'leased') = (leased_until IS NOT NULL)),
    CHECK ((status = 'succeeded') = (completed_at IS NOT NULL))
);

CREATE INDEX durable_jobs_claim_idx
    ON app.durable_jobs(queue_name, run_at, created_at)
    WHERE status = 'pending';
CREATE INDEX durable_jobs_expired_lease_idx
    ON app.durable_jobs(leased_until)
    WHERE status = 'leased';

-- Institution and connector configuration are server-managed. Secrets are not
-- stored in this JSON document; use a managed secret store for credentials.
CREATE TABLE app.institutions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    slug text NOT NULL UNIQUE
        CHECK (slug ~ '^[a-z0-9][a-z0-9-]{1,79}$'),
    display_name text NOT NULL
        CHECK (length(btrim(display_name)) BETWEEN 1 AND 160),
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'disabled')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE app.connector_configs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    institution_id uuid NOT NULL REFERENCES app.institutions(id) ON DELETE RESTRICT,
    connector_key text NOT NULL
        CHECK (connector_key ~ '^[a-z][a-z0-9_.-]{1,63}$'),
    config_version integer NOT NULL DEFAULT 1 CHECK (config_version > 0),
    public_config jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(public_config) = 'object')
        CHECK (octet_length(public_config::text) <= 16384),
    enabled boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (institution_id, connector_key)
);

CREATE TABLE app.user_connector_accounts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_config_id uuid NOT NULL REFERENCES app.connector_configs(id) ON DELETE RESTRICT,
    external_account_ref text NOT NULL
        CHECK (length(external_account_ref) BETWEEN 1 AND 255),
    status text NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'reauth_required', 'disabled')),
    linked_at timestamptz NOT NULL DEFAULT now(),
    last_verified_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, connector_config_id),
    UNIQUE (user_id, id),
    UNIQUE (connector_config_id, external_account_ref)
);

CREATE TABLE app.sync_runs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_account_id uuid NOT NULL REFERENCES app.user_connector_accounts(id) ON DELETE RESTRICT,
    status text NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'running', 'succeeded', 'partial', 'failed', 'cancelled')),
    requested_at timestamptz NOT NULL DEFAULT now(),
    started_at timestamptz,
    finished_at timestamptz,
    records_seen integer NOT NULL DEFAULT 0 CHECK (records_seen >= 0),
    records_created integer NOT NULL DEFAULT 0 CHECK (records_created >= 0),
    records_updated integer NOT NULL DEFAULT 0 CHECK (records_updated >= 0),
    records_unchanged integer NOT NULL DEFAULT 0 CHECK (records_unchanged >= 0),
    error_code text CHECK (error_code IS NULL OR length(error_code) <= 80),
    request_id uuid,
    CHECK (finished_at IS NULL OR started_at IS NOT NULL),
    CHECK (status NOT IN ('succeeded', 'partial', 'failed', 'cancelled') OR finished_at IS NOT NULL),
    UNIQUE (user_id, id),
    FOREIGN KEY (user_id, connector_account_id)
        REFERENCES app.user_connector_accounts(user_id, id)
);

CREATE INDEX sync_runs_recent_by_user_idx
    ON app.sync_runs(user_id, requested_at DESC);

CREATE TABLE app.sync_checkpoints (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_account_id uuid NOT NULL REFERENCES app.user_connector_accounts(id) ON DELETE RESTRICT,
    resource_type text NOT NULL
        CHECK (resource_type ~ '^[a-z][a-z0-9_.-]{1,63}$'),
    cursor jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(cursor) = 'object')
        CHECK (octet_length(cursor::text) <= 8192),
    last_successful_sync_at timestamptz,
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (connector_account_id, resource_type),
    FOREIGN KEY (user_id, connector_account_id)
        REFERENCES app.user_connector_accounts(user_id, id)
);

-- Durable normalized-envelope snapshots make upstream replay idempotent.
-- Domain-specific projections can be introduced later without losing source identity.
CREATE TABLE app.connector_records (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_account_id uuid NOT NULL REFERENCES app.user_connector_accounts(id) ON DELETE RESTRICT,
    resource_type text NOT NULL
        CHECK (resource_type IN ('courses', 'enrollments', 'assignments', 'announcements', 'schedule')),
    external_id text NOT NULL CHECK (length(external_id) BETWEEN 1 AND 255),
    source_revision text CHECK (source_revision IS NULL OR length(source_revision) <= 255),
    payload jsonb NOT NULL
        CHECK (jsonb_typeof(payload) = 'object')
        CHECK (octet_length(payload::text) <= 65536),
    first_seen_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (connector_account_id, resource_type, external_id),
    FOREIGN KEY (user_id, connector_account_id)
        REFERENCES app.user_connector_accounts(user_id, id)
);

CREATE INDEX connector_records_recent_by_user_idx
    ON app.connector_records(user_id, resource_type, updated_at DESC);

-- User-owned connector records retain the same forced-RLS default-deny rule.
ALTER TABLE app.user_connector_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.user_connector_accounts FORCE ROW LEVEL SECURITY;
CREATE POLICY user_connector_accounts_select_self ON app.user_connector_accounts
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY user_connector_accounts_insert_self ON app.user_connector_accounts
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY user_connector_accounts_update_self ON app.user_connector_accounts
    FOR UPDATE USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.sync_runs ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.sync_runs FORCE ROW LEVEL SECURITY;
CREATE POLICY sync_runs_select_self ON app.sync_runs
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY sync_runs_insert_self ON app.sync_runs
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY sync_runs_update_self ON app.sync_runs
    FOR UPDATE USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.sync_checkpoints ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.sync_checkpoints FORCE ROW LEVEL SECURITY;
CREATE POLICY sync_checkpoints_select_self ON app.sync_checkpoints
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY sync_checkpoints_insert_self ON app.sync_checkpoints
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY sync_checkpoints_update_self ON app.sync_checkpoints
    FOR UPDATE USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.connector_records ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.connector_records FORCE ROW LEVEL SECURITY;
CREATE POLICY connector_records_select_self ON app.connector_records
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY connector_records_insert_self ON app.connector_records
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY connector_records_update_self ON app.connector_records
    FOR UPDATE USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

REVOKE ALL ON app.audit_delivery_receipts, app.security_event_outbox, app.durable_jobs, app.institutions,
    app.connector_configs, app.user_connector_accounts, app.sync_runs,
    app.sync_checkpoints, app.connector_records FROM PUBLIC;
