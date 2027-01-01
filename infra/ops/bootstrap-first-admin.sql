-- One-time, audited bootstrap of the first administrator.
-- Run only as the dedicated security operator after provisioning:
-- psql "$UIMATE_SECURITY_DATABASE_URL" -v bootstrap_user_id="<new-user-uuid>" \
--   -f infra/ops/bootstrap-first-admin.sql
\set ON_ERROR_STOP on
BEGIN;
SET LOCAL ROLE uimate_security_operator;

INSERT INTO app.role_assignments (user_id, role_key, granted_by_user_id)
SELECT :'bootstrap_user_id'::uuid, 'admin', NULL
WHERE EXISTS (
    SELECT 1 FROM app.users
    WHERE id = :'bootstrap_user_id'::uuid AND status = 'active'
);

DO $$
BEGIN
    IF NOT FOUND THEN
        RAISE EXCEPTION 'bootstrap target must be an active user';
    END IF;
END
$$;

INSERT INTO app.audit_events
    (actor_user_id, action, target_type, target_id, outcome, metadata)
VALUES
    (NULL, 'security.role.bootstrap_grant', 'user',
     :'bootstrap_user_id', 'success', '{"role":"admin"}'::jsonb);

COMMIT;
