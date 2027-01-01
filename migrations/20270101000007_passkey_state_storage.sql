-- Phase 3.4: persist WebAuthn ceremony state only on the server.
-- The serialization feature is enabled solely because state is stored in PostgreSQL;
-- it must never be placed in a browser cookie, local storage or client response.

ALTER TABLE app.webauthn_challenges
    ADD COLUMN state_payload jsonb NOT NULL
        CHECK (
            jsonb_typeof(state_payload) = 'object'
            AND octet_length(state_payload::text) <= 32768
        );

ALTER TABLE app.passkey_credentials
    ADD COLUMN credential_data jsonb NOT NULL
        CHECK (
            jsonb_typeof(credential_data) = 'object'
            AND octet_length(credential_data::text) <= 32768
        );

-- The complete, versioned webauthn-rs credential is the verification source of truth.
-- Remove duplicate projections that could drift from the cryptographic credential.
ALTER TABLE app.passkey_credentials
    DROP COLUMN public_key_cose,
    DROP COLUMN sign_count,
    DROP COLUMN transports,
    DROP COLUMN backup_eligible,
    DROP COLUMN backup_state;
