-- One-time, audited bootstrap of the first administrator.
-- Run only with the dedicated security-operator connection:
-- psql "$UIMATE_SECURITY_DATABASE_URL" -v bootstrap_user_id="<new-user-uuid>" \
--   -f infra/ops/bootstrap-first-admin.sql
\set ON_ERROR_STOP on
BEGIN;
DO $
BEGIN
    IF current_user <> 'uimate_security_operator' THEN
        RAISE EXCEPTION 'bootstrap must run as uimate_security_operator';
    END IF;
END
$;

SELECT (
    EXISTS (
        SELECT 1 FROM app.users
        WHERE id = :'bootstrap_user_id'::uuid AND status = 'active'
    )
    AND NOT EXISTS (
        SELECT 1 FROM app.role_assignments
        WHERE role_key = 'admin' AND revoked_at IS NULL
    )
) AS bootstrap_allowed
\gset

\if :bootstrap_allowed
    INSERT INTO app.role_assignments (user_id, role_key, granted_by_user_id)
    VALUES (:'bootstrap_user_id'::uuid, 'admin', NULL);

    INSERT INTO app.audit_events
        (actor_user_id, action, target_type, target_id, outcome, metadata)
    VALUES
        (NULL, 'security.role.bootstrap_grant', 'user',
         :'bootstrap_user_id', 'success', '{"role":"admin"}'::jsonb);
\else
    ROLLBACK;
    \echo 'Bootstrap refused: target must be active and no administrator may already exist.'
    \quit
\endif

COMMIT;
