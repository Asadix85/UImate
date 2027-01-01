//! PostgreSQL adapter for account-link challenges and external identities.

#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use uimate_application::account_links::{
    AccountLinkClock, AccountLinkRepository, AccountLinkRepositoryError, CompleteLinkOutcome,
    LinkChallengeIssuer, LinkChallengeSecret, UnlinkOutcome, VerifiedProviderSubject,
};
use uimate_domain::{ExternalIdentityId, ProviderKey, UserId};
use uuid::Uuid;

use crate::oidc::VerifiedOidcIdentity;

/// PostgreSQL-backed account-link repository.
#[derive(Clone)]
pub struct PgAccountLinkRepository {
    pool: PgPool,
}

impl PgAccountLinkRepository {
    /// Uses the ordinary user-scoped runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Links a cryptographically verified OIDC identity to the current user.
    ///
    /// The consumed OIDC transaction must have been created for this same user
    /// and SSO configuration. A second completion cannot reuse the transaction.
    ///
    /// # Errors
    /// Returns an opaque persistence failure.
    pub async fn link_oidc_identity(
        &self,
        user_id: UserId,
        transaction_id: Uuid,
        sso_config_id: Uuid,
        provider: &str,
        identity: &VerifiedOidcIdentity,
        verified_at: DateTime<Utc>,
    ) -> Result<CompleteLinkOutcome, AccountLinkRepositoryError> {
        if provider.len() < 2
            || provider.len() > 64
            || !provider
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte))
        {
            return Ok(CompleteLinkOutcome::InvalidChallenge);
        }

        let mut tx = self.pool.begin().await.map_err(storage_error)?;
        Self::set_user_context(&mut tx, user_id).await?;
        if !Self::lock_active_user(&mut tx, user_id).await? {
            tx.commit().await.map_err(storage_error)?;
            return Ok(CompleteLinkOutcome::InactiveUser);
        }

        let consumed = sqlx::query_scalar::<_, Uuid>(
            "UPDATE app.oidc_auth_transactions SET identity_linked_at = statement_timestamp() \
             WHERE id = $1 AND sso_config_id = $2 AND user_id = $3 \
               AND consumed_at IS NOT NULL AND identity_linked_at IS NULL \
             RETURNING id",
        )
        .bind(transaction_id)
        .bind(sso_config_id)
        .bind(user_id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage_error)?;
        let Some(transaction_id) = consumed else {
            tx.commit().await.map_err(storage_error)?;
            return Ok(CompleteLinkOutcome::InvalidChallenge);
        };

        let linked = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.external_identities \
             (user_id, provider, provider_subject, verified_at) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT DO NOTHING RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(provider)
        .bind(identity.subject())
        .bind(verified_at)
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage_error)?;

        let outcome = if let Some(identity_id) = linked {
            append_security_event(
                &mut tx,
                user_id,
                SecurityEvent {
                    event_type: "oidc.identity_linked",
                    target_type: "external_identity",
                    target_id: Some(identity_id),
                    outcome: "success",
                    dedupe_key: format!("oidc.identity_linked:{transaction_id}"),
                    metadata: json!({"provider": provider}),
                },
            )
            .await?;
            CompleteLinkOutcome::Linked(ExternalIdentityId::from_uuid(identity_id))
        } else {
            append_security_event(
                &mut tx,
                user_id,
                SecurityEvent {
                    event_type: "oidc.identity_link_rejected",
                    target_type: "oidc_auth_transaction",
                    target_id: Some(transaction_id),
                    outcome: "denied",
                    dedupe_key: format!("oidc.identity_link_rejected:{transaction_id}"),
                    metadata: json!({"provider": provider, "reason": "identity_already_linked"}),
                },
            )
            .await?;
            CompleteLinkOutcome::IdentityAlreadyLinked
        };

        tx.commit().await.map_err(storage_error)?;
        Ok(outcome)
    }

    async fn set_user_context(
        transaction: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> Result<(), AccountLinkRepositoryError> {
        sqlx::query("SELECT set_config('app.user_id', $1, true)")
            .bind(user_id.as_uuid().to_string())
            .execute(&mut **transaction)
            .await
            .map_err(storage_error)?;
        Ok(())
    }

    async fn lock_active_user(
        transaction: &mut Transaction<'_, Postgres>,
        user_id: UserId,
    ) -> Result<bool, AccountLinkRepositoryError> {
        // Transaction-scoped advisory lock serializes challenge/link/unlink operations
        // for one user without granting UPDATE on the users table to the runtime role.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(user_id.as_uuid().to_string())
            .execute(&mut **transaction)
            .await
            .map_err(storage_error)?;

        let active =
            sqlx::query_scalar::<_, bool>("SELECT status = 'active' FROM app.users WHERE id = $1")
                .bind(user_id.as_uuid())
                .fetch_optional(&mut **transaction)
                .await
                .map_err(storage_error)?;
        Ok(active.unwrap_or(false))
    }
}

