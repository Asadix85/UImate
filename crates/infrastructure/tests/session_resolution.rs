//! PostgreSQL integration test for the pre-context session authentication boundary.

use std::{env, path::Path};

use chrono::{Duration, Utc};
use sqlx::{Row, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATIONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../migrations");

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn session_resolver_bypasses_rls_only_through_narrow_definer_function() {
    let Ok(database_url) = env::var("UIMATE_TEST_DATABASE_URL") else {
        return;
    };

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("connect to disposable PostgreSQL test database");

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let migrations_dir = manifest_dir.join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(&migrations_dir)
        .await
        .expect("load repository migrations");
    migrator
        .run(&pool)
        .await
        .expect("apply all migrations to an empty database");

    let mut transaction = pool.begin().await.expect("begin isolated test transaction");

    sqlx::query(
        "CREATE ROLE uimate_auth_lookup NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS",
    )
    .execute(&mut *transaction)
    .await
    .expect("create isolated resolver role");
    sqlx::query(
        "ALTER ROLE uimate_auth_lookup NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION BYPASSRLS",
    )
    .execute(&mut *transaction)
    .await
    .expect("enable narrowly scoped RLS bypass");
    sqlx::query(
        "CREATE ROLE uimate_runtime NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS",
    )
    .execute(&mut *transaction)
    .await
    .expect("create ordinary runtime role");

    sqlx::query("GRANT USAGE, CREATE ON SCHEMA app TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("grant temporary function ownership rights");
    sqlx::query("GRANT SELECT ON app.users, app.user_sessions TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("grant minimal resolver table access");
    sqlx::query("ALTER FUNCTION app.resolve_session(text) OWNER TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("transfer function to restricted definer role");
    sqlx::query("REVOKE CREATE ON SCHEMA app FROM uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("remove temporary schema creation privilege");
    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant runtime schema access");
    sqlx::query("GRANT SELECT ON app.users, app.user_sessions TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant ordinary runtime read privileges");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.resolve_session(text) TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant runtime access to resolver");
    sqlx::query("REVOKE ALL ON FUNCTION app.current_user_id() FROM PUBLIC")
        .execute(&mut *transaction)
        .await
        .expect("remove public RLS context helper access");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant runtime RLS context helper access");

    let active_user = Uuid::new_v4();
    let suspended_user = Uuid::new_v4();
    sqlx::query("INSERT INTO app.users (id, status) VALUES ($1, 'active'), ($2, 'suspended')")
        .bind(active_user)
        .bind(suspended_user)
        .execute(&mut *transaction)
        .await
        .expect("insert synthetic user fixtures");

    let valid_token = "test-session-token-valid";
    let expired_token = "test-session-token-expired";
    let revoked_token = "test-session-token-revoked";
    let suspended_token = "test-session-token-suspended";
    let now = Utc::now();
    let expires = now + Duration::hours(1);
    for (user_id, token, created_at, expiry, revoked) in [
        (active_user, valid_token, now, expires, false),
        (
            active_user,
            expired_token,
            now - Duration::hours(2),
            now - Duration::minutes(1),
            false,
        ),
        (active_user, revoked_token, now, expires, true),
        (suspended_user, suspended_token, now, expires, false),
    ] {
        sqlx::query(
            "INSERT INTO app.user_sessions (user_id, token_hash, created_at, expires_at, revoked_at) \
             VALUES ($1, sha256(convert_to($2, 'UTF8')), $3, $4, CASE WHEN $5 THEN now() ELSE NULL END)",
        )
        .bind(user_id)
        .bind(token)
        .bind(created_at)
        .bind(expiry)
        .bind(revoked)
        .execute(&mut *transaction)
        .await
        .expect("insert synthetic session fixture");
    }

    sqlx::query("SET LOCAL ROLE uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("assume ordinary runtime role");

    let visible_sessions: i64 = sqlx::query("SELECT count(*) AS count FROM app.user_sessions")
        .fetch_one(&mut *transaction)
        .await
        .expect("query tenant table without user context")
        .get("count");
    assert_eq!(
        visible_sessions, 0,
        "RLS must deny session rows before identity is known"
    );

    let resolved =
        sqlx::query("SELECT session_id, user_id, expires_at FROM app.resolve_session($1)")
            .bind(valid_token)
            .fetch_one(&mut *transaction)
            .await
            .expect("resolve valid token through restricted function");
    assert_eq!(resolved.get::<Uuid, _>("user_id"), active_user);

    for token in [
        expired_token,
        revoked_token,
        suspended_token,
        "unknown-token",
    ] {
        let result = sqlx::query("SELECT session_id FROM app.resolve_session($1)")
            .bind(token)
            .fetch_optional(&mut *transaction)
            .await
            .expect("invalid token lookup is a normal miss");
        assert!(result.is_none(), "token must not resolve: {token}");
    }

    transaction
        .rollback()
        .await
        .expect("rollback all role and data fixtures");
    pool.close().await;
}
