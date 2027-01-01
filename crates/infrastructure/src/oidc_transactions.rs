//! Encrypted, single-use persistence for institutional OIDC transactions.

#![forbid(unsafe_code)]

use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::oidc::OidcAuthorizationStart;

/// Opaque OIDC transaction persistence failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OidcTransactionError;

impl std::fmt::Display for OidcTransactionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("OIDC transaction operation failed")
    }
}
impl std::error::Error for OidcTransactionError {}

/// Secrets recovered only after a valid state has been atomically consumed.
pub struct OidcTransactionGrant {
    /// Institution SSO configuration that initiated the flow.
    pub sso_config_id: Uuid,
    /// Present for account-linking; absent for an institution sign-in flow.
    pub user_id: Option<Uuid>,
    pkce_verifier: String,
    nonce: String,
}

impl OidcTransactionGrant {
    /// Returns the PKCE verifier for the token exchange.
    #[must_use]
    pub fn pkce_verifier(&self) -> &str {
        &self.pkce_verifier
    }

    /// Returns the OIDC nonce for ID-token validation.
    #[must_use]
    pub fn nonce(&self) -> &str {
        &self.nonce
    }
}

impl std::fmt::Debug for OidcTransactionGrant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OidcTransactionGrant")
            .field("sso_config_id", &self.sso_config_id)
            .field("user_id", &self.user_id)
            .field("pkce_verifier", &"[REDACTED]")
            .field("nonce", &"[REDACTED]")
            .finish()
    }
}

#[derive(Serialize, Deserialize)]
struct OidcProtocolSecrets {
    pkce_verifier: String,
    nonce: String,
}

/// PostgreSQL-backed OIDC transaction store with authenticated encryption.
pub struct PgOidcTransactionRepository {
    pool: PgPool,
    key: [u8; 32],
}

impl PgOidcTransactionRepository {
    /// Creates a repository from a 32-byte key loaded from a secret manager.
    ///
    /// The key must not be stored in PostgreSQL, source control, or logs.
    ///
    /// # Errors
    /// Returns an error unless the key is exactly 32 bytes.
    pub fn new(pool: PgPool, key: &[u8]) -> Result<Self, OidcTransactionError> {
        let key: [u8; 32] = key.try_into().map_err(|_| OidcTransactionError)?;
        Ok(Self { pool, key })
    }

    /// Persists state/nonce hashes and an encrypted PKCE+nonce payload before redirect.
    ///
    /// # Errors
    /// Returns an error if input is invalid, encryption fails or persistence fails.
    pub async fn create(
        &self,
        sso_config_id: Uuid,
        user_id: Option<Uuid>,
        start: &OidcAuthorizationStart,
        redirect_uri: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<Uuid, OidcTransactionError> {
        if redirect_uri.len() < 8
            || redirect_uri.len() > 2048
            || expires_at <= Utc::now()
            || start.state_hash.len() != 32
            || start.nonce_hash.len() != 32
            || start.pkce_verifier.is_empty()
            || start.nonce.is_empty()
        {
            return Err(OidcTransactionError);
        }

        let secrets = OidcProtocolSecrets {
            pkce_verifier: start.pkce_verifier.clone(),
            nonce: start.nonce.clone(),
        };
        let ciphertext =
            encrypt_protocol_secrets(&self.key, sso_config_id, redirect_uri, &secrets)?;

        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.oidc_auth_transactions \\
             (sso_config_id, user_id, state_hash, nonce_hash, protocol_secrets_ciphertext, redirect_uri, expires_at) \\
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(sso_config_id)
        .bind(user_id)
        .bind(&start.state_hash)
        .bind(&start.nonce_hash)
        .bind(ciphertext)
        .bind(redirect_uri)
        .bind(expires_at)
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage_error)?;

        append_security_event(
            &mut transaction,
            user_id,
            id,
            "oidc.transaction_created",
            "success",
            &format!("oidc.transaction_created:{id}"),
            serde_json::json!({"sso_config_id": sso_config_id, "account_link_flow": user_id.is_some()}),
        )
        .await?;

        transaction.commit().await.map_err(storage_error)?;

        Ok(id)
    }

    /// Atomically consumes a callback state and decrypts its one-time protocol secrets.
    ///
    /// The row is consumed before decryption/exchange; failed callbacks cannot replay it.
    ///
    /// # Errors
    /// Returns an error for malformed state, ciphertext, nonce hash or database failure.
    pub async fn consume(
        &self,
        state: &str,
        redirect_uri: &str,
    ) -> Result<Option<OidcTransactionGrant>, OidcTransactionError> {
        if state.is_empty() || state.len() > 256 || redirect_uri.len() > 2048 {
            return Ok(None);
        }
        let state_hash = Sha256::digest(state.as_bytes()).to_vec();
        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        let row = sqlx::query_as::<
            _,
            (Uuid, Uuid, Option<Uuid>, Vec<u8>, Vec<u8>, String),
        >(
            "UPDATE app.oidc_auth_transactions \\
             SET consumed_at = statement_timestamp() \\
             WHERE state_hash = $1 AND redirect_uri = $2 \\
               AND consumed_at IS NULL AND expires_at > statement_timestamp() \\
             RETURNING id, sso_config_id, user_id, nonce_hash, protocol_secrets_ciphertext, redirect_uri",
        )
        .bind(state_hash)
        .bind(redirect_uri)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?;

        let Some((id, sso_config_id, user_id, nonce_hash, ciphertext, stored_redirect_uri)) = row
        else {
            transaction.commit().await.map_err(storage_error)?;
            return Ok(None);
        };

        let secrets = decrypt_protocol_secrets(
            &self.key,
            sso_config_id,
            &stored_redirect_uri,
            &ciphertext,
        );
        let verified_secrets = secrets.and_then(|secrets| {
            let actual_nonce_hash = Sha256::digest(secrets.nonce.as_bytes());
            if actual_nonce_hash.as_slice() != nonce_hash.as_slice() {
                return Err(OidcTransactionError);
            }
            Ok(secrets)
        });

        match verified_secrets {
            Ok(secrets) => {
                append_security_event(
                    &mut transaction,
                    user_id,
                    id,
                    "oidc.transaction_consumed",
                    "success",
                    &format!("oidc.transaction_consumed:{id}"),
                    serde_json::json!({"sso_config_id": sso_config_id, "account_link_flow": user_id.is_some()}),
                )
                .await?;
                transaction.commit().await.map_err(storage_error)?;
                Ok(Some(OidcTransactionGrant {
                    sso_config_id,
                    user_id,
                    pkce_verifier: secrets.pkce_verifier,
                    nonce: secrets.nonce,
                }))
            }
            Err(_) => {
                append_security_event(
                    &mut transaction,
                    user_id,
                    id,
                    "oidc.transaction_rejected",
                    "denied",
                    &format!("oidc.transaction_rejected:{id}"),
                    serde_json::json!({"sso_config_id": sso_config_id, "reason": "protocol_secret_validation_failed"}),
                )
                .await?;
                transaction.commit().await.map_err(storage_error)?;
                Err(OidcTransactionError)
            }
        }
    }
}