#[allow(clippy::manual_async_fn)]
impl AccountLinkRepository for PgAccountLinkRepository {
    fn create_challenge<'a>(
        &'a self,
        user_id: UserId,
        provider: &'a ProviderKey,
        challenge: &'a str,
        expires_at: DateTime<Utc>,
    ) -> impl std::future::Future<Output = Result<bool, AccountLinkRepositoryError>> + Send + 'a
    {
        async move {
            let mut tx = self.pool.begin().await.map_err(storage_error)?;
            Self::set_user_context(&mut tx, user_id).await?;
            if !Self::lock_active_user(&mut tx, user_id).await? {
                tx.commit().await.map_err(storage_error)?;
                return Ok(false);
            }

            // A new challenge supersedes any earlier pending challenge for this provider.
            sqlx::query(
                "UPDATE app.account_link_challenges SET consumed_at = now() \
                 WHERE user_id = $1 AND provider = $2 AND consumed_at IS NULL",
            )
            .bind(user_id.as_uuid())
            .bind(provider.as_str())
            .execute(&mut *tx)
            .await
            .map_err(storage_error)?;

            let challenge_id = sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO app.account_link_challenges (user_id, provider, challenge_hash, expires_at) VALUES ($1, $2, sha256(convert_to($3, 'UTF8')), $4) RETURNING id",
            )
            .bind(user_id.as_uuid())
            .bind(provider.as_str())
            .bind(challenge)
            .bind(expires_at)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_error)?;

            append_security_event(
                &mut tx,
                user_id,
                SecurityEvent {
                    event_type: "account_link.challenge_created",
                    target_type: "account_link_challenge",
                    target_id: Some(challenge_id),
                    outcome: "success",
                    dedupe_key: format!("account_link.challenge_created:{challenge_id}"),
                    metadata: json!({"provider": provider.as_str()}),
                },
            )
            .await?;

            tx.commit().await.map_err(storage_error)?;
            Ok(true)
        }
    }

    fn consume_and_link<'a>(
        &'a self,
        user_id: UserId,
        provider: &'a ProviderKey,
        challenge: &'a str,
        subject: &'a VerifiedProviderSubject,
        verified_at: DateTime<Utc>,
    ) -> impl std::future::Future<Output = Result<CompleteLinkOutcome, AccountLinkRepositoryError>>
    + Send
    + 'a {
        async move {
            let mut tx = self.pool.begin().await.map_err(storage_error)?;
            Self::set_user_context(&mut tx, user_id).await?;
            if !Self::lock_active_user(&mut tx, user_id).await? {
                tx.commit().await.map_err(storage_error)?;
                return Ok(CompleteLinkOutcome::InactiveUser);
            }

            // The conditional UPDATE is the one-time consume point. Concurrent callbacks
            // serialize on this row; at most one transaction can observe a pending challenge.
            let consumed = sqlx::query_scalar::<_, Uuid>(
                "UPDATE app.account_link_challenges SET consumed_at = now() \
                 WHERE user_id = $1 AND provider = $2 \
                   AND challenge_hash = sha256(convert_to($3, 'UTF8')) \
                   AND consumed_at IS NULL AND expires_at > now() \
                 RETURNING id",
            )
            .bind(user_id.as_uuid())
            .bind(provider.as_str())
            .bind(challenge)
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage_error)?;

            let Some(challenge_id) = consumed else {
                tx.commit().await.map_err(storage_error)?;
                return Ok(CompleteLinkOutcome::InvalidChallenge);
            };

            // Consume the challenge even if the provider identity is already claimed.
            // This prevents replaying a valid provider callback against the same challenge.
            let identity = sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO app.external_identities \
                 (user_id, provider, provider_subject, verified_at) \
                 VALUES ($1, $2, $3, $4) \
                 ON CONFLICT DO NOTHING RETURNING id",
            )
            .bind(user_id.as_uuid())
            .bind(provider.as_str())
            .bind(subject.as_str())
            .bind(verified_at)
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage_error)?;

            let outcome = if let Some(id) = identity {
                append_security_event(
                    &mut tx,
                    user_id,
                    SecurityEvent {
                        event_type: "account_link.identity_linked",
                        target_type: "external_identity",
                        target_id: Some(id),
                        outcome: "success",
                        dedupe_key: format!("account_link.completed:{challenge_id}"),
                        metadata: json!({"provider": provider.as_str()}),
                    },
                )
                .await?;
                CompleteLinkOutcome::Linked(ExternalIdentityId::from_uuid(id))
            } else {
                append_security_event(
                    &mut tx,
                    user_id,
                    SecurityEvent {
                        event_type: "account_link.identity_link_rejected",
                        target_type: "external_identity",
                        target_id: None,
                        outcome: "denied",
                        dedupe_key: format!("account_link.completed:{challenge_id}"),
                        metadata: json!({"provider": provider.as_str(), "reason": "identity_already_linked"}),
                    },
                )
                .await?;
                CompleteLinkOutcome::IdentityAlreadyLinked
            };

            tx.commit().await.map_err(storage_error)?;
            Ok(outcome)
        }
    }

    fn unlink<'a>(
        &'a self,
        user_id: UserId,
        provider: &'a ProviderKey,
    ) -> impl std::future::Future<Output = Result<UnlinkOutcome, AccountLinkRepositoryError>> + Send + 'a
    {
        async move {
            let mut tx = self.pool.begin().await.map_err(storage_error)?;
            Self::set_user_context(&mut tx, user_id).await?;
            if !Self::lock_active_user(&mut tx, user_id).await? {
                tx.commit().await.map_err(storage_error)?;
                return Ok(UnlinkOutcome::InactiveUser);
            }

            let identity = sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM app.external_identities WHERE user_id = $1 AND provider = $2",
            )
            .bind(user_id.as_uuid())
            .bind(provider.as_str())
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage_error)?;
            let Some(identity_id) = identity else {
                tx.commit().await.map_err(storage_error)?;
                return Ok(UnlinkOutcome::NotLinked);
            };

            let count = sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM app.external_identities WHERE user_id = $1",
            )
            .bind(user_id.as_uuid())
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_error)?;
            if count <= 1 {
                append_security_event(
                    &mut tx,
                    user_id,
                    SecurityEvent {
                        event_type: "account_link.unlink_rejected",
                        target_type: "external_identity",
                        target_id: Some(identity_id),
                        outcome: "denied",
                        dedupe_key: format!(
                            "account_link.unlink_rejected:{identity_id}:{}",
                            Uuid::new_v4()
                        ),
                        metadata: json!({"provider": provider.as_str(), "reason": "last_external_identity"}),
                    },
                )
                .await?;
                tx.commit().await.map_err(storage_error)?;
                return Ok(UnlinkOutcome::LastExternalIdentity);
            }

            sqlx::query("DELETE FROM app.external_identities WHERE id = $1")
                .bind(identity_id)
                .execute(&mut *tx)
                .await
                .map_err(storage_error)?;
            append_security_event(
                &mut tx,
                user_id,
                SecurityEvent {
                    event_type: "account_link.identity_unlinked",
                    target_type: "external_identity",
                    target_id: Some(identity_id),
                    outcome: "success",
                    dedupe_key: format!("account_link.unlinked:{identity_id}"),
                    metadata: json!({"provider": provider.as_str()}),
                },
            )
            .await?;
            tx.commit().await.map_err(storage_error)?;
            Ok(UnlinkOutcome::Unlinked(ExternalIdentityId::from_uuid(
                identity_id,
            )))
        }
    }
}

