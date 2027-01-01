-- Keep session rotation atomic while preventing the runtime role from
-- choosing or resetting the original authentication timestamp.

CREATE OR REPLACE FUNCTION app.rotate_session(
    p_current_token text,
    p_next_token text,
    p_expires_at timestamptz,
    p_device_label text
)
RETURNS TABLE (session_id uuid)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = pg_catalog, app
SET row_security = off
AS $$
DECLARE
    v_user_id uuid;
    v_predecessor_id uuid;
    v_successor_id uuid;
    v_authenticated_at timestamptz;
BEGIN
    v_user_id := app.current_user_id();
    IF v_user_id IS NULL
        OR p_current_token IS NULL
        OR length(p_current_token) NOT BETWEEN 32 AND 256
        OR p_current_token !~ '^[A-Za-z0-9]+$'
        OR p_next_token IS NULL
        OR length(p_next_token) NOT BETWEEN 32 AND 256
        OR p_next_token !~ '^[A-Za-z0-9]+$'
        OR p_expires_at <= statement_timestamp()
        OR p_expires_at > statement_timestamp() + interval '30 days'
        OR (p_device_label IS NOT NULL AND length(p_device_label) > 100)
    THEN
        RETURN;
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(v_user_id::text, 0));
    IF NOT EXISTS (
        SELECT 1 FROM app.users AS account
         WHERE account.id = v_user_id AND account.status = 'active'
    ) THEN
        RETURN;
    END IF;

    UPDATE app.user_sessions
       SET revoked_at = statement_timestamp()
     WHERE user_id = v_user_id
       AND token_hash = sha256(convert_to(p_current_token, 'UTF8'))
       AND revoked_at IS NULL
       AND expires_at > statement_timestamp()
       AND last_seen_at > statement_timestamp() - interval '14 days'
    RETURNING id, authenticated_at
         INTO v_predecessor_id, v_authenticated_at;

    IF v_predecessor_id IS NULL THEN
        RETURN;
    END IF;

    INSERT INTO app.user_sessions
        (user_id, token_hash, expires_at, rotated_from_session_id, device_label, authenticated_at)
    VALUES (
        v_user_id,
        sha256(convert_to(p_next_token, 'UTF8')),
        p_expires_at,
        v_predecessor_id,
        p_device_label,
        v_authenticated_at
    )
    RETURNING id INTO v_successor_id;

    INSERT INTO app.security_event_outbox
        (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key)
    VALUES (
        'session.rotated',
        v_user_id,
        'user_session',
        v_successor_id::text,
        'success',
        jsonb_build_object(
            'predecessor_session_id', v_predecessor_id,
            'successor_session_id', v_successor_id
        ),
        'session.rotated:' || v_successor_id::text
    );

    RETURN QUERY SELECT v_successor_id;
END;
$$;

REVOKE ALL ON FUNCTION app.rotate_session(text, text, timestamptz, text) FROM PUBLIC;

        OR p_next_token IS NULL
        OR p_next_token !~ '^[A-Za-z0-9]{32,256}$'
        OR p_expires_at <= statement_timestamp()
        OR p_expires_at > statement_timestamp() + interval '30 days'
        OR (p_device_label IS NOT NULL AND length(p_device_label) > 100)
    THEN
        RETURN;
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(v_user_id::text, 0));
    IF NOT EXISTS (
        SELECT 1 FROM app.users AS account
         WHERE account.id = v_user_id AND account.status = 'active'
    ) THEN
        RETURN;
    END IF;

    UPDATE app.user_sessions
       SET revoked_at = statement_timestamp()
     WHERE user_id = v_user_id
       AND token_hash = sha256(convert_to(p_current_token, 'UTF8'))
       AND revoked_at IS NULL
       AND expires_at > statement_timestamp()
       AND last_seen_at > statement_timestamp() - interval '14 days'
    RETURNING id, authenticated_at
         INTO v_predecessor_id, v_authenticated_at;

    IF v_predecessor_id IS NULL THEN
        RETURN;
    END IF;

    INSERT INTO app.user_sessions
        (user_id, token_hash, expires_at, rotated_from_session_id, device_label, authenticated_at)
    VALUES (
        v_user_id,
        sha256(convert_to(p_next_token, 'UTF8')),
        p_expires_at,
        v_predecessor_id,
        p_device_label,
        v_authenticated_at
    )
    RETURNING id INTO v_successor_id;

    INSERT INTO app.security_event_outbox
        (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key)
    VALUES (
        'session.rotated',
        v_user_id,
        'user_session',
        v_successor_id::text,
        'success',
        jsonb_build_object(
            'predecessor_session_id', v_predecessor_id,
            'successor_session_id', v_successor_id
        ),
        'session.rotated:' || v_successor_id::text
    );

    RETURN QUERY SELECT v_successor_id;
