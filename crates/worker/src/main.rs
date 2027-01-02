//! Durable background worker for security outbox and system jobs.

#![forbid(unsafe_code)]

use std::{env, time::Duration};

use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use tokio::time::{MissedTickBehavior, interval};
use tracing::{error, info, warn};
use uimate_infrastructure::{jobs::PgDurableJobQueue, outbox::PgSecurityEventOutbox};

const QUEUE_NAME: &str = "system";
const CLAIM_LIMIT: i64 = 20;
const LEASE_SECONDS: i32 = 120;
const OUTBOX_BATCH_LIMIT: i64 = 50;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("uimate_worker=info"));
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .init();

    let job_url = required_env("JOB_DATABASE_URL")?;
    let outbox_url = required_env("OUTBOX_DATABASE_URL")?;
    let audit_url = required_env("AUDIT_DATABASE_URL")?;

    let job_pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&job_url)
        .await?;
    let outbox_pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&outbox_url)
        .await?;
    let audit_pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&audit_url)
        .await?;

    let jobs = PgDurableJobQueue::new(job_pool.clone());
    let outbox = PgSecurityEventOutbox::new(outbox_pool.clone(), audit_pool.clone());
    info!("UImate worker started");

    let mut tick = interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            Ok(()) = tokio::signal::ctrl_c() => {
                info!("worker shutdown requested");
                break;
            }
            _ = tick.tick() => {
                if let Err(_error) = run_once(&jobs, &outbox).await {
                    error!("worker pass failed; durable leases will be recovered by PostgreSQL");
                }
            }
        }
    }

    job_pool.close().await;
    outbox_pool.close().await;
    audit_pool.close().await;
    info!("UImate worker stopped");
    Ok(())
}

async fn run_once(
    jobs: &PgDurableJobQueue,
    outbox: &PgSecurityEventOutbox,
) -> Result<(), sqlx::Error> {
    let summary = outbox.dispatch_once(OUTBOX_BATCH_LIMIT).await?;
    if summary.delivered > 0 || summary.failed > 0 {
        info!(
            delivered = summary.delivered,
            failed = summary.failed,
            "security outbox batch processed"
        );
    }

    let leases = jobs.claim(QUEUE_NAME, CLAIM_LIMIT, LEASE_SECONDS).await?;
    for job in leases {
        match job.job_type() {
            "security.outbox.dispatch" => {
                let limit = requested_outbox_limit(job.payload());
                match outbox.dispatch_once(limit).await {
                    Ok(summary) => {
                        if jobs.complete(&job).await? {
                            info!(
                                delivered = summary.delivered,
                                failed = summary.failed,
                                "scheduled security outbox dispatch completed"
                            );
                        } else {
                            warn!("scheduled outbox job lease was no longer owned");
                        }
                    }
                    Err(_error) => {
                        let _ = jobs.retry(&job, "outbox_dispatch_failed", 30).await?;
                    }
                }
            }
            _ => {
                // Unknown job types are never silently acknowledged. They remain
                // durable and eventually dead-letter after the configured attempts.
                let _ = jobs.retry(&job, "handler_not_registered", 300).await?;
                warn!("durable job has no registered handler");
            }
        }
    }
    Ok(())
}

fn required_env(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    env::var(name).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{name} must be set for the worker"),
        )
        .into()
    })
}

fn requested_outbox_limit(payload: &Value) -> i64 {
    payload
        .get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(OUTBOX_BATCH_LIMIT)
        .clamp(1, 100)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::requested_outbox_limit;

    #[test]
    fn outbox_batch_limit_is_bounded_and_defaults_safely() {
        assert_eq!(requested_outbox_limit(&json!({})), 50);
        assert_eq!(requested_outbox_limit(&json!({"limit": 25})), 25);
        assert_eq!(requested_outbox_limit(&json!({"limit": 0})), 1);
        assert_eq!(requested_outbox_limit(&json!({"limit": 1000})), 100);
        assert_eq!(requested_outbox_limit(&json!({"limit": "all"})), 50);
    }
}
