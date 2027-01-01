DROP TRIGGER IF EXISTS users_auth_state_transition_lock ON app.users;
DROP FUNCTION IF EXISTS app.lock_user_auth_state_transition();
DROP FUNCTION IF EXISTS app.issue_oidc_session(text, text, text, timestamptz);
DROP INDEX IF EXISTS app.institution_sso_configs_one_enabled_per_institution_idx;