struct SecurityEvent {
    event_type: &'static str,
    target_type: &'static str,
    target_id: Option<Uuid>,
    outcome: &'static str,
    dedupe_key: String,
    metadata: Value,
}

async fn append_security_event(
    transaction: &mut Transaction<'_, Postgres>,
    user_id: UserId,
    event: SecurityEvent,
) -> Result<(), AccountLinkRepositoryError> {
    sqlx::query(
        "INSERT INTO app.security_event_outbox (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(event.event_type)
    .bind(user_id.as_uuid())
    .bind(event.target_type)
    .bind(event.target_id.map(|id| id.to_string()))
    .bind(event.outcome)
    .bind(event.metadata)
    .bind(event.dedupe_key)
    .execute(&mut **transaction)
    .await
    .map_err(storage_error)?;
    Ok(())
}

/// Production UTC clock for account-link operations.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemAccountLinkClock;
impl AccountLinkClock for SystemAccountLinkClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// CSPRNG-backed opaque challenge issuer.
#[derive(Debug, Default, Clone, Copy)]
pub struct UuidLinkChallengeIssuer;
impl LinkChallengeIssuer for UuidLinkChallengeIssuer {
    fn issue(&self) -> LinkChallengeSecret {
        let value = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        LinkChallengeSecret::from_issued_value(value)
    }
}

#[allow(clippy::needless_pass_by_value)]
fn storage_error(error: sqlx::Error) -> AccountLinkRepositoryError {
    tracing::error!(error = %error, "account-link persistence operation failed");
    AccountLinkRepositoryError
}
