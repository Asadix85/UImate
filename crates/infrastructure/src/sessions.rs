//! PostgreSQL adapter for user-scoped session lifecycle operations.

#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};
use uimate_application::sessions::{
    SessionClock, SessionPrincipal, SessionRepository, SessionRepositoryError, SessionSecret,
    SessionTokenIssuer,
};
use uimate_domain::{SessionId, UserId};
use uuid::Uuid;

/// PostgreSQL-backed session repository.
#[derive(Clone)]
pub struct PgSessionRepository {
    pool: PgPool,
}

impl PgSessionRepository {
    /// Creates a repository using the application's least-privilege runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Refreshes the idle timestamp at most once every five minutes.
    ///
    /// Returns false when the session is revoked, absolutely expired, or idle-expired.
    /// The five-minute write throttle avoids a database UPDATE on every API request.
    ///
    /// # Errors
    /// Returns an error when the session store cannot be read or updated.
    pub async fn touch_session(
        &self,
        session_id: SessionId,
        user_id: UserId,
    ) -> Result<bool, SessionRepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(storage_error)?;
        Self::set_user_context(&mut transaction, user_id).await?;

        let touched = sqlx::query_scalar::<_, Uuid>(
            "UPDATE app.user_sessions SET last_seen_at = statement_timestamp() WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL AND expires_at > statement_timestamp() AND last_seen_at > statement_timestamp() - interval '14 days' AND last_seen_at < statement_timestamp() - interval '5 minutes' RETURNING id",
        )
        .bind(session_id.as_uuid())
        .bind(user_id.as_uuid())
        .fetch_optional(&mut *transaction)
        .await
        .map_err(storage_error)?;

