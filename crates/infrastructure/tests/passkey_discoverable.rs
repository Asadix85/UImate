//! PostgreSQL integration tests for discoverable passkey sign-in.

use std::{env, path::Path};

use chrono::{Duration, Utc};
use serde_json::json;
use sqlx::{Row, postgres::PgPoolOptions};
use uimate_infrastructure::{passkey_repository::PgPasskeyRepository, passkeys::PasskeyProvider};
use url::Url;
use uuid::Uuid;

static MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../migrations");

#[tokio::test]
async fn discoverable_challenge_is_unbound_and_server_state_is_not_returned() {
    let Ok(database_url) = env::var("UIMATE_TEST_DATABASE_URL") else {
        return;
    };

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connect to disposable PostgreSQL test database");
    let migrator = sqlx::migrate::Migrator::new(Path::new(MIGRATIONS_DIR))
        .await
        .expect("load repository migrations");
    migrator
        .run(&pool)
        .await
        .expect("apply migrations to disposable database");

    let provider = PasskeyProvider::new(
        "localhost",
        Url::parse("http://localhost:5173").expect("local WebAuthn origin"),
        "UImate",
    )
    .expect("valid local WebAuthn provider");
    let repository = PgPasskeyRepository::new(pool.clone());
    let expires_at = Utc::now() + Duration::minutes(5);
    let grant = repository
        .start_discoverable_authentication(&provider, expires_at)
        .await
        .expect("persist discoverable challenge");

    assert!(grant.response().pointer("/publicKey/challenge").is_some());
    assert!(grant.response().get("state_payload").is_none());

    let row = sqlx::query(
        "SELECT user_id, ceremony, state_payload, expires_at, consumed_at \
         FROM app.webauthn_challenges WHERE id = $1",
    )
    .bind(grant.challenge_id())
    .fetch_one(&pool)
    .await
    .expect("read persisted challenge fixture");

    assert_eq!(row.get::<Option<Uuid>, _>("user_id"), None);
    assert_eq!(row.get::<String, _>("ceremony"), "authentication");
    assert!(row.get::<serde_json::Value, _>("state_payload").is_object());
    assert!(row.get::<chrono::DateTime<Utc>, _>("expires_at") <= expires_at);
    assert_eq!(
        row.get::<Option<chrono::DateTime<Utc>>, _>("consumed_at"),
        None
    );

    // A malformed assertion cannot be used to mint a session. The repository
    // rejects it before trusting a user handle or looking up a credential.
    let failed = repository
        .finish_discoverable_authentication(
            &provider,
            grant.challenge_id(),
            &json!({"id": "not-a-valid-credential"}),
            &"a".repeat(64),
            Utc::now() + Duration::days(1),
        )
        .await;
    assert!(failed.is_err());

    let sessions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM app.user_sessions WHERE token_hash = sha256(convert_to($1, 'UTF8'))",
    )
    .bind("a".repeat(64))
    .fetch_one(&pool)
    .await
    .expect("verify failed assertion created no session");
    assert_eq!(sessions, 0);

    pool.close().await;
}
