-- Run with psql as the database owner/administrator.
-- Inject five distinct strong secrets from your secret manager as environment
-- variables. They are read with psql's getenv command, not exposed as CLI args:
-- export UIMATE_RUNTIME_PASSWORD='...'
-- export UIMATE_AUDIT_WRITER_PASSWORD='...'
-- export UIMATE_SECURITY_OPERATOR_PASSWORD='...'
-- export UIMATE_OUTBOX_WORKER_PASSWORD='...'
-- export UIMATE_JOB_SCHEDULER_PASSWORD='...'
-- psql "$DATABASE_URL" -f infra/ops/provision-identity-roles.sql
\set ON_ERROR_STOP on
\getenv runtime_password UIMATE_RUNTIME_PASSWORD
\getenv audit_writer_password UIMATE_AUDIT_WRITER_PASSWORD
\getenv security_operator_password UIMATE_SECURITY_OPERATOR_PASSWORD
\getenv outbox_worker_password UIMATE_OUTBOX_WORKER_PASSWORD
\getenv job_scheduler_password UIMATE_JOB_SCHEDULER_PASSWORD

-- Non-login SECURITY DEFINER owner. BYPASSRLS is isolated to this function owner;
-- the ordinary runtime role receives EXECUTE only, never membership or table SELECT.
SELECT 'CREATE ROLE uimate_auth_lookup NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION BYPASSRLS'
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_auth_lookup')
\gexec
ALTER ROLE uimate_auth_lookup NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION BYPASSRLS;

SELECT format(
    'CREATE ROLE uimate_runtime LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION',
    :'runtime_password'
)
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_runtime')
\gexec

SELECT format(
    'CREATE ROLE uimate_audit_writer LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION',
    :'audit_writer_password'
)
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_audit_writer')
\gexec

SELECT format(
    'CREATE ROLE uimate_outbox_worker LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS',
    :'outbox_worker_password'
)
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_outbox_worker')
\gexec

SELECT format(
    'CREATE ROLE uimate_job_scheduler LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS',
    :'job_scheduler_password'
)
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_job_scheduler')
\gexec

-- BYPASSRLS is intentionally isolated to this narrowly granted security pool.
-- Never grant this role to the ordinary runtime role or an end-user.
SELECT format(
    'CREATE ROLE uimate_security_operator LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION BYPASSRLS',
    :'security_operator_password'
)
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_security_operator')
\gexec

SELECT format('ALTER ROLE uimate_runtime LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION', :'runtime_password') \gexec
SELECT format('ALTER ROLE uimate_audit_writer LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS', :'audit_writer_password') \gexec
SELECT format('ALTER ROLE uimate_security_operator LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION BYPASSRLS', :'security_operator_password') \gexec
SELECT format('ALTER ROLE uimate_outbox_worker LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS', :'outbox_worker_password') \gexec
SELECT format('ALTER ROLE uimate_job_scheduler LOGIN PASSWORD %L NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS', :'job_scheduler_password') \gexec

-- Reset grants if this script is re-run; roles remain narrowly scoped.
REVOKE ALL PRIVILEGES ON ALL TABLES IN SCHEMA app
    FROM uimate_runtime, uimate_audit_writer, uimate_security_operator, uimate_outbox_worker, uimate_job_scheduler, uimate_auth_lookup;
REVOKE ALL ON FUNCTION app.current_user_id()
    FROM PUBLIC, uimate_runtime, uimate_audit_writer, uimate_security_operator;

SELECT format('GRANT CONNECT ON DATABASE %I TO uimate_runtime, uimate_audit_writer, uimate_security_operator, uimate_outbox_worker, uimate_job_scheduler', current_database()) \gexec

GRANT USAGE ON SCHEMA app TO uimate_runtime, uimate_audit_writer, uimate_security_operator, uimate_outbox_worker, uimate_job_scheduler;
GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_runtime;

