//! Dedicated PostgreSQL audit writer. Use a separate audit-writer connection pool.

#![forbid(unsafe_code)]

use sqlx::PgPool;
use uimate_application::audit::{AuditError, AuditEvent, AuditWriter};

/// PostgreSQL audit adapter. Its pool must authenticate as the INSERT-only audit role.
#[derive(Clone)]
pub struct PgAuditWriter {
    pool: PgPool,
}

impl PgAuditWriter {
    /// Creates a writer from a dedicated audit-writer pool, never the normal runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[allow(clippy::manual_async_fn)]
impl AuditWriter for PgAuditWriter {
    fn append<'a>(
        &'a self,
        event: &'a AuditEvent,
    ) -> impl std::future::Future<Output = Result<(), AuditError>> + Send + 'a {
        async move {
            sqlx::query(
                "INSERT INTO app.audit_events \
                 (actor_user_id, action, target_type, target_id, outcome, request_id, metadata) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb)",
            )
            .bind(event.actor_user_id().map(uimate_domain::UserId::as_uuid))
            .bind(event.action())
            .bind(event.target_type())
            .bind(event.target_id())
            .bind(event.outcome().as_str())
            .bind(event.request_id())
            .bind(event.metadata_json())
            .execute(&self.pool)
            .await
            .map_err(storage_error)?;
            Ok(())
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
fn storage_error(error: sqlx::Error) -> AuditError {
    tracing::error!(error = %error, "audit event append failed");
    AuditError::Persistence
}