END;
$$;

REVOKE ALL ON FUNCTION app.rotate_session(text, text, timestamptz, text) FROM PUBLIC;

        OR p_expires_at <= statement_timestamp()
        OR p_expires_at > statement_timestamp() + interval '30 days'
        OR (p_device_label IS NOT NULL AND length(p_device_label) > 100)
    THEN
        RETURN;
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(v_user_id::text, 0));
    IF NOT EXISTS (
        SELECT 1 FROM app.users AS account
         WHERE account.id = v_user_id AND account.status = 'active'
    ) THEN
        RETURN;
    END IF;

    UPDATE app.user_sessions
       SET revoked_at = statement_timestamp()
     WHERE user_id = v_user_id
       AND token_hash = sha256(convert_to(p_current_token, 'UTF8'))
       AND revoked_at IS NULL
       AND expires_at > statement_timestamp()
       AND last_seen_at > statement_timestamp() - interval '14 days'
    RETURNING id, authenticated_at
         INTO v_predecessor_id, v_authenticated_at;

    IF v_predecessor_id IS NULL THEN
        RETURN;
    END IF;

    INSERT INTO app.user_sessions
        (user_id, token_hash, expires_at, rotated_from_session_id, device_label, authenticated_at)
    VALUES (
        v_user_id,
        sha256(convert_to(p_next_token, 'UTF8')),
        p_expires_at,
        v_predecessor_id,
        p_device_label,
        v_authenticated_at
    )
    RETURNING id INTO v_successor_id;

    INSERT INTO app.security_event_outbox
        (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key)
    VALUES (
        'session.rotated',
        v_user_id,
        'user_session',
        v_successor_id::text,
        'success',
        jsonb_build_object(
            'predecessor_session_id', v_predecessor_id,
            'successor_session_id', v_successor_id
        ),
        'session.rotated:' || v_successor_id::text
    );

    RETURN QUERY SELECT v_successor_id;
END;
$$;

REVOKE ALL ON FUNCTION app.rotate_session(text, text, timestamptz, text) FROM PUBLIC;

        OR p_next_token IS NULL
        OR p_next_token !~ '^[A-Za-z0-9]{32,256}$'
        OR p_expires_at <= statement_timestamp()
        OR p_expires_at > statement_timestamp() + interval '30 days'
        OR (p_device_label IS NOT NULL AND length(p_device_label) > 100)
    THEN
        RETURN;
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(v_user_id::text, 0));
    IF NOT EXISTS (
        SELECT 1 FROM app.users AS account
         WHERE account.id = v_user_id AND account.status = 'active'
    ) THEN
        RETURN;
    END IF;

    UPDATE app.user_sessions
       SET revoked_at = statement_timestamp()
     WHERE user_id = v_user_id
       AND token_hash = sha256(convert_to(p_current_token, 'UTF8'))
       AND revoked_at IS NULL
       AND expires_at > statement_timestamp()
       AND last_seen_at > statement_timestamp() - interval '14 days'
    RETURNING id, authenticated_at
         INTO v_predecessor_id, v_authenticated_at;

    IF v_predecessor_id IS NULL THEN
        RETURN;
    END IF;

    INSERT INTO app.user_sessions
        (user_id, token_hash, expires_at, rotated_from_session_id, device_label, authenticated_at)
    VALUES (
        v_user_id,
        sha256(convert_to(p_next_token, 'UTF8')),
        p_expires_at,
        v_predecessor_id,
        p_device_label,
        v_authenticated_at
    )
    RETURNING id INTO v_successor_id;

    INSERT INTO app.security_event_outbox
        (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key)
    VALUES (
        'session.rotated',
        v_user_id,
        'user_session',
        v_successor_id::text,
        'success',
        jsonb_build_object(
            'predecessor_session_id', v_predecessor_id,
            'successor_session_id', v_successor_id
        ),
        'session.rotated:' || v_successor_id::text
    );

    RETURN QUERY SELECT v_successor_id;
END;
$$;

REVOKE ALL ON FUNCTION app.rotate_session(text, text, timestamptz, text) FROM PUBLIC;