-- The resolver owner can inspect only the two tables needed to authenticate an opaque token.
GRANT USAGE, CREATE ON SCHEMA app TO uimate_auth_lookup;
GRANT SELECT ON app.users, app.user_sessions, app.external_identities TO uimate_auth_lookup;
GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_auth_lookup;
GRANT INSERT ON app.user_sessions, app.security_event_outbox TO uimate_auth_lookup;
GRANT UPDATE (revoked_at) ON app.user_sessions TO uimate_auth_lookup;
ALTER FUNCTION app.resolve_session(text) OWNER TO uimate_auth_lookup;
ALTER FUNCTION app.issue_oidc_session(text, text, text, timestamptz) OWNER TO uimate_auth_lookup;
ALTER FUNCTION app.rotate_session(text, text, timestamptz, text) OWNER TO uimate_auth_lookup;
REVOKE CREATE ON SCHEMA app FROM uimate_auth_lookup;
REVOKE ALL ON FUNCTION app.resolve_session(text) FROM PUBLIC, uimate_runtime;
GRANT EXECUTE ON FUNCTION app.resolve_session(text) TO uimate_runtime;
REVOKE ALL ON FUNCTION app.issue_oidc_session(text, text, text, timestamptz) FROM PUBLIC, uimate_runtime;
GRANT EXECUTE ON FUNCTION app.issue_oidc_session(text, text, text, timestamptz) TO uimate_runtime;
REVOKE ALL ON FUNCTION app.rotate_session(text, text, timestamptz, text) FROM PUBLIC, uimate_runtime;
GRANT EXECUTE ON FUNCTION app.rotate_session(text, text, timestamptz, text) TO uimate_runtime;

-- Ordinary tenant-scoped runtime: no audit writes, role mutation, DDL or RLS bypass.
GRANT SELECT ON app.users, app.user_sessions, app.external_identities,
    app.account_link_challenges, app.role_assignments TO uimate_runtime;
GRANT SELECT, INSERT ON app.user_profiles TO uimate_runtime;
GRANT UPDATE (display_name, locale, timezone) ON app.user_profiles TO uimate_runtime;
GRANT INSERT, DELETE ON app.external_identities TO uimate_runtime;
GRANT INSERT ON app.account_link_challenges TO uimate_runtime;
GRANT UPDATE (consumed_at) ON app.account_link_challenges TO uimate_runtime;
GRANT INSERT ON app.user_sessions TO uimate_runtime;
-- Session state transitions enqueue audit events in the same DB transaction.
GRANT INSERT ON app.security_event_outbox TO uimate_runtime;
GRANT UPDATE (revoked_at, last_seen_at) ON app.user_sessions TO uimate_runtime;
GRANT SELECT ON app.institutions, app.connector_configs, app.institution_sso_configs TO uimate_runtime;
GRANT SELECT, INSERT ON app.passkey_credentials, app.recovery_codes TO uimate_runtime;
GRANT UPDATE (sign_count, transports, backup_eligible, backup_state, credential_data, last_used_at, revoked_at, nickname) ON app.passkey_credentials TO uimate_runtime;
GRANT UPDATE (used_at, revoked_at) ON app.recovery_codes TO uimate_runtime;
GRANT SELECT, INSERT ON app.webauthn_challenges, app.oidc_auth_transactions TO uimate_runtime;
GRANT UPDATE (consumed_at) ON app.webauthn_challenges TO uimate_runtime;
GRANT UPDATE (consumed_at, identity_linked_at) ON app.oidc_auth_transactions TO uimate_runtime;
GRANT SELECT, INSERT, UPDATE ON app.user_connector_accounts, app.sync_runs, app.sync_checkpoints, app.connector_records TO uimate_runtime;
GRANT SELECT, INSERT, UPDATE ON app.academic_courses, app.academic_assignments, app.manual_tasks, app.academic_announcements, app.academic_events TO uimate_runtime;
GRANT SELECT, INSERT ON app.academic_change_events TO uimate_runtime;

-- Audit writer: append only; no SELECT, UPDATE, DELETE, or RLS bypass.
GRANT INSERT ON app.audit_events TO uimate_audit_writer;
GRANT INSERT ON app.audit_delivery_receipts TO uimate_audit_writer;
GRANT SELECT ON app.security_event_outbox TO uimate_outbox_worker;
GRANT SELECT ON app.durable_jobs TO uimate_outbox_worker;
GRANT UPDATE (status, run_at, attempts, lease_token, leased_until, last_error_code, updated_at, completed_at) ON app.durable_jobs TO uimate_outbox_worker;
GRANT INSERT ON app.durable_jobs TO uimate_job_scheduler;
GRANT SELECT (id, dedupe_key) ON app.durable_jobs TO uimate_job_scheduler;
GRANT UPDATE (dedupe_key) ON app.durable_jobs TO uimate_job_scheduler;
GRANT UPDATE (available_at, attempts, locked_at, lease_token, delivered_at, dead_lettered_at, last_error_code) ON app.security_event_outbox TO uimate_outbox_worker;

-- Security operator: narrowly scoped cross-tenant role administration and audit.
GRANT SELECT ON app.users, app.role_assignments TO uimate_security_operator;
GRANT INSERT ON app.role_assignments TO uimate_security_operator;
GRANT UPDATE (revoked_at) ON app.role_assignments TO uimate_security_operator;
GRANT INSERT ON app.audit_events TO uimate_security_operator;
