-- Preserve the original authentication time across session rotations so
-- sensitive account-linking operations can require a recent sign-in.

ALTER TABLE app.user_sessions
    ADD COLUMN authenticated_at timestamptz;

UPDATE app.user_sessions
   SET authenticated_at = created_at;

ALTER TABLE app.user_sessions
    ALTER COLUMN authenticated_at SET DEFAULT now(),
    ALTER COLUMN authenticated_at SET NOT NULL,
    ADD CONSTRAINT user_sessions_authentication_before_creation
        CHECK (authenticated_at <= created_at);

DROP FUNCTION app.resolve_session(text);

CREATE FUNCTION app.resolve_session(p_token text)
RETURNS TABLE (
    session_id uuid,
    user_id uuid,
    expires_at timestamptz,
    authenticated_at timestamptz
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog, app
AS $function$
    SELECT session.id, session.user_id, session.expires_at, session.authenticated_at
    FROM app.user_sessions AS session
    JOIN app.users AS account ON account.id = session.user_id
    WHERE p_token IS NOT NULL
      AND octet_length(convert_to(p_token, 'UTF8')) BETWEEN 1 AND 256
      AND session.token_hash = sha256(convert_to(p_token, 'UTF8'))
      AND session.revoked_at IS NULL
      AND session.expires_at > statement_timestamp()
      AND session.last_seen_at > statement_timestamp() - interval '14 days'
      AND session.authenticated_at <= statement_timestamp()
      AND account.status = 'active'
    LIMIT 1
$function$;

REVOKE ALL ON FUNCTION app.resolve_session(text) FROM PUBLIC;
