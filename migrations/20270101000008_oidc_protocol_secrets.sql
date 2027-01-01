-- The encrypted payload contains both the PKCE verifier and OIDC nonce.
-- Renaming prevents future code from treating it as a verifier-only ciphertext.

ALTER TABLE app.oidc_auth_transactions
    RENAME COLUMN pkce_verifier_ciphertext TO protocol_secrets_ciphertext;

ALTER TABLE app.oidc_auth_transactions
    RENAME CONSTRAINT oidc_auth_transactions_pkce_verifier_ciphertext_check
    TO oidc_auth_transactions_protocol_secrets_ciphertext_check;