async fn append_security_event(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: Option<Uuid>,
    transaction_id: Uuid,
    event_type: &str,
    outcome: &str,
    dedupe_key: &str,
    metadata: serde_json::Value,
) -> Result<(), OidcTransactionError> {
    sqlx::query(
        "INSERT INTO app.security_event_outbox (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key) VALUES ($1, $2, 'oidc_auth_transaction', $3, $4, $5, $6)",
    )
    .bind(event_type)
    .bind(user_id)
    .bind(transaction_id.to_string())
    .bind(outcome)
    .bind(metadata)
    .bind(dedupe_key)
    .execute(&mut **transaction)
    .await
    .map_err(storage_error)?;
    Ok(())
}

fn encrypt_protocol_secrets(
    key: &[u8; 32],
    sso_config_id: Uuid,
    redirect_uri: &str,
    secrets: &OidcProtocolSecrets,
) -> Result<Vec<u8>, OidcTransactionError> {
    let cipher = XChaCha20Poly1305::new_from_slice(key).map_err(|_| OidcTransactionError)?;
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let mut nonce_bytes = [0_u8; 24];
    nonce_bytes[..16].copy_from_slice(first.as_bytes());
    nonce_bytes[16..].copy_from_slice(&second.as_bytes()[..8]);
    let associated_data = format!("uimate-oidc-transaction-v1:{sso_config_id}:{redirect_uri}");
    let plaintext = serde_json::to_vec(secrets).map_err(|_| OidcTransactionError)?;
    let encrypted = cipher
        .encrypt(
            XNonce::from_slice(&nonce_bytes),
            Payload {
                msg: &plaintext,
                aad: associated_data.as_bytes(),
            },
        )
        .map_err(|_| OidcTransactionError)?;

    let mut output = Vec::with_capacity(nonce_bytes.len() + encrypted.len());
    output.extend_from_slice(&nonce_bytes);
    output.extend_from_slice(&encrypted);
    Ok(output)
}

fn decrypt_protocol_secrets(
    key: &[u8; 32],
    sso_config_id: Uuid,
    redirect_uri: &str,
    ciphertext: &[u8],
) -> Result<OidcProtocolSecrets, OidcTransactionError> {
    if ciphertext.len() <= 24 + 16 {
        return Err(OidcTransactionError);
    }
    let cipher = XChaCha20Poly1305::new_from_slice(key).map_err(|_| OidcTransactionError)?;
    let associated_data = format!("uimate-oidc-transaction-v1:{sso_config_id}:{redirect_uri}");
    let plaintext = cipher
        .decrypt(
            XNonce::from_slice(&ciphertext[..24]),
            Payload {
                msg: &ciphertext[24..],
                aad: associated_data.as_bytes(),
            },
        )
        .map_err(|_| OidcTransactionError)?;
    serde_json::from_slice(&plaintext).map_err(|_| OidcTransactionError)
}

#[allow(clippy::needless_pass_by_value)]
fn storage_error(error: sqlx::Error) -> OidcTransactionError {
    tracing::error!(error = %error, "OIDC transaction persistence operation failed");
    OidcTransactionError
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_and_authenticates_protocol_secrets() {
        let key = [0x5a; 32];
        let config_id = Uuid::new_v4();
        let redirect_uri = "https://uimate.example.edu/auth/oidc/callback";
        let secrets = OidcProtocolSecrets {
            pkce_verifier: "verifier-secret".to_owned(),
            nonce: "nonce-secret".to_owned(),
        };
        let encrypted = encrypt_protocol_secrets(&key, config_id, redirect_uri, &secrets)
            .expect("encrypt protocol secrets");
        assert!(
            !encrypted
                .windows(b"verifier-secret".len())
                .any(|window| window == b"verifier-secret")
        );

        let decrypted = decrypt_protocol_secrets(&key, config_id, redirect_uri, &encrypted)
            .expect("decrypt protocol secrets");
        assert_eq!(decrypted.pkce_verifier, secrets.pkce_verifier);
        assert_eq!(decrypted.nonce, secrets.nonce);

        assert!(
            decrypt_protocol_secrets(
                &key,
                config_id,
                "https://attacker.example/callback",
                &encrypted,
            )
            .is_err()
        );
        assert!(
            decrypt_protocol_secrets(&[0x33; 32], config_id, redirect_uri, &encrypted).is_err()
        );
    }
}