        let active = if touched.is_some() {
            true
        } else {
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM app.user_sessions WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL AND expires_at > statement_timestamp() AND last_seen_at > statement_timestamp() - interval '14 days')",
            )
            .bind(session_id.as_uuid())
            .bind(user_id.as_uuid())
            .fetch_one(&mut *transaction)
            .await
            .map_err(storage_error)?
        };

        transaction.commit().await.map_err(storage_error)?;
        Ok(active)
    }

    async fn set_user_context(
        transaction: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> Result<(), SessionRepositoryError> {
        sqlx::query("SELECT set_config('app.user_id', $1, true)")
            .bind(user_id.as_uuid().to_string())
            .execute(&mut **transaction)
            .await
            .map_err(storage_error)?;
        Ok(())
    }

    async fn user_can_authenticate(
        transaction: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> Result<bool, SessionRepositoryError> {
        let active =
            sqlx::query_scalar::<_, bool>("SELECT status = 'active' FROM app.users WHERE id = $1")
                .bind(user_id.as_uuid())
                .fetch_optional(&mut **transaction)
                .await
                .map_err(storage_error)?;

        Ok(active.unwrap_or(false))
    }

    async fn append_security_event(
        transaction: &mut Transaction<'_, Postgres>,
        user_id: UserId,
        event_type: &str,
        target_id: Uuid,
        dedupe_key: &str,
        metadata: serde_json::Value,
    ) -> Result<(), SessionRepositoryError> {
        sqlx::query(
            "INSERT INTO app.security_event_outbox (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key) VALUES ($1, $2, 'user_session', $3, 'success', $4, $5)",
        )
        .bind(event_type)
        .bind(user_id.as_uuid())
        .bind(target_id.to_string())
        .bind(metadata)
        .bind(dedupe_key)
        .execute(&mut **transaction)
        .await
        .map_err(storage_error)?;
        Ok(())
    }
}

// Keep the explicit Send future contract required by the application port.
#[allow(clippy::manual_async_fn)]
impl SessionRepository for PgSessionRepository {
    fn resolve_session<'a>(
        &'a self,
        token: &'a str,
    ) -> impl std::future::Future<Output = Result<Option<SessionPrincipal>, SessionRepositoryError>>
    + Send
    + 'a {
        async move {
            if token.is_empty() || token.len() > 256 {
                return Ok(None);
            }

            // This SECURITY DEFINER function is owned by the isolated NOLOGIN
            // uimate_auth_lookup role. It returns only the active session principal;
            // app.user_id is set transaction-locally only after this lookup succeeds.
            let row = sqlx::query_as::<_, (Uuid, Uuid, DateTime<Utc>, DateTime<Utc>)>(
                "SELECT session_id, user_id, expires_at, authenticated_at FROM app.resolve_session($1)",
            )
            .bind(token)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_error)?;

            Ok(row.map(
                |(session_id, user_id, expires_at, authenticated_at)| {
                    SessionPrincipal::new_with_authentication_time(
                        SessionId::from_uuid(session_id),
                        UserId::from_uuid(user_id),
                        expires_at,
                        authenticated_at,
                    )
                },
            ))
        }
    }

    fn create_session<'a>(
        &'a self,
        user_id: UserId,
        token: &'a str,
        expires_at: DateTime<Utc>,
        device_label: Option<&'a str>,
    ) -> impl std::future::Future<Output = Result<SessionId, SessionRepositoryError>> + Send + 'a
    {
        async move {
            let mut transaction = self.pool.begin().await.map_err(storage_error)?;
            Self::set_user_context(&mut transaction, user_id).await?;
            if !Self::user_can_authenticate(&mut transaction, user_id).await? {
                return Err(SessionRepositoryError);
            }

            let id = sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO app.user_sessions (user_id, token_hash, expires_at, device_label) \
                 VALUES ($1, sha256(convert_to($2, 'UTF8')), $3, $4) RETURNING id",
            )
            .bind(user_id.as_uuid())
            .bind(token)
            .bind(expires_at)
            .bind(device_label)
            .fetch_one(&mut *transaction)
            .await
            .map_err(storage_error)?;

            Self::append_security_event(
                &mut transaction,
                user_id,
                "session.created",
                id,
                &format!("session.created:{id}"),
                json!({"session_id": id, "device_label_present": device_label.is_some()}),
            )
            .await?;

            transaction.commit().await.map_err(storage_error)?;
            Ok(SessionId::from_uuid(id))
        }
    }

    fn rotate_session<'a>(
        &'a self,
        user_id: UserId,
        current_token: &'a str,
        next_token: &'a str,
        expires_at: DateTime<Utc>,
        device_label: Option<&'a str>,
    ) -> impl std::future::Future<Output = Result<Option<SessionId>, SessionRepositoryError>> + Send + 'a
    {
        async move {
            let mut transaction = self.pool.begin().await.map_err(storage_error)?;
            Self::set_user_context(&mut transaction, user_id).await?;
            if !Self::user_can_authenticate(&mut transaction, user_id).await? {
                return Ok(None);
            }

            // The conditional UPDATE takes a row lock. Concurrent refresh attempts
            // serialize here; only the first can revoke the still-active predecessor.
            let predecessor = sqlx::query_scalar::<_, Uuid>(
                "UPDATE app.user_sessions SET revoked_at = now() \
                 WHERE user_id = $1 \
                   AND token_hash = sha256(convert_to($2, 'UTF8')) \
                   AND revoked_at IS NULL AND expires_at > now() AND last_seen_at > now() - interval '14 days' \
                 RETURNING id",
            )
            .bind(user_id.as_uuid())
            .bind(current_token)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(storage_error)?;

            let Some(predecessor_id) = predecessor else {
                transaction.commit().await.map_err(storage_error)?;
                return Ok(None);
            };

            let successor = sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO app.user_sessions \
                 (user_id, token_hash, expires_at, rotated_from_session_id, device_label, authenticated_at) \
                 SELECT $1, sha256(convert_to($2, 'UTF8')), $3, $4, $5, authenticated_at \
                 FROM app.user_sessions WHERE id = $4 AND user_id = $1 RETURNING id",
            )
            .bind(user_id.as_uuid())
            .bind(next_token)
            .bind(expires_at)
            .bind(predecessor_id)
            .bind(device_label)
            .fetch_one(&mut *transaction)
            .await
            .map_err(storage_error)?;

            Self::append_security_event(
                &mut transaction,
                user_id,
                "session.rotated",
                successor,
                &format!("session.rotated:{successor}"),
                json!({"predecessor_session_id": predecessor_id, "successor_session_id": successor}),
            )
            .await?;

            transaction.commit().await.map_err(storage_error)?;
            Ok(Some(SessionId::from_uuid(successor)))
        }
    }

    fn revoke_session<'a>(
        &'a self,
        user_id: UserId,
        token: &'a str,
    ) -> impl std::future::Future<Output = Result<bool, SessionRepositoryError>> + Send + 'a {
        async move {
            let mut transaction = self.pool.begin().await.map_err(storage_error)?;
            Self::set_user_context(&mut transaction, user_id).await?;

            let revoked_id = sqlx::query_scalar::<_, Uuid>(
                "UPDATE app.user_sessions SET revoked_at = now() WHERE user_id = $1 AND token_hash = sha256(convert_to($2, 'UTF8')) AND revoked_at IS NULL RETURNING id",
            )
            .bind(user_id.as_uuid())
            .bind(token)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(storage_error)?;

            if let Some(session_id) = revoked_id {
                Self::append_security_event(
                    &mut transaction,
                    user_id,
                    "session.revoked",
                    session_id,
                    &format!("session.revoked:{session_id}"),
                    json!({"session_id": session_id}),
                )
                .await?;
            }

            transaction.commit().await.map_err(storage_error)?;
            Ok(revoked_id.is_some())
        }
    }

    fn revoke_all_sessions(
        &self,
        user_id: UserId,
    ) -> impl std::future::Future<Output = Result<u64, SessionRepositoryError>> + Send + '_ {
        async move {
            let mut transaction = self.pool.begin().await.map_err(storage_error)?;
            Self::set_user_context(&mut transaction, user_id).await?;

            let revoked_ids = sqlx::query_scalar::<_, Uuid>(
                "UPDATE app.user_sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL RETURNING id",
            )
            .bind(user_id.as_uuid())
            .fetch_all(&mut *transaction)
            .await
            .map_err(storage_error)?;

            for session_id in &revoked_ids {
                Self::append_security_event(
                    &mut transaction,
                    user_id,
                    "session.revoked",
                    *session_id,
                    &format!("session.revoked:{session_id}"),
                    json!({"session_id": session_id, "reason": "revoke_all"}),
                )
                .await?;
            }

            transaction.commit().await.map_err(storage_error)?;
            Ok(revoked_ids.len() as u64)
        }
    }
}

/// Production UTC clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemSessionClock;

impl SessionClock for SystemSessionClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Cryptographically unpredictable token issuer backed by the operating system RNG.
#[derive(Debug, Default, Clone, Copy)]
pub struct UuidSessionTokenIssuer;

impl SessionTokenIssuer for UuidSessionTokenIssuer {
    fn issue(&self) -> SessionSecret {
        // Four independent UUIDv4 values provide 488 bits of random payload.
        // The raw value is never persisted; PostgreSQL stores only its SHA-256 digest.
        let token = format!(
            "{}{}{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        );
        SessionSecret::from_issued_value(token)
    }
}

#[allow(clippy::needless_pass_by_value)]
fn storage_error(error: sqlx::Error) -> SessionRepositoryError {
    tracing::error!(error = %error, "session persistence operation failed");
    SessionRepositoryError
}
