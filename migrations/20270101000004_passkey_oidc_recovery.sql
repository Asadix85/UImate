-- Phase 3: passkey, OIDC transaction and recovery-code persistence contracts.
-- Cryptographic ceremony verification remains in the application/provider adapters.

CREATE TABLE app.passkey_credentials (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    credential_id bytea NOT NULL UNIQUE
        CHECK (octet_length(credential_id) BETWEEN 1 AND 1024),
    public_key_cose bytea NOT NULL
        CHECK (octet_length(public_key_cose) BETWEEN 1 AND 4096),
    sign_count bigint NOT NULL DEFAULT 0 CHECK (sign_count >= 0),
    transports text[] NOT NULL DEFAULT '{}',
    backup_eligible boolean NOT NULL DEFAULT false,
    backup_state boolean NOT NULL DEFAULT false,
    nickname text CHECK (nickname IS NULL OR length(nickname) <= 80),
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    revoked_at timestamptz,
    CHECK (NOT backup_state OR backup_eligible),
    CHECK (revoked_at IS NULL OR revoked_at >= created_at)
);

CREATE INDEX passkey_credentials_active_by_user_idx
    ON app.passkey_credentials(user_id, created_at DESC)
    WHERE revoked_at IS NULL;

CREATE TABLE app.recovery_codes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    code_hash bytea NOT NULL UNIQUE CHECK (octet_length(code_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    used_at timestamptz,
    revoked_at timestamptz,
    CHECK (used_at IS NULL OR used_at >= created_at),
    CHECK (revoked_at IS NULL OR revoked_at >= created_at)
);

CREATE INDEX recovery_codes_active_by_user_idx
    ON app.recovery_codes(user_id, created_at)
    WHERE used_at IS NULL AND revoked_at IS NULL;

-- Ceremony challenges are hashed and short-lived. This system table is accessed
-- only by the authentication service, not through ordinary user-scoped routes.
CREATE TABLE app.webauthn_challenges (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid REFERENCES app.users(id) ON DELETE RESTRICT,
    challenge_hash bytea NOT NULL UNIQUE CHECK (octet_length(challenge_hash) = 32),
    ceremony text NOT NULL CHECK (ceremony IN ('registration', 'authentication')),
    origin text NOT NULL CHECK (length(origin) BETWEEN 8 AND 512),
    rp_id text NOT NULL CHECK (length(rp_id) BETWEEN 1 AND 253),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    CHECK (expires_at > created_at),
    CHECK (consumed_at IS NULL OR consumed_at >= created_at)
);

CREATE INDEX webauthn_challenges_expiry_idx
    ON app.webauthn_challenges(expires_at)
    WHERE consumed_at IS NULL;

-- Institution OIDC settings are server-managed. Client secrets are referenced
-- from a secret manager and are never stored in this table.
CREATE TABLE app.institution_sso_configs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    institution_id uuid NOT NULL REFERENCES app.institutions(id) ON DELETE RESTRICT,
    issuer_url text NOT NULL CHECK (length(issuer_url) BETWEEN 8 AND 2048),
    client_id text NOT NULL CHECK (length(client_id) BETWEEN 1 AND 255),
    client_secret_ref text NOT NULL CHECK (length(client_secret_ref) BETWEEN 1 AND 255),
    authorization_endpoint text NOT NULL CHECK (length(authorization_endpoint) BETWEEN 8 AND 2048),
    token_endpoint text NOT NULL CHECK (length(token_endpoint) BETWEEN 8 AND 2048),
    jwks_uri text NOT NULL CHECK (length(jwks_uri) BETWEEN 8 AND 2048),
    redirect_uri text NOT NULL CHECK (length(redirect_uri) BETWEEN 8 AND 2048),
    allowed_audiences text[] NOT NULL,
    config_version integer NOT NULL DEFAULT 1 CHECK (config_version > 0),
    enabled boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (institution_id, client_id),
    CHECK (cardinality(allowed_audiences) BETWEEN 1 AND 10)
);

-- OIDC state, nonce and PKCE verifier are single-use and short-lived. The PKCE
-- verifier is encrypted by the application before persistence; no raw verifier
-- or authorization code is stored.
CREATE TABLE app.oidc_auth_transactions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    sso_config_id uuid NOT NULL REFERENCES app.institution_sso_configs(id) ON DELETE RESTRICT,
    user_id uuid REFERENCES app.users(id) ON DELETE RESTRICT,
    state_hash bytea NOT NULL UNIQUE CHECK (octet_length(state_hash) = 32),
    nonce_hash bytea NOT NULL CHECK (octet_length(nonce_hash) = 32),
    pkce_verifier_ciphertext bytea NOT NULL
        CHECK (octet_length(pkce_verifier_ciphertext) BETWEEN 32 AND 2048),
    redirect_uri text NOT NULL CHECK (length(redirect_uri) BETWEEN 8 AND 2048),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    CHECK (expires_at > created_at),
    CHECK (consumed_at IS NULL OR consumed_at >= created_at)
);

CREATE INDEX oidc_auth_transactions_expiry_idx
    ON app.oidc_auth_transactions(expires_at)
    WHERE consumed_at IS NULL;

ALTER TABLE app.passkey_credentials ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.passkey_credentials FORCE ROW LEVEL SECURITY;
CREATE POLICY passkey_credentials_select_self ON app.passkey_credentials
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY passkey_credentials_insert_self ON app.passkey_credentials
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY passkey_credentials_update_self ON app.passkey_credentials
    FOR UPDATE USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.recovery_codes ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.recovery_codes FORCE ROW LEVEL SECURITY;
CREATE POLICY recovery_codes_select_self ON app.recovery_codes
    FOR SELECT USING (user_id = app.current_user_id());
CREATE POLICY recovery_codes_insert_self ON app.recovery_codes
    FOR INSERT WITH CHECK (user_id = app.current_user_id());
CREATE POLICY recovery_codes_update_self ON app.recovery_codes
    FOR UPDATE USING (user_id = app.current_user_id())
    WITH CHECK (user_id = app.current_user_id());

REVOKE ALL ON app.passkey_credentials, app.recovery_codes, app.webauthn_challenges,
    app.institution_sso_configs, app.oidc_auth_transactions FROM PUBLIC;
