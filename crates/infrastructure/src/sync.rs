//! User-scoped PostgreSQL persistence for connector sync runs and checkpoints.

#![forbid(unsafe_code)]

use sqlx::{PgPool, Row};
use uimate_application::connectors::{ConnectorRecord, SyncCursor, SyncResource};
use uimate_domain::UserId;

/// Counts for one atomically committed connector page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncPageSummary {
    /// Number of upstream records in this page.
    pub seen: u32,
    /// Number of records inserted for the first time.
    pub created: u32,
    /// Number of records that already existed and were refreshed.
    pub refreshed: u32,
}

/// PostgreSQL connector-sync repository using the ordinary RLS runtime pool.
#[derive(Clone)]
pub struct PgSyncRepository {
    pool: PgPool,
}

impl PgSyncRepository {
    /// Creates the repository from the ordinary non-BYPASSRLS runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Creates a queued sync run for a user-owned connector account.
    ///
    /// # Errors
    /// Returns a database error when ownership or persistence checks fail.
    pub async fn begin_run(
        &self,
        user_id: UserId,
        connector_account_id: uuid::Uuid,
        request_id: Option<uuid::Uuid>,
    ) -> Result<uuid::Uuid, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let id = sqlx::query_scalar(
            "INSERT INTO app.sync_runs (user_id, connector_account_id, request_id) \
             VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(connector_account_id)
        .bind(request_id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Marks a queued run as started.
    ///
    /// # Errors
    /// Returns a database error when persistence fails.
    pub async fn start_run(
        &self,
        user_id: UserId,
        run_id: uuid::Uuid,
    ) -> Result<bool, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let result = sqlx::query(
            "UPDATE app.sync_runs SET status = 'running', started_at = COALESCE(started_at, now()) \
             WHERE id = $1 AND user_id = $2 AND status = 'queued'",
        )
        .bind(run_id)
        .bind(user_id.as_uuid())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(result.rows_affected() == 1)
    }

    /// Upserts a page and advances its checkpoint in the same transaction.
    ///
    /// When has_more is true, a cursor is required. Replaying a page is safe
    /// because connector records have a unique upstream identity per account/resource.
    ///
    /// # Errors
    /// Returns a database error when the run is not active, ownership fails or persistence fails.
    pub async fn commit_page(
        &self,
        user_id: UserId,
        run_id: uuid::Uuid,
        connector_account_id: uuid::Uuid,
        resource: SyncResource,
        records: &[ConnectorRecord],
        next_cursor: Option<&SyncCursor>,
        has_more: bool,
    ) -> Result<SyncPageSummary, sqlx::Error> {
        if has_more && next_cursor.is_none() {
            return Err(sqlx::Error::Protocol(
                "a continuation page requires a cursor".to_owned(),
            ));
        }
        if records.iter().any(|record| record.resource() != resource) {
            return Err(sqlx::Error::Protocol(
                "connector page contains a different resource type".to_owned(),
            ));
        }

        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;

        let active_run = sqlx::query_scalar::<_, uuid::Uuid>(
            "SELECT id FROM app.sync_runs \
             WHERE id = $1 AND user_id = $2 AND connector_account_id = $3 \
               AND status IN ('queued', 'running') FOR UPDATE",
        )
        .bind(run_id)
        .bind(user_id.as_uuid())
        .bind(connector_account_id)
        .fetch_optional(&mut *tx)
        .await?;
        if active_run.is_none() {
            return Err(sqlx::Error::Protocol(
                "sync run is not active for this user and connector account".to_owned(),
            ));
        }

        let mut summary = SyncPageSummary {
            seen: u32::try_from(records.len()).unwrap_or(u32::MAX),
            ..SyncPageSummary::default()
        };
        for record in records {
            let inserted = sqlx::query_scalar::<_, bool>(
                "INSERT INTO app.connector_records \
                 (user_id, connector_account_id, resource_type, external_id, source_revision, payload) \
                 VALUES ($1, $2, $3, $4, $5, $6::jsonb) \
                 ON CONFLICT (connector_account_id, resource_type, external_id) \
                 DO UPDATE SET source_revision = EXCLUDED.source_revision, \
                     payload = EXCLUDED.payload, last_seen_at = now(), \
                     updated_at = CASE \
                       WHEN app.connector_records.payload IS DISTINCT FROM EXCLUDED.payload \
                         OR app.connector_records.source_revision IS DISTINCT FROM EXCLUDED.source_revision \
                       THEN now() ELSE app.connector_records.updated_at END \
                 RETURNING (xmax = 0)",
            )
            .bind(user_id.as_uuid())
            .bind(connector_account_id)
            .bind(resource.as_str())
            .bind(record.external_id())
            .bind(record.revision())
            .bind(record.payload_json())
            .fetch_one(&mut *tx)
            .await?;
            if inserted {
                summary.created += 1;
            } else {
                summary.refreshed += 1;
            }
        }

        let cursor_json = next_cursor.map_or_else(|| "{}".to_owned(), |cursor| cursor.as_json().to_owned());
        sqlx::query(
            "INSERT INTO app.sync_checkpoints \
             (user_id, connector_account_id, resource_type, cursor, last_successful_sync_at) \
             VALUES ($1, $2, $3, $4::jsonb, CASE WHEN $5 THEN now() ELSE NULL END) \
             ON CONFLICT (connector_account_id, resource_type) DO UPDATE SET \
                 cursor = EXCLUDED.cursor, \
                 last_successful_sync_at = CASE WHEN $5 THEN now() \
                   ELSE app.sync_checkpoints.last_successful_sync_at END, updated_at = now()",
        )
        .bind(user_id.as_uuid())
        .bind(connector_account_id)
        .bind(resource.as_str())
        .bind(cursor_json)
        .bind(!has_more)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE app.sync_runs SET \
             status = CASE WHEN $2 THEN 'running' ELSE 'succeeded' END, \
             started_at = COALESCE(started_at, now()), \
             finished_at = CASE WHEN $2 THEN NULL ELSE now() END, \
             records_seen = records_seen + $3, records_created = records_created + $4, \
             records_updated = records_updated + $5 \
             WHERE id = $1 AND user_id = $6",
        )
        .bind(run_id)
        .bind(has_more)
        .bind(i32::try_from(summary.seen).unwrap_or(i32::MAX))
        .bind(i32::try_from(summary.created).unwrap_or(i32::MAX))
        .bind(i32::try_from(summary.refreshed).unwrap_or(i32::MAX))
        .bind(user_id.as_uuid())
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(summary)
    }
}

async fn set_user_context(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: UserId,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(user_id.as_uuid().to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}
