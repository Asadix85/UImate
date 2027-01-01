//! PostgreSQL persistence for server-side passkey ceremonies and credentials.

#![forbid(unsafe_code)]

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use uimate_domain::UserId;
use uuid::Uuid;

use crate::passkeys::{PasskeyProvider, PasskeyProviderError};

/// Opaque passkey repository failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasskeyRepositoryError;

impl std::fmt::Display for PasskeyRepositoryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("passkey persistence operation failed")
    }
}
impl std::error::Error for PasskeyRepositoryError {}

/// Browser-safe challenge response paired with a server-only database challenge ID.
#[derive(Debug, Clone)]
pub struct PasskeyCeremonyGrant {
    challenge_id: Uuid,
    response: Value,
}

impl PasskeyCeremonyGrant {
    /// Returns the opaque ceremony identifier used by the callback.
    #[must_use]
    pub const fn challenge_id(&self) -> Uuid {
        self.challenge_id
    }

    /// Returns the public WebAuthn options intended for the browser.
    #[must_use]
    pub const fn response(&self) -> &Value {
        &self.response
    }
}

/// Result of a verified discoverable passkey sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasskeySessionGrant {
    user_id: UserId,
    session_id: Uuid,
}

impl PasskeySessionGrant {
    /// Returns the verified `UImate` user identifier.
    #[must_use]
    pub const fn user_id(self) -> UserId {
        self.user_id
    }

    /// Returns the newly issued server-side session identifier.
    #[must_use]
    pub const fn session_id(self) -> Uuid {
        self.session_id
    }
}

/// PostgreSQL repository for passkey registration and authentication.
#[derive(Clone)]
pub struct PgPasskeyRepository {
    pool: PgPool,
}

impl PgPasskeyRepository {
    /// Creates a repository using the ordinary non-BYPASSRLS runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn set_user_context(
        transaction: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> Result<(), PasskeyRepositoryError> {
        sqlx::query("SELECT set_config('app.user_id', $1, true)")
            .bind(user_id.as_uuid().to_string())
            .execute(&mut **transaction)
            .await
            .map_err(storage_error)?;
        Ok(())
    }

    /// Starts a usernameless discoverable passkey sign-in.
    ///
    /// The challenge has no user association until the authenticator returns a
    /// credential and user handle. Only the signed WebAuthn assertion can establish
    /// that association.
    ///
    /// # Errors
    /// Returns an error for an invalid expiry, WebAuthn failure or persistence failure.
    pub async fn start_discoverable_authentication(
        &self,
        provider: &PasskeyProvider,
        expires_at: DateTime<Utc>,
    ) -> Result<PasskeyCeremonyGrant, PasskeyRepositoryError> {
        if !valid_challenge_expiry(expires_at) {
            return Err(PasskeyRepositoryError);
        }

        let ceremony = provider
            .start_discoverable_authentication()
            .map_err(provider_error)?;
        let challenge_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.webauthn_challenges \
             (user_id, challenge_hash, ceremony, origin, rp_id, state_payload, expires_at) \
             VALUES (NULL, $1, 'authentication', $2, $3, $4, $5) RETURNING id",
        )
        .bind(ceremony.challenge_hash())
        .bind(provider.origin().as_str())
        .bind(provider.rp_id())
        .bind(ceremony.state_payload())
        .bind(expires_at)
        .fetch_one(&self.pool)
        .await
        .map_err(storage_error)?;

