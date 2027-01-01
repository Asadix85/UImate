//! Integration tests for the PostgreSQL migration set.

use std::path::PathBuf;

use sqlx::{Row, postgres::PgPoolOptions};

#[tokio::test]
async fn migrations_apply_to_empty_postgres_database() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");

    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
        .await
        .expect("load SQL migrations");

    migrator
        .run(&pool)
        .await
        .expect("apply migrations to an empty database");

    let row = sqlx::query(
        "SELECT EXISTS (SELECT 1 FROM information_schema.schemata WHERE schema_name = 'app') AS exists",
    )
    .fetch_one(&pool)
    .await
    .expect("query migrated schema");

    let schema_exists: bool = row.try_get("exists").expect("read schema existence");
    assert!(schema_exists, "the app schema should exist after migration");

    pool.close().await;
}
