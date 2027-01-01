-- Phase 3.3: resolve an opaque bearer token before user-scoped RLS context exists.
-- The function owner is reassigned by the reviewed out-of-band role provisioner
-- to uimate_auth_lookup, a NOLOGIN BYPASSRLS role with SELECT on only users/sessions.

CREATE OR REPLACE FUNCTION app.resolve_session(p_token text)
RETURNS TABLE (
    session_id uuid,
    user_id uuid,
    expires_at timestamptz
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog, app
AS $function$
    SELECT session.id, session.user_id, session.expires_at
    FROM app.user_sessions AS session
    JOIN app.users AS account ON account.id = session.user_id
    WHERE p_token IS NOT NULL
      AND octet_length(convert_to(p_token, 'UTF8')) BETWEEN 1 AND 256
      AND session.token_hash = sha256(convert_to(p_token, 'UTF8'))
      AND session.revoked_at IS NULL
      AND session.expires_at > statement_timestamp()
      AND account.status = 'active'
    LIMIT 1
$function$;

REVOKE ALL ON FUNCTION app.resolve_session(text) FROM PUBLIC;
