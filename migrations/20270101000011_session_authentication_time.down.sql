DROP FUNCTION IF EXISTS app.resolve_session(text);

ALTER TABLE app.user_sessions
    DROP CONSTRAINT IF EXISTS user_sessions_authentication_before_creation,
    DROP COLUMN IF EXISTS authenticated_at;

CREATE FUNCTION app.resolve_session(p_token text)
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
      AND session.last_seen_at > statement_timestamp() - interval '14 days'
      AND account.status = 'active'
    LIMIT 1
$function$;

REVOKE ALL ON FUNCTION app.resolve_session(text) FROM PUBLIC;
