//! PostgreSQL-backed durable job queue with leases and idempotent enqueue.

#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgPool, Row};
use std::fmt;
use uuid::Uuid;

/// A leased durable job. Payload is intentionally redacted from Debug output.
#[derive(Clone)]
pub struct JobLease {
    id: Uuid,
    queue_name: String,
    job_type: String,
    payload: Value,
    attempts: i32,
    max_attempts: i32,
    lease_token: Uuid,
}

impl fmt::Debug for JobLease {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JobLease")
            .field("id", &self.id)
            .field("queue_name", &self.queue_name)
            .field("job_type", &self.job_type)
            .field("payload", &"[REDACTED]")
            .field("attempts", &self.attempts)
            .field("max_attempts", &self.max_attempts)
            .field("lease_token", &"[REDACTED]")
            .finish()
    }
}

impl JobLease {
    /// Returns the job identifier.
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// Returns the queue name.
    #[must_use]
    pub fn queue_name(&self) -> &str {
        &self.queue_name
    }

    /// Returns the stable job type.
    #[must_use]
    pub fn job_type(&self) -> &str {
        &self.job_type
    }

    /// Returns the validated JSON payload. Callers must still avoid logging it.
    #[must_use]
    pub const fn payload(&self) -> &Value {
        &self.payload
    }

    /// Returns the current delivery attempt number.
    #[must_use]
    pub const fn attempts(&self) -> i32 {
        self.attempts
    }

    /// Returns the maximum delivery attempts.
    #[must_use]
    pub const fn max_attempts(&self) -> i32 {
        self.max_attempts
    }

    /// Returns the lease token required to complete or reschedule this job.
    #[must_use]
    pub const fn lease_token(&self) -> Uuid {
        self.lease_token
    }
}

/// Least-privilege job scheduling adapter. Its pool should use the INSERT-only scheduler role.
#[derive(Clone)]
pub struct PgDurableJobScheduler {
    pool: PgPool,
}

impl PgDurableJobScheduler {
    /// Creates a scheduler from a dedicated enqueue-only database pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Enqueues a job idempotently using its caller-provided deduplication key.
    ///
    /// # Errors
    /// Returns a database error when persistence fails or constraints reject input.
    pub async fn enqueue(
        &self,
        queue_name: &str,
        job_type: &str,
        payload: &Value,
        dedupe_key: &str,
        run_at: DateTime<Utc>,
        max_attempts: i32,
    ) -> Result<Uuid, sqlx::Error> {
        let row = sqlx::query(
            "INSERT INTO app.durable_jobs \\
             (queue_name, job_type, payload, dedupe_key, run_at, max_attempts) \\
             VALUES ($1, $2, $3, $4, $5, $6) \\
             ON CONFLICT (dedupe_key) DO UPDATE SET dedupe_key = EXCLUDED.dedupe_key \\
             RETURNING id",
        )
        .bind(queue_name)
        .bind(job_type)
        .bind(payload)
        .bind(dedupe_key)
        .bind(run_at)
        .bind(max_attempts.clamp(1, 50))
        .fetch_one(&self.pool)
        .await?;
        row.try_get("id")
    }
}

/// PostgreSQL durable queue. Use a dedicated worker database login.
#[derive(Clone)]
pub struct PgDurableJobQueue {
    pool: PgPool,
}

impl PgDurableJobQueue {
    /// Creates a queue adapter from the worker database pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Claims due jobs for one queue. Expired leases can be reclaimed after a crash.
    ///
    /// # Errors
    /// Returns a database error when the lease transaction fails.
    pub async fn claim(
        &self,
        queue_name: &str,
        limit: i64,
        lease_seconds: i32,
    ) -> Result<Vec<JobLease>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "UPDATE app.durable_jobs SET status = 'dead', lease_token = NULL, \
             leased_until = NULL, last_error_code = 'lease_exhausted', updated_at = now() \
             WHERE queue_name = $1 AND status = 'leased' AND attempts >= max_attempts \
               AND leased_until < now()",
        )
        .bind(queue_name)
        .execute(&mut *tx)
        .await?;

        let rows = sqlx::query(
            "WITH candidates AS ( \
                 SELECT id FROM app.durable_jobs \
                 WHERE queue_name = $1 AND attempts < max_attempts \
                   AND (status = 'pending' AND run_at <= now() \
                     OR status = 'leased' AND leased_until < now()) \
                 ORDER BY run_at, created_at LIMIT $2 FOR UPDATE SKIP LOCKED \
             ) \
             UPDATE app.durable_jobs AS jobs SET status = 'leased', \
                 lease_token = gen_random_uuid(), \
                 leased_until = now() + make_interval(secs => $3), \
                 attempts = jobs.attempts + 1, updated_at = now() \
             FROM candidates WHERE jobs.id = candidates.id \
             RETURNING jobs.id, jobs.queue_name, jobs.job_type, jobs.payload, \
                 jobs.attempts, jobs.max_attempts, jobs.lease_token",
        )
        .bind(queue_name)
        .bind(limit.clamp(1, 100))
        .bind(lease_seconds.clamp(10, 3600))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        rows.into_iter()
            .map(|row| {
                Ok(JobLease {
                    id: row.try_get("id")?,
                    queue_name: row.try_get("queue_name")?,
                    job_type: row.try_get("job_type")?,
                    payload: row.try_get("payload")?,
                    attempts: row.try_get("attempts")?,
                    max_attempts: row.try_get("max_attempts")?,
                    lease_token: row.try_get("lease_token")?,
                })
            })
            .collect()
    }

    /// Marks a job complete only when the caller still owns its lease.
    ///
    /// # Errors
    /// Returns a database error when the state transition fails.
    pub async fn complete(&self, job: &JobLease) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            "UPDATE app.durable_jobs SET status = 'succeeded', completed_at = now(), \
             lease_token = NULL, leased_until = NULL, updated_at = now() \
             WHERE id = $1 AND status = 'leased' AND lease_token = $2",
        )
        .bind(job.id)
        .bind(job.lease_token)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() == 1)
    }

    /// Reschedules a failed job with bounded backoff, or dead-letters it at exhaustion.
    ///
    /// # Errors
    /// Returns a database error when the state transition fails.
    pub async fn retry(
        &self,
        job: &JobLease,
        error_code: &str,
        delay_seconds: i32,
    ) -> Result<bool, sqlx::Error> {
        if !valid_error_code(error_code) {
            return Ok(false);
        }
        let result = sqlx::query(
            "UPDATE app.durable_jobs SET \
             status = CASE WHEN attempts >= max_attempts THEN 'dead' ELSE 'pending' END, \
             run_at = now() + make_interval(secs => $3), \
             lease_token = NULL, leased_until = NULL, last_error_code = $4, \
             updated_at = now() \
             WHERE id = $1 AND status = 'leased' AND lease_token = $2",
        )
        .bind(job.id)
        .bind(job.lease_token)
        .bind(delay_seconds.clamp(1, 86_400))
        .bind(error_code)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() == 1)
    }
}

fn valid_error_code(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'.' | b'-')
        })
}
