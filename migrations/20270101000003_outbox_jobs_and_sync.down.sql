DROP TABLE IF EXISTS app.sync_checkpoints;
DROP TABLE IF EXISTS app.sync_runs;
DROP TABLE IF EXISTS app.user_connector_accounts;
DROP TABLE IF EXISTS app.connector_configs;
DROP TABLE IF EXISTS app.institutions;
DROP TABLE IF EXISTS app.durable_jobs;
DROP TABLE IF EXISTS app.security_event_outbox;
DROP INDEX IF EXISTS app.audit_events_source_outbox_unique;
ALTER TABLE app.audit_events DROP COLUMN IF EXISTS source_outbox_id;
