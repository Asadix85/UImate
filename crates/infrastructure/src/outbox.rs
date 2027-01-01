//! Durable delivery of security lifecycle events through PostgreSQL.

#![forbid(unsafe_code)]

use sqlx::{PgPool, Row};
use tracing::{error, info};

/// PostgreSQL outbox dispatcher using separate outbox and audit-writer pools.
#[derive(Clone)]
pub struct PgSecurityEventOutbox {
    outbox_pool: PgPool,
    audit_pool: PgPool,
}

/// Result of one dispatcher pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DispatchSummary {
    /// Number of events successfully written to the audit table.
    pub delivered: u32,
    /// Number of events deferred for retry or dead-lettered.
    pub failed: u32,
}

impl PgSecurityEventOutbox {
    /// Creates a dispatcher. The outbox pool must use the dedicated worker role;
    /// the audit pool must use the INSERT-only audit-writer role.
    #[must_use]
    pub const fn new(outbox_pool: PgPool, audit_pool: PgPool) -> Self {
        Self {
            outbox_pool,
            audit_pool,
        }
    }

    /// Dispatches up to `limit` events with row-level leases and SKIP LOCKED.
    ///
    /// Audit inserts are idempotent through `source_outbox_id`, so a worker crash
    /// between audit insertion and marking the outbox row delivered is safe.
    ///
    /// # Errors
    /// Returns an error when claiming or updating outbox rows fails.
    #[allow(clippy::too_many_lines)]
    pub async fn dispatch_once(&self, limit: i64) -> Result<DispatchSummary, sqlx::Error> {
        let limit = limit.clamp(1, 100);
        let mut tx = self.outbox_pool.begin().await?;

        sqlx::query(
            "UPDATE app.security_event_outbox SET dead_lettered_at = now(), \
             locked_at = NULL, lease_token = NULL, last_error_code = 'lease_exhausted' \
             WHERE delivered_at IS NULL AND dead_lettered_at IS NULL \
               AND attempts >= max_attempts AND locked_at < now() - interval '2 minutes'",
        )
        .execute(&mut *tx)
        .await?;

        let rows = sqlx::query(
            "WITH candidates AS ( \
                 SELECT id FROM app.security_event_outbox \
                 WHERE delivered_at IS NULL AND dead_lettered_at IS NULL \
                   AND available_at <= now() AND attempts < max_attempts \
                   AND (locked_at IS NULL OR locked_at < now() - interval '2 minutes') \
                 ORDER BY available_at, created_at LIMIT $1 \
                 FOR UPDATE SKIP LOCKED \
             ) \
             UPDATE app.security_event_outbox AS events \
             SET locked_at = now(), lease_token = gen_random_uuid(), attempts = attempts + 1 \
             FROM candidates WHERE events.id = candidates.id \
             RETURNING events.id, events.event_type, events.actor_user_id, \
                 events.target_type, events.target_id, events.outcome, events.request_id, \
                 events.metadata, events.attempts, events.max_attempts, events.lease_token",
        )
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut summary = DispatchSummary::default();
        for row in rows {
            let id: uuid::Uuid = row.try_get("id")?;
            let lease_token: uuid::Uuid = row.try_get("lease_token")?;
            let result = async {
                let mut audit_tx = self.audit_pool.begin().await?;
                let receipt = sqlx::query_scalar::<_, uuid::Uuid>(
                    "INSERT INTO app.audit_delivery_receipts (source_outbox_id) \
                     VALUES ($1) ON CONFLICT DO NOTHING RETURNING source_outbox_id",
                )
                .bind(id)
                .fetch_optional(&mut *audit_tx)
                .await?;

                if receipt.is_some() {
                    sqlx::query(
                        "INSERT INTO app.audit_events \
                         (source_outbox_id, actor_user_id, action, target_type, target_id, \
                          outcome, request_id, metadata) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    )
                    .bind(id)
                    .bind(row.try_get::<Option<uuid::Uuid>, _>("actor_user_id")?)
                    .bind(row.try_get::<String, _>("event_type")?)
                    .bind(row.try_get::<Option<String>, _>("target_type")?)
                    .bind(row.try_get::<Option<String>, _>("target_id")?)
                    .bind(row.try_get::<String, _>("outcome")?)
                    .bind(row.try_get::<Option<uuid::Uuid>, _>("request_id")?)
                    .bind(row.try_get::<serde_json::Value, _>("metadata")?)
                    .execute(&mut *audit_tx)
                    .await?;
                }

                audit_tx.commit().await
            }
            .await;

            match result {
                Ok(()) => {
                    sqlx::query(
                        "UPDATE app.security_event_outbox SET delivered_at = now(), \
                         locked_at = NULL, lease_token = NULL, last_error_code = NULL \
                         WHERE id = $1 AND lease_token = $2 AND delivered_at IS NULL",
                    )
                    .bind(id)
                    .bind(lease_token)
                    .execute(&self.outbox_pool)
                    .await?;
                    summary.delivered += 1;
                }
                Err(_error) => {
                    // Persist only a stable error code; never store database error
                    // strings that could contain SQL or user-provided values.
                    let attempts: i32 = row.try_get("attempts")?;
                    let max_attempts: i32 = row.try_get("max_attempts")?;
                    let dead_letter = attempts >= max_attempts;
                    sqlx::query(
                        "UPDATE app.security_event_outbox SET \
                         dead_lettered_at = CASE WHEN $3 THEN now() ELSE NULL END, \
                         available_at = CASE WHEN $3 THEN available_at ELSE \
                           now() + make_interval(secs => LEAST(3600, (power(2, LEAST(attempts, 10)))::int)) END, \
                         locked_at = NULL, lease_token = NULL, \
                         last_error_code = 'audit_persist_failed' \
                         WHERE id = $1 AND lease_token = $2 AND delivered_at IS NULL",
                    )
                    .bind(id)
                    .bind(lease_token)
                    .bind(dead_letter)
                    .execute(&self.outbox_pool)
                    .await?;
                    error!(event_id = %id, "security audit outbox delivery failed");
                    summary.failed += 1;
                }
            }
        }

        if summary.delivered > 0 || summary.failed > 0 {
            info!(
                delivered = summary.delivered,
                failed = summary.failed,
                "security outbox pass completed"
            );
        }
        Ok(summary)
    }
}
