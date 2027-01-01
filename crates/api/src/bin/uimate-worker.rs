//! Standalone durable security outbox worker.

use std::{env, time::Duration};

use sqlx::postgres::PgPoolOptions;
use tokio::time::MissedTickBehavior;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;
use uimate_infrastructure::outbox::PgSecurityEventOutbox;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("uimate_worker=info")),
        )
        .init();

    let outbox_url = env::var("OUTBOX_DATABASE_URL")
        .map_err(|_| "OUTBOX_DATABASE_URL must use the dedicated outbox-worker role")?;
    let audit_url = env::var("AUDIT_DATABASE_URL")
        .map_err(|_| "AUDIT_DATABASE_URL must use the INSERT-only audit-writer role")?;

    let outbox_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&outbox_url)
        .await?;
    let audit_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&audit_url)
        .await?;
    let dispatcher = PgSecurityEventOutbox::new(outbox_pool, audit_pool);

    let mut tick = tokio::time::interval(Duration::from_millis(750));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    info!("security outbox worker started");

    loop {
        tick.tick().await;
        match dispatcher.dispatch_once(32).await {
            Ok(summary) if summary.delivered > 0 || summary.failed > 0 => {
                info!(
                    delivered = summary.delivered,
                    failed = summary.failed,
                    "outbox batch processed"
                );
            }
            Ok(_) => {}
            Err(_) => error!("outbox database operation failed; retrying on next tick"),
        }
    }
}