        Ok(PasskeyCeremonyGrant {
            challenge_id,
            response: ceremony.response().clone(),
        })
    }

    /// Verifies a discoverable assertion and creates its session atomically.
    ///
    /// The user UUID and credential ID extracted from the assertion are untrusted
    /// until WebAuthn verifies the signature, RP/origin, challenge and user
    /// verification. The credential lookup is additionally constrained by RLS.
    /// The passkey counter update, challenge consumption, session insertion and
    /// both security-outbox events commit in one PostgreSQL transaction.
    ///
    /// # Errors
    /// Returns an opaque error for an invalid assertion, inactive account, invalid
    /// token/expiry or persistence failure.
    // Keep the credential update, challenge consumption, session issuance and audit writes
    // visibly inside one transaction; splitting this flow would weaken atomicity.
    #[allow(clippy::too_many_lines)]
    pub async fn finish_discoverable_authentication(
        &self,
        provider: &PasskeyProvider,
        challenge_id: Uuid,
        response: &Value,
        session_token: &str,
        session_expires_at: DateTime<Utc>,
    ) -> Result<PasskeySessionGrant, PasskeyRepositoryError> {
        if session_token.len() < 32
            || session_token.len() > 256
            || !session_token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric())
            || session_expires_at <= Utc::now()
            || session_expires_at > Utc::now() + Duration::days(30)
        {
            return Err(PasskeyRepositoryError);
        }

        let (user_uuid, credential_id) = provider
            .identify_discoverable_authentication(response)
            .map_err(provider_error)?;
        let user_id = UserId::from_uuid(user_uuid);

        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        let state_payload = sqlx::query_scalar::<_, Value>(
            "SELECT state_payload FROM app.webauthn_challenges \
             WHERE id = $1 AND user_id IS NULL AND ceremony = 'authentication' \
               AND consumed_at IS NULL AND expires_at > statement_timestamp() \
             FOR UPDATE",
        )
        .bind(challenge_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?
        .ok_or(PasskeyRepositoryError)?;

        Self::set_user_context(&mut transaction, user_id).await?;

        let active =
            sqlx::query_scalar::<_, bool>("SELECT status = 'active' FROM app.users WHERE id = $1")
                .bind(user_uuid)
                .fetch_optional(&mut *transaction)
                .await
                .map_err(storage_error)?
                .unwrap_or(false);
        if !active {
            return Err(PasskeyRepositoryError);
        }

        let credential_row = sqlx::query_as::<_, (Uuid, Value)>(
            "SELECT id, credential_data FROM app.passkey_credentials \
             WHERE user_id = $1 AND credential_id = $2 AND revoked_at IS NULL FOR UPDATE",
        )
        .bind(user_uuid)
        .bind(&credential_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?
        .ok_or(PasskeyRepositoryError)?;

        let credential =
            PasskeyProvider::credential_from_record(credential_row.1).map_err(provider_error)?;
        let updated_credential = provider
            .finish_discoverable_authentication(&state_payload, response, &credential)
            .map_err(provider_error)?;
        let record =
            PasskeyProvider::credential_record(&updated_credential).map_err(provider_error)?;

        let updated = sqlx::query(
            "UPDATE app.passkey_credentials \
             SET sign_count = $1, transports = $2, backup_eligible = $3, backup_state = $4, \
                 credential_data = $5, last_used_at = statement_timestamp() \
             WHERE id = $6 AND user_id = $7 AND credential_id = $8 AND revoked_at IS NULL",
        )
        .bind(record.sign_count)
        .bind(&record.transports)
        .bind(record.backup_eligible)
        .bind(record.backup_state)
        .bind(&record.credential_data)
        .bind(credential_row.0)
        .bind(user_uuid)
        .bind(&record.credential_id)
        .execute(&mut *transaction)
        .await
        .map_err(storage_error)?;
        if updated.rows_affected() != 1 {
            return Err(PasskeyRepositoryError);
        }

        let consumed = sqlx::query(
            "UPDATE app.webauthn_challenges SET consumed_at = statement_timestamp() \
             WHERE id = $1 AND user_id IS NULL AND consumed_at IS NULL",
        )
        .bind(challenge_id)
        .execute(&mut *transaction)
        .await
        .map_err(storage_error)?;
        if consumed.rows_affected() != 1 {
            return Err(PasskeyRepositoryError);
        }

        let session_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.user_sessions (user_id, token_hash, expires_at) \
             VALUES ($1, sha256(convert_to($2, 'UTF8')), $3) RETURNING id",
        )
        .bind(user_uuid)
        .bind(session_token)
        .bind(session_expires_at)
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage_error)?;

        append_security_event(
            &mut transaction,
            user_id,
            "passkey.authenticated",
            credential_row.0,
            &format!(
                "passkey.authenticated:{}:{}",
                credential_row.0, challenge_id
            ),
            json!({"credential_id": credential_row.0}),
        )
        .await?;

        sqlx::query(
            "INSERT INTO app.security_event_outbox \
             (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key) \
             VALUES ('session.created', $1, 'user_session', $2, 'success', $3, $4)",
        )
        .bind(user_uuid)
        .bind(session_id.to_string())
        .bind(json!({"session_id": session_id, "authentication_method": "passkey"}))
        .bind(format!("session.created:{session_id}"))
        .execute(&mut *transaction)
        .await
        .map_err(storage_error)?;

        transaction.commit().await.map_err(storage_error)?;
        Ok(PasskeySessionGrant {
            user_id,
            session_id,
        })
    }

    /// Starts registration for an already authenticated user.
    ///
    /// The caller must derive `user_id` from the authenticated session and supply
    /// a short expiry (normally five minutes). Ceremony state remains in PostgreSQL.
    ///
    /// # Errors
    /// Returns an error for invalid expiry, WebAuthn failure or persistence failure.
    pub async fn start_registration(
        &self,
        provider: &PasskeyProvider,
        user_id: UserId,
        user_name: &str,
        display_name: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<PasskeyCeremonyGrant, PasskeyRepositoryError> {
        if !valid_challenge_expiry(expires_at) {
            return Err(PasskeyRepositoryError);
        }

        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        Self::set_user_context(&mut transaction, user_id).await?;

        let exclude_credentials = sqlx::query_scalar::<_, Vec<u8>>(
            "SELECT credential_id FROM app.passkey_credentials \
             WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id.as_uuid())
        .fetch_all(&mut *transaction)
        .await
        .map_err(storage_error)?;

        let ceremony = provider
            .start_registration(
                user_id.as_uuid(),
                user_name,
                display_name,
                Some(exclude_credentials),
            )
            .map_err(provider_error)?;

        let challenge_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.webauthn_challenges \
             (user_id, challenge_hash, ceremony, origin, rp_id, state_payload, expires_at) \
             VALUES ($1, $2, 'registration', $3, $4, $5, $6) RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(ceremony.challenge_hash())
        .bind(provider.origin().as_str())
        .bind(provider.rp_id())
        .bind(ceremony.state_payload())
        .bind(expires_at)
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage_error)?;

        transaction.commit().await.map_err(storage_error)?;
        Ok(PasskeyCeremonyGrant {
            challenge_id,
            response: ceremony.response().clone(),
        })
    }

    /// Verifies a browser registration response and stores the complete credential.
    ///
    /// # Errors
    /// Returns an error for an invalid, expired, consumed or mismatched ceremony.
    pub async fn finish_registration(
        &self,
        provider: &PasskeyProvider,
        user_id: UserId,
        challenge_id: Uuid,
        response: &Value,
        nickname: Option<&str>,
    ) -> Result<Uuid, PasskeyRepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        Self::set_user_context(&mut transaction, user_id).await?;

        let state_payload = sqlx::query_scalar::<_, Value>(
            "SELECT state_payload FROM app.webauthn_challenges \
             WHERE id = $1 AND user_id = $2 AND ceremony = 'registration' \
               AND consumed_at IS NULL AND expires_at > statement_timestamp() \
             FOR UPDATE",
        )
        .bind(challenge_id)
        .bind(user_id.as_uuid())
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?
        .ok_or(PasskeyRepositoryError)?;

        let credential = provider
            .finish_registration(&state_payload, response)
            .map_err(provider_error)?;
        let record = PasskeyProvider::credential_record(&credential).map_err(provider_error)?;

        let credential_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.passkey_credentials \
             (user_id, credential_id, sign_count, transports, backup_eligible, backup_state, nickname, credential_data) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(&record.credential_id)
        .bind(record.sign_count)
        .bind(&record.transports)
        .bind(record.backup_eligible)
        .bind(record.backup_state)
        .bind(nickname)
        .bind(&record.credential_data)
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage_error)?;

        append_security_event(
            &mut transaction,
            user_id,
            "passkey.registered",
            credential_id,
            &format!("passkey.registered:{credential_id}"),
            json!({"credential_id": credential_id}),
        )
        .await?;

        let consumed = sqlx::query(
            "UPDATE app.webauthn_challenges SET consumed_at = statement_timestamp() \
             WHERE id = $1 AND user_id = $2 AND consumed_at IS NULL",
        )
        .bind(challenge_id)
        .bind(user_id.as_uuid())
        .execute(&mut *transaction)
        .await
        .map_err(storage_error)?;
        if consumed.rows_affected() != 1 {
            return Err(PasskeyRepositoryError);
        }

        transaction.commit().await.map_err(storage_error)?;
        Ok(credential_id)
    }

    /// Revokes one of the authenticated user's passkeys.
    ///
    /// # Errors
    /// Returns an error if persistence fails.
    pub async fn revoke_credential(
        &self,
        user_id: UserId,
        credential_id: &[u8],
    ) -> Result<bool, PasskeyRepositoryError> {
        if credential_id.is_empty() || credential_id.len() > 1024 {
            return Ok(false);
        }
        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        Self::set_user_context(&mut transaction, user_id).await?;
        let revoked_id = sqlx::query_scalar::<_, Uuid>(
            "UPDATE app.passkey_credentials SET revoked_at = statement_timestamp() WHERE user_id = $1 AND credential_id = $2 AND revoked_at IS NULL RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(credential_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?;

        if let Some(id) = revoked_id {
            append_security_event(
                &mut transaction,
                user_id,
                "passkey.revoked",
                id,
                &format!("passkey.revoked:{id}"),
                json!({"credential_id": id}),
            )
            .await?;
        }

        transaction.commit().await.map_err(storage_error)?;
        Ok(revoked_id.is_some())
    }

    /// Starts authentication for an account's known, active passkeys.
    ///
    /// The public API must prevent account enumeration and must not reveal whether
    /// the supplied account has passkeys. This repository is not an HTTP endpoint.
    ///
    /// # Errors
    /// Returns an error if the account has no active passkeys or persistence fails.
    pub async fn start_authentication(
        &self,
        provider: &PasskeyProvider,
        user_id: UserId,
        expires_at: DateTime<Utc>,
    ) -> Result<PasskeyCeremonyGrant, PasskeyRepositoryError> {
        if !valid_challenge_expiry(expires_at) {
            return Err(PasskeyRepositoryError);
        }

        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        Self::set_user_context(&mut transaction, user_id).await?;

        let credential_payloads = sqlx::query_scalar::<_, Value>(
            "SELECT credential_data FROM app.passkey_credentials \
             WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id.as_uuid())
        .fetch_all(&mut *transaction)
        .await
        .map_err(storage_error)?;

        let credentials = credential_payloads
            .into_iter()
            .map(PasskeyProvider::credential_from_record)
            .collect::<Result<Vec<_>, _>>()
            .map_err(provider_error)?;
        let ceremony = provider
            .start_authentication(&credentials)
            .map_err(provider_error)?;

        let challenge_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.webauthn_challenges \
             (user_id, challenge_hash, ceremony, origin, rp_id, state_payload, expires_at) \
             VALUES ($1, $2, 'authentication', $3, $4, $5, $6) RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(ceremony.challenge_hash())
        .bind(provider.origin().as_str())
        .bind(provider.rp_id())
        .bind(ceremony.state_payload())
        .bind(expires_at)
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage_error)?;

        transaction.commit().await.map_err(storage_error)?;
        Ok(PasskeyCeremonyGrant {
            challenge_id,
            response: ceremony.response().clone(),
        })
    }

    /// Verifies authentication, updates the matching credential and returns its user.
    ///
    /// # Errors
    /// Returns an error for an invalid, expired, consumed or mismatched ceremony.
    pub async fn finish_authentication(
        &self,
        provider: &PasskeyProvider,
        user_id: UserId,
        challenge_id: Uuid,
        response: &Value,
    ) -> Result<UserId, PasskeyRepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        Self::set_user_context(&mut transaction, user_id).await?;

        let state_payload = sqlx::query_scalar::<_, Value>(
            "SELECT state_payload FROM app.webauthn_challenges \
             WHERE id = $1 AND user_id = $2 AND ceremony = 'authentication' \
               AND consumed_at IS NULL AND expires_at > statement_timestamp() \
             FOR UPDATE",
        )
        .bind(challenge_id)
        .bind(user_id.as_uuid())
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?
        .ok_or(PasskeyRepositoryError)?;

        let credential_payloads = sqlx::query_scalar::<_, Value>(
            "SELECT credential_data FROM app.passkey_credentials \
             WHERE user_id = $1 AND revoked_at IS NULL FOR UPDATE",
        )
        .bind(user_id.as_uuid())
        .fetch_all(&mut *transaction)
        .await
        .map_err(storage_error)?;
        let mut credentials = credential_payloads
            .into_iter()
            .map(PasskeyProvider::credential_from_record)
            .collect::<Result<Vec<_>, _>>()
            .map_err(provider_error)?;

        let matched_credential_id = provider
            .finish_authentication(&state_payload, response, &mut credentials)
            .map_err(provider_error)?;
        let updated_credential = credentials
            .iter()
            .find(|credential| credential.cred_id().as_slice() == matched_credential_id.as_slice())
            .ok_or(PasskeyRepositoryError)?;
        let record =
            PasskeyProvider::credential_record(updated_credential).map_err(provider_error)?;

        let updated_id = sqlx::query_scalar::<_, Uuid>(
            "UPDATE app.passkey_credentials SET sign_count = $1, transports = $2, backup_eligible = $3, backup_state = $4, credential_data = $5, last_used_at = statement_timestamp() WHERE user_id = $6 AND credential_id = $7 AND revoked_at IS NULL RETURNING id",
        )
        .bind(record.sign_count)
        .bind(&record.transports)
        .bind(record.backup_eligible)
        .bind(record.backup_state)
        .bind(&record.credential_data)
        .bind(user_id.as_uuid())
        .bind(&record.credential_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?
        .ok_or(PasskeyRepositoryError)?;

        append_security_event(
            &mut transaction,
            user_id,
            "passkey.authenticated",
            updated_id,
            &format!("passkey.authenticated:{}:{}", updated_id, Uuid::new_v4()),
            json!({"credential_id": updated_id}),
        )
        .await?;

        let consumed = sqlx::query(
            "UPDATE app.webauthn_challenges SET consumed_at = statement_timestamp() \
             WHERE id = $1 AND user_id = $2 AND consumed_at IS NULL",
        )
        .bind(challenge_id)
        .bind(user_id.as_uuid())
        .execute(&mut *transaction)
        .await
        .map_err(storage_error)?;
        if consumed.rows_affected() != 1 {
            return Err(PasskeyRepositoryError);
        }

        transaction.commit().await.map_err(storage_error)?;
        Ok(user_id)
    }
}

async fn append_security_event(
    transaction: &mut Transaction<'_, Postgres>,
    user_id: UserId,
    event_type: &str,
    credential_id: Uuid,
    dedupe_key: &str,
    metadata: Value,
) -> Result<(), PasskeyRepositoryError> {
    sqlx::query(
        "INSERT INTO app.security_event_outbox (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key) VALUES ($1, $2, 'passkey_credential', $3, 'success', $4, $5)",
    )
    .bind(event_type)
    .bind(user_id.as_uuid())
    .bind(credential_id.to_string())
    .bind(metadata)
    .bind(dedupe_key)
    .execute(&mut **transaction)
    .await
    .map_err(storage_error)?;
    Ok(())
}

fn valid_challenge_expiry(expires_at: DateTime<Utc>) -> bool {
    let now = Utc::now();
    expires_at > now && expires_at <= now + Duration::minutes(5)
}

fn provider_error(_error: PasskeyProviderError) -> PasskeyRepositoryError {
    PasskeyRepositoryError
}

#[allow(clippy::needless_pass_by_value)]
fn storage_error(error: sqlx::Error) -> PasskeyRepositoryError {
    tracing::error!(error = %error, "passkey persistence operation failed");
    PasskeyRepositoryError
}
