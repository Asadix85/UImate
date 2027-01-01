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

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn row_level_security_is_user_scoped_and_fails_closed() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");

    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
        .await
        .expect("load SQL migrations");
    migrator.run(&pool).await.expect("apply migrations");

    let role_exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_rls_test')")
            .fetch_one(&pool)
            .await
            .expect("check whether the RLS test role already exists");

    if role_exists {
        sqlx::query("DROP OWNED BY uimate_rls_test")
            .execute(&pool)
            .await
            .expect("remove privileges from previous RLS test role");
        sqlx::query("DROP ROLE uimate_rls_test")
            .execute(&pool)
            .await
            .expect("drop previous RLS test role");
    }

    sqlx::query("CREATE ROLE uimate_rls_test NOLOGIN")
        .execute(&pool)
        .await
        .expect("create non-superuser RLS test role");

    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant schema usage");
    sqlx::query("GRANT SELECT, INSERT, DELETE ON ALL TABLES IN SCHEMA app TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant basic table privileges for RLS test");
    sqlx::query("GRANT UPDATE ON app.user_profiles TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant profile updates");
    sqlx::query("GRANT UPDATE (revoked_at, last_seen_at) ON app.user_sessions TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant only session revocation and last-seen updates");
    sqlx::query("GRANT UPDATE (consumed_at) ON app.account_link_challenges TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant only challenge consumption updates");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant RLS context helper");

    let user_a: String =
        sqlx::query_scalar("INSERT INTO app.users DEFAULT VALUES RETURNING id::text")
            .fetch_one(&pool)
            .await
            .expect("create synthetic user A");
    let user_b: String =
        sqlx::query_scalar("INSERT INTO app.users DEFAULT VALUES RETURNING id::text")
            .fetch_one(&pool)
            .await
            .expect("create synthetic user B");

    sqlx::query("INSERT INTO app.user_profiles(user_id, display_name) VALUES ($1::uuid, 'User A')")
        .bind(&user_a)
        .execute(&pool)
        .await
        .expect("create user A profile");
    sqlx::query("INSERT INTO app.user_profiles(user_id, display_name) VALUES ($1::uuid, 'User B')")
        .bind(&user_b)
        .execute(&pool)
        .await
        .expect("create user B profile");

    let session_a: String = sqlx::query_scalar(
        "INSERT INTO app.user_sessions(user_id, token_hash, expires_at) VALUES ($1::uuid, decode(repeat('11', 32), 'hex'), now() + interval '1 day') RETURNING id::text",
    )
    .bind(&user_a)
    .fetch_one(&pool)
    .await
    .expect("create synthetic session for user A");

    let mut owner_tx = pool.begin().await.expect("begin user A transaction");
    sqlx::query("SET LOCAL ROLE uimate_rls_test")
        .execute(&mut *owner_tx)
        .await
        .expect("assume non-superuser role");
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(&user_a)
        .execute(&mut *owner_tx)
        .await
        .expect("set transaction-local user A context");

    let visible_profiles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM app.user_profiles")
        .fetch_one(&mut *owner_tx)
        .await
        .expect("read user-scoped profiles");
    assert_eq!(visible_profiles, 1, "user A must see only their profile");

    let cross_user_update = sqlx::query(
        "UPDATE app.user_profiles SET display_name = 'tampered' WHERE user_id = $1::uuid",
    )
    .bind(&user_b)
    .execute(&mut *owner_tx)
    .await
    .expect("cross-user update should be filtered by RLS");
    assert_eq!(
        cross_user_update.rows_affected(),
        0,
        "user A must not update user B's profile"
    );

    let cross_user_insert = sqlx::query(
        "INSERT INTO app.user_profiles(user_id, display_name) VALUES ($1::uuid, 'forged')",
    )
    .bind(&user_b)
    .execute(&mut *owner_tx)
    .await;
    assert!(
        cross_user_insert.is_err(),
        "RLS must reject inserts owned by another user"
    );

    owner_tx
        .rollback()
        .await
        .expect("rollback user A transaction");

    // The same single pooled connection is reused. Transaction-local context
    // must not leak into the next transaction.
    let mut no_context_tx = pool.begin().await.expect("begin no-context transaction");
    sqlx::query("SET LOCAL ROLE uimate_rls_test")
        .execute(&mut *no_context_tx)
        .await
        .expect("assume non-superuser role without setting a user");
    let visible_users_without_context: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM app.users")
        .fetch_one(&mut *no_context_tx)
        .await
        .expect("read users without context");
    assert_eq!(
        visible_users_without_context, 0,
        "RLS must fail closed when app.user_id is absent"
    );

    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(&user_a)
        .execute(&mut *no_context_tx)
        .await
        .expect("set user A context before testing privileged writes");

    let self_grant = sqlx::query(
        "INSERT INTO app.role_assignments(user_id, role_key) VALUES ($1::uuid, 'admin')",
    )
    .bind(&user_a)
    .execute(&mut *no_context_tx)
    .await;
    assert!(
        self_grant.is_err(),
        "ordinary runtime users must not grant themselves admin"
    );

    let forged_audit_event = sqlx::query(
        "INSERT INTO app.audit_events(actor_user_id, action, outcome) VALUES ($1::uuid, 'fake.admin.grant', 'success')",
    )
    .bind(&user_a)
    .execute(&mut *no_context_tx)
    .await;
    assert!(
        forged_audit_event.is_err(),
        "ordinary runtime users must not write privileged audit events"
    );

    no_context_tx
        .rollback()
        .await
        .expect("rollback no-context transaction");

    let mut session_tx = pool
        .begin()
        .await
        .expect("begin session privilege transaction");
    sqlx::query("SET LOCAL ROLE uimate_rls_test")
        .execute(&mut *session_tx)
        .await
        .expect("assume non-superuser role for session privilege test");
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(&user_a)
        .execute(&mut *session_tx)
        .await
        .expect("set user A context for session privilege test");

    let extend_session = sqlx::query(
        "UPDATE app.user_sessions SET expires_at = now() + interval '30 days' WHERE id = $1::uuid",
    )
    .bind(&session_a)
    .execute(&mut *session_tx)
    .await;
    assert!(
        extend_session.is_err(),
        "ordinary users must not extend their own session expiry"
    );
    session_tx
        .rollback()
        .await
        .expect("rollback session privilege transaction");

    pool.close().await;
}
