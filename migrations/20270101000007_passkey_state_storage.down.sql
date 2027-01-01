ALTER TABLE app.passkey_credentials
    ADD COLUMN public_key_cose bytea,
    ADD COLUMN sign_count bigint NOT NULL DEFAULT 0,
    ADD COLUMN transports text[] NOT NULL DEFAULT '{}',
    ADD COLUMN backup_eligible boolean NOT NULL DEFAULT false,
    ADD COLUMN backup_state boolean NOT NULL DEFAULT false;

ALTER TABLE app.passkey_credentials
    DROP COLUMN credential_data;

ALTER TABLE app.webauthn_challenges
    DROP COLUMN state_payload;
