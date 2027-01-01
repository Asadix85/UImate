-- Issue an OIDC session only for a previously linked, active external identity.
-- This narrow SECURITY DEFINER function is owned by uimate_auth_lookup; the runtime
-- role receives EXECUTE only and cannot read identities before authentication.

ALTER TABLE app.oidc_auth_transactions
    ADD COLUMN identity_linked_at timestamptz,
    ADD CONSTRAINT oidc_auth_transactions_linked_after_consumption
        CHECK (identity_linked_at IS NULL OR (consumed_at IS NOT NULL AND identity_linked_at >= consumed_at));

CREATE UNIQUE INDEX institution_sso_configs_one_enabled_per_institution_idx
    ON app.institution_sso_configs(institution_id)
    WHERE enabled;

CREATE OR REPLACE FUNCTION app.issue_oidc_session(
    p_provider text,
    p_subject text,
    p_session_token text,
    p_expires_at timestamptz
)
RETURNS TABLE (user_id uuid, session_id uuid)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = pg_catalog, app
SET row_security = off
AS $$
DECLARE
    v_user_id uuid;
    v_session_id uuid;
BEGIN
    IF p_provider IS NULL
        OR p_provider !~ '^[a-z0-9][a-z0-9._-]{1,63}$'
        OR p_subject IS NULL
        OR length(p_subject) NOT BETWEEN 1 AND 255
        OR p_subject ~ '[[:cntrl:]]'
        OR p_session_token IS NULL
        OR length(p_session_token) NOT BETWEEN 32 AND 256
        OR p_session_token !~ '^[A-Za-z0-9]+$'
        OR p_expires_at <= statement_timestamp()
        OR p_expires_at > statement_timestamp() + interval '30 days'
    THEN
        RAISE EXCEPTION USING ERRCODE = '22023', MESSAGE = 'invalid OIDC session request';
    END IF;

    SELECT identity.user_id
      INTO v_user_id
      FROM app.external_identities AS identity
     WHERE identity.provider = p_provider
       AND identity.provider_subject = p_subject;

    IF v_user_id IS NULL THEN
        RETURN;
    END IF;

    -- Serialize issuance with every account-status transition. The trigger below
    -- takes this same lock before a status update is applied.
    PERFORM pg_advisory_xact_lock(hashtextextended(v_user_id::text, 0));
    IF NOT EXISTS (
        SELECT 1 FROM app.users AS account
         WHERE account.id = v_user_id AND account.status = 'active'
    ) THEN
        RETURN;
    END IF;

    INSERT INTO app.user_sessions (user_id, token_hash, expires_at)
    VALUES (
        v_user_id,
        sha256(convert_to(p_session_token, 'UTF8')),
        p_expires_at
    )
    RETURNING id INTO v_session_id;

    INSERT INTO app.security_event_outbox
        (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key)
    VALUES
        (
            'oidc.authenticated',
            v_user_id,
            'user_session',
            v_session_id::text,
            'success',
            jsonb_build_object('authentication_method', 'oidc', 'provider', p_provider),
            'oidc.authenticated:' || v_session_id::text
        ),
        (
            'session.created',
            v_user_id,
            'user_session',
            v_session_id::text,
            'success',
            jsonb_build_object('session_id', v_session_id, 'authentication_method', 'oidc'),
            'session.created:' || v_session_id::text
        );

    RETURN QUERY SELECT v_user_id, v_session_id;
END;
$$;

REVOKE ALL ON FUNCTION app.issue_oidc_session(text, text, text, timestamptz) FROM PUBLIC;

-- Status changes and authentication issuance share a transaction-scoped lock,
-- preventing a suspension from racing a new OIDC session.
CREATE OR REPLACE FUNCTION app.lock_user_auth_state_transition()
RETURNS trigger
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, app
AS $$
BEGIN
    IF NEW.status IS DISTINCT FROM OLD.status THEN
        PERFORM pg_advisory_xact_lock(hashtextextended(OLD.id::text, 0));
    END IF;
    RETURN NEW;
END;
$$;

REVOKE ALL ON FUNCTION app.lock_user_auth_state_transition() FROM PUBLIC;

CREATE TRIGGER users_auth_state_transition_lock
BEFORE UPDATE OF status ON app.users
FOR EACH ROW
EXECUTE FUNCTION app.lock_user_auth_state_transition();

        OR p_expires_at <= statement_timestamp()
        OR p_expires_at > statement_timestamp() + interval '30 days'
    THEN
        RAISE EXCEPTION USING ERRCODE = '22023', MESSAGE = 'invalid OIDC session request';
    END IF;

    SELECT identity.user_id
      INTO v_user_id
      FROM app.external_identities AS identity
     WHERE identity.provider = p_provider
       AND identity.provider_subject = p_subject;

    IF v_user_id IS NULL THEN
        RETURN;
    END IF;

    -- Serialize issuance with every account-status transition. The trigger below
    -- takes this same lock before a status update is applied.
    PERFORM pg_advisory_xact_lock(hashtextextended(v_user_id::text, 0));
    IF NOT EXISTS (
        SELECT 1 FROM app.users AS account
         WHERE account.id = v_user_id AND account.status = 'active'
    ) THEN
        RETURN;
    END IF;

    INSERT INTO app.user_sessions (user_id, token_hash, expires_at)
    VALUES (
        v_user_id,
        sha256(convert_to(p_session_token, 'UTF8')),
        p_expires_at
    )
    RETURNING id INTO v_session_id;

    INSERT INTO app.security_event_outbox
        (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key)
    VALUES
        (
            'oidc.authenticated',
            v_user_id,
            'user_session',
            v_session_id::text,
            'success',
            jsonb_build_object('authentication_method', 'oidc', 'provider', p_provider),
            'oidc.authenticated:' || v_session_id::text
        ),
        (
            'session.created',
            v_user_id,
            'user_session',
            v_session_id::text,
            'success',
            jsonb_build_object('session_id', v_session_id, 'authentication_method', 'oidc'),
            'session.created:' || v_session_id::text
        );

    RETURN QUERY SELECT v_user_id, v_session_id;
END;
$$;

REVOKE ALL ON FUNCTION app.issue_oidc_session(text, text, text, timestamptz) FROM PUBLIC;

-- Status changes and authentication issuance share a transaction-scoped lock,
-- preventing a suspension from racing a new OIDC session.
CREATE OR REPLACE FUNCTION app.lock_user_auth_state_transition()
RETURNS trigger
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, app
AS $$
BEGIN
    IF NEW.status IS DISTINCT FROM OLD.status THEN
        PERFORM pg_advisory_xact_lock(hashtextextended(OLD.id::text, 0));
    END IF;
    RETURN NEW;
END;
$$;

REVOKE ALL ON FUNCTION app.lock_user_auth_state_transition() FROM PUBLIC;

CREATE TRIGGER users_auth_state_transition_lock
BEFORE UPDATE OF status ON app.users
FOR EACH ROW
EXECUTE FUNCTION app.lock_user_auth_state_transition();
