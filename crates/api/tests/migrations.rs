//! Integration tests for the PostgreSQL migration set.

use std::{future::Future, path::PathBuf, str::FromStr};

use chrono::Duration;
use sqlx::{
    Row,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use uimate_application::{
    academic::{AcademicEventDraft, AcademicEventType, ManualTaskDraft, TaskPriority},
    account_links::{
        AccountLinkService, CompleteLinkOutcome, LinkChallengePolicy, ProviderProofVerifier,
        ProviderVerificationError, UnlinkOutcome, VerifiedProviderSubject,
    },
    audit::{AuditEvent, AuditOutcome, AuditWriter},
    connectors::{ConnectorRecord, SyncCursor, SyncResource},
    roles::{PrivilegedRole, RoleChangeOutcome, RoleManagementService, RoleQueryService},
    sessions::{SessionError, SessionPolicy, SessionRepository, SessionService},
};
use uimate_domain::{ProviderKey, UserId};
use uimate_infrastructure::{
    academic::PgAcademicRepository,
    account_links::{PgAccountLinkRepository, SystemAccountLinkClock, UuidLinkChallengeIssuer},
    audit::PgAuditWriter,
    jobs::{PgDurableJobQueue, PgDurableJobScheduler},
    outbox::PgSecurityEventOutbox,
    passkey_repository::PgPasskeyRepository,
    roles::{PgRoleAssignmentRepository, PgRoleQueryRepository},
    sessions::{PgSessionRepository, SystemSessionClock, UuidSessionTokenIssuer},
    sync::PgSyncRepository,
};

#[tokio::test]
async fn migrations_apply_to_empty_postgres_database() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");

    let mut test_lock = pool
        .begin()
        .await
        .expect("begin integration-test lock transaction");
    sqlx::query("SELECT pg_advisory_xact_lock(741234, 20270101)")
        .execute(&mut *test_lock)
        .await
        .expect("serialize PostgreSQL integration tests");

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

    test_lock
        .rollback()
        .await
        .expect("release integration-test lock");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn row_level_security_is_user_scoped_and_fails_closed() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");

    let mut test_lock = pool
        .begin()
        .await
        .expect("begin integration-test lock transaction");
    sqlx::query("SELECT pg_advisory_xact_lock(741234, 20270101)")
        .execute(&mut *test_lock)
        .await
        .expect("serialize PostgreSQL integration tests");

    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
        .await
        .expect("load SQL migrations");
    migrator.run(&pool).await.expect("apply migrations");

    let role_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_rls_test')",
    )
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

    sqlx::query("CREATE ROLE uimate_rls_test LOGIN PASSWORD 'uimate_test_role_pw'")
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
    sqlx::query("GRANT UPDATE (revoked_at) ON app.passkey_credentials TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant only passkey revocation updates");
    sqlx::query("REVOKE INSERT, UPDATE, DELETE ON app.audit_events FROM uimate_rls_test")
        .execute(&pool)
        .await
        .expect("ordinary runtime role must not mutate audit events");

    sqlx::query("GRANT UPDATE (consumed_at) ON app.account_link_challenges TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant only challenge consumption updates");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant RLS context helper");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.resolve_session(text) TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant session resolver for idle-expiry integration test");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.rotate_session(text, text, timestamptz, text) TO uimate_rls_test")
        .execute(&pool)
        .await
        .expect("grant atomic rotation function for session integration test");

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

    let first_user_id =
        UserId::from_uuid(uuid::Uuid::parse_str(&user_a).expect("synthetic user A id is a UUID"));
    let second_user_id =
        UserId::from_uuid(uuid::Uuid::parse_str(&user_b).expect("synthetic user B id is a UUID"));

    // Exercise the real adapter over a direct, non-superuser login rather than
    // relying only on SET ROLE in a superuser-owned test connection.
    let role_options = PgConnectOptions::from_str(&database_url)
        .expect("parse test database URL")
        .username("uimate_rls_test")
        .password("uimate_test_role_pw");
    let role_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(role_options)
        .await
        .expect("connect through least-privilege session runtime role");

    let session_service = SessionService::new(
        PgSessionRepository::new(role_pool.clone()),
        UuidSessionTokenIssuer,
        SystemSessionClock,
        SessionPolicy::new(Duration::hours(1)).expect("valid test session policy"),
    );

    let first = session_service
        .create(first_user_id, Some("CI integration test".to_owned()))
        .await
        .expect("create session using the runtime role");
    let first_token = first.token().expose().to_owned();

    let stored_hash: Vec<u8> =
        sqlx::query_scalar("SELECT token_hash FROM app.user_sessions WHERE id = $1")
            .bind(first.id().as_uuid())
            .fetch_one(&pool)
            .await
            .expect("read stored token digest as database owner");
    let expected_hash: Vec<u8> = sqlx::query_scalar("SELECT sha256(convert_to($1, 'UTF8'))")
        .bind(&first_token)
        .fetch_one(&pool)
        .await
        .expect("compute expected SHA-256 digest in PostgreSQL");
    assert_eq!(
        stored_hash, expected_hash,
        "only the SHA-256 digest is stored"
    );
    assert_ne!(stored_hash.as_slice(), first_token.as_bytes());

    let cross_user_rotation = session_service
        .rotate(second_user_id, &first_token, None)
        .await;
    assert!(
        matches!(cross_user_rotation, Err(SessionError::InvalidSession)),
        "a different user must not rotate the session"
    );

    let (rotation_a, rotation_b) = tokio::join!(
        session_service.rotate(first_user_id, &first_token, None),
        session_service.rotate(first_user_id, &first_token, None)
    );
    assert_ne!(
        rotation_a.is_ok(),
        rotation_b.is_ok(),
        "concurrent database rotations must have exactly one winner"
    );
    let second = rotation_a.or(rotation_b).expect("one rotation succeeds");
    let second_token = second.token().expose().to_owned();

    assert!(
        !session_service
            .logout(first_user_id, &first_token)
            .await
            .expect("logout rotated predecessor"),
        "the predecessor is already revoked"
    );
    assert!(
        session_service
            .logout(first_user_id, &second_token)
            .await
            .expect("logout current session")
    );

    let third = session_service
        .create(first_user_id, None)
        .await
        .expect("create session before revoke-all");
    let fourth = session_service
        .create(first_user_id, None)
        .await
        .expect("create second session before revoke-all");
    assert_eq!(
        session_service
            .revoke_all(first_user_id)
            .await
            .expect("revoke all sessions"),
        2
    );
    assert!(
        !session_service
            .logout(first_user_id, third.token().expose())
            .await
            .expect("revoked third session"),
    );
    assert!(
        !session_service
            .logout(first_user_id, fourth.token().expose())
            .await
            .expect("revoked fourth session"),
    );

    let lifecycle_counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT
            COUNT(*) FILTER (WHERE event_type = 'session.created'),
            COUNT(*) FILTER (WHERE event_type = 'session.rotated'),
            COUNT(*) FILTER (WHERE event_type = 'session.revoked')
         FROM app.security_event_outbox WHERE actor_user_id = $1",
    )
    .bind(first_user_id.as_uuid())
    .fetch_one(&pool)
    .await
    .expect("read transactional session lifecycle events");
    assert_eq!(lifecycle_counts, (3, 1, 3));

    let token_leaks: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM app.security_event_outbox
         WHERE actor_user_id = $1 AND metadata::text LIKE '%' || $2 || '%'",
    )
    .bind(first_user_id.as_uuid())
    .bind(&first_token)
    .fetch_one(&pool)
    .await
    .expect("check that session tokens are absent from outbox metadata");
    assert_eq!(
        token_leaks, 0,
        "session tokens must never enter audit metadata"
    );

    let activity_repository = PgSessionRepository::new(role_pool.clone());
    let recently_used = session_service
        .create(first_user_id, None)
        .await
        .expect("create session for idle activity test");
    sqlx::query(
        "UPDATE app.user_sessions SET last_seen_at = now() - interval '6 minutes' WHERE id = $1",
    )
    .bind(recently_used.id().as_uuid())
    .execute(&pool)
    .await
    .expect("age session activity timestamp");
    assert!(
        activity_repository
            .touch_session(recently_used.id(), first_user_id)
            .await
            .expect("refresh recent session activity"),
        "an active session inside the idle window remains valid"
    );
    let refreshed_at: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT last_seen_at FROM app.user_sessions WHERE id = $1")
            .bind(recently_used.id().as_uuid())
            .fetch_one(&pool)
            .await
            .expect("read refreshed activity timestamp");
    assert!(
        refreshed_at > chrono::Utc::now() - chrono::Duration::minutes(1),
        "activity should refresh when the five-minute throttle elapses"
    );

    let idle_expired = session_service
        .create(first_user_id, None)
        .await
        .expect("create session for idle-expiry test");
    sqlx::query(
        "UPDATE app.user_sessions SET last_seen_at = now() - interval '15 days' WHERE id = $1",
    )
    .bind(idle_expired.id().as_uuid())
    .execute(&pool)
    .await
    .expect("expire session by idle age");
    assert!(
        activity_repository
            .resolve_session(idle_expired.token().expose())
            .await
            .expect("resolve idle-expired session")
            .is_none(),
        "session resolver must reject sessions idle for more than fourteen days"
    );
    assert!(
        !activity_repository
            .touch_session(idle_expired.id(), first_user_id)
            .await
            .expect("reject idle-expired session activity"),
        "idle-expired sessions cannot be revived by touching them"
    );
    assert!(
        matches!(
            session_service
                .rotate(first_user_id, idle_expired.token().expose(), None)
                .await,
            Err(SessionError::InvalidSession)
        ),
        "idle-expired sessions cannot be rotated"
    );

    sqlx::query("UPDATE app.users SET status = 'suspended' WHERE id = $1")
        .bind(second_user_id.as_uuid())
        .execute(&pool)
        .await
        .expect("suspend synthetic user B");
    assert!(
        session_service.create(second_user_id, None).await.is_err(),
        "suspended users must not receive new sessions"
    );

    let synthetic_credential_id = vec![1_u8, 2, 3, 4, 5];
    let passkey_record_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app.passkey_credentials (user_id, credential_id, credential_data)
         VALUES ($1, $2, '{}'::jsonb) RETURNING id",
    )
    .bind(first_user_id.as_uuid())
    .bind(&synthetic_credential_id)
    .fetch_one(&pool)
    .await
    .expect("insert synthetic passkey credential");
    let passkey_repository = PgPasskeyRepository::new(role_pool.clone());
    assert!(
        passkey_repository
            .revoke_credential(first_user_id, &synthetic_credential_id)
            .await
            .expect("revoke passkey through least-privilege role"),
        "active passkey should be revoked"
    );
    let passkey_event: (String, String, String) = sqlx::query_as(
        "SELECT event_type, target_type, target_id FROM app.security_event_outbox WHERE dedupe_key = $1",
    )
    .bind(format!("passkey.revoked:{passkey_record_id}"))
    .fetch_one(&pool)
    .await
    .expect("read passkey revocation outbox event");
    assert_eq!(
        passkey_event,
        (
            "passkey.revoked".to_owned(),
            "passkey_credential".to_owned(),
            passkey_record_id.to_string()
        )
    );

    role_pool.close().await;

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

    test_lock
        .rollback()
        .await
        .expect("release integration-test lock");
}

#[derive(Debug, Clone, Copy)]
struct TestProviderVerifier;

impl ProviderProofVerifier for TestProviderVerifier {
    fn verify<'a>(
        &'a self,
        _provider: &'a ProviderKey,
        challenge: &'a str,
        proof: &'a str,
    ) -> impl Future<Output = Result<VerifiedProviderSubject, ProviderVerificationError>> + Send + 'a
    {
        let result = if proof == format!("verified:{challenge}") {
            VerifiedProviderSubject::from_verified_provider("synthetic-provider-subject")
        } else {
            Err(ProviderVerificationError::InvalidProof)
        };
        std::future::ready(result)
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn account_linking_audit_and_privileged_roles_are_enforced_in_postgres() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");

    let mut test_lock = pool
        .begin()
        .await
        .expect("begin integration-test lock transaction");
    sqlx::query("SELECT pg_advisory_xact_lock(741234, 20270101)")
        .execute(&mut *test_lock)
        .await
        .expect("serialize PostgreSQL integration tests");

    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
        .await
        .expect("load SQL migrations");
    migrator.run(&pool).await.expect("apply migrations");

    for role_name in [
        "uimate_link_test",
        "uimate_audit_test",
        "uimate_security_test",
    ] {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                .bind(role_name)
                .fetch_one(&pool)
                .await
                .expect("check test role");
        if exists {
            match role_name {
                "uimate_link_test" => {
                    sqlx::query("DROP OWNED BY uimate_link_test")
                        .execute(&pool)
                        .await
                        .expect("drop old account-link role grants");
                    sqlx::query("DROP ROLE uimate_link_test")
                        .execute(&pool)
                        .await
                        .expect("drop old account-link test role");
                }
                "uimate_audit_test" => {
                    sqlx::query("DROP OWNED BY uimate_audit_test")
                        .execute(&pool)
                        .await
                        .expect("drop old audit role grants");
                    sqlx::query("DROP ROLE uimate_audit_test")
                        .execute(&pool)
                        .await
                        .expect("drop old audit test role");
                }
                "uimate_security_test" => {
                    sqlx::query("DROP OWNED BY uimate_security_test")
                        .execute(&pool)
                        .await
                        .expect("drop old security role grants");
                    sqlx::query("DROP ROLE uimate_security_test")
                        .execute(&pool)
                        .await
                        .expect("drop old security test role");
                }
                _ => unreachable!("role names are from the fixed test list"),
            }
        }
    }

    sqlx::query(
        "CREATE ROLE uimate_link_test LOGIN PASSWORD 'uimate_link_test_pw' NOSUPERUSER NOBYPASSRLS",
    )
    .execute(&pool)
    .await
    .expect("create account-link runtime role");
    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_link_test")
        .execute(&pool)
        .await
        .expect("grant account-link schema usage");
    sqlx::query("GRANT SELECT ON app.users, app.account_link_challenges, app.external_identities, app.role_assignments TO uimate_link_test")
        .execute(&pool).await.expect("grant account-link reads");
    sqlx::query(
        "GRANT INSERT ON app.account_link_challenges, app.external_identities TO uimate_link_test",
    )
    .execute(&pool)
    .await
    .expect("grant account-link inserts");
    sqlx::query("GRANT INSERT ON app.security_event_outbox TO uimate_link_test")
        .execute(&pool)
        .await
        .expect("grant append-only security outbox inserts");
    sqlx::query("GRANT UPDATE (consumed_at) ON app.account_link_challenges TO uimate_link_test")
        .execute(&pool)
        .await
        .expect("grant challenge consume only");
    sqlx::query("GRANT DELETE ON app.external_identities TO uimate_link_test")
        .execute(&pool)
        .await
        .expect("grant identity unlink");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_link_test")
        .execute(&pool)
        .await
        .expect("grant account-link RLS helper");

    sqlx::query("CREATE ROLE uimate_audit_test LOGIN PASSWORD 'uimate_audit_test_pw' NOSUPERUSER NOBYPASSRLS")
        .execute(&pool).await.expect("create audit-only role");
    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_audit_test")
        .execute(&pool)
        .await
        .expect("grant audit schema usage");
    sqlx::query("GRANT INSERT ON app.audit_events TO uimate_audit_test")
        .execute(&pool)
        .await
        .expect("grant append-only audit insert");

    sqlx::query("CREATE ROLE uimate_security_test LOGIN PASSWORD 'uimate_security_test_pw' NOSUPERUSER BYPASSRLS")
        .execute(&pool).await.expect("create isolated security-operator role");
    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_security_test")
        .execute(&pool)
        .await
        .expect("grant security schema usage");
    sqlx::query("GRANT SELECT ON app.users, app.role_assignments TO uimate_security_test")
        .execute(&pool)
        .await
        .expect("grant security metadata reads");
    sqlx::query("GRANT INSERT ON app.role_assignments, app.audit_events TO uimate_security_test")
        .execute(&pool)
        .await
        .expect("grant security inserts");
    sqlx::query("GRANT UPDATE (revoked_at) ON app.role_assignments TO uimate_security_test")
        .execute(&pool)
        .await
        .expect("grant role revocation only");

    let user_a = UserId::new();
    let user_b = UserId::new();
    let user_c = UserId::new();
    for user in [user_a, user_b, user_c] {
        sqlx::query("INSERT INTO app.users (id) VALUES ($1)")
            .bind(user.as_uuid())
            .execute(&pool)
            .await
            .expect("create synthetic test user");
    }

    let connect_as = |username: &'static str, password: &'static str| {
        PgConnectOptions::from_str(&database_url)
            .expect("parse database URL")
            .username(username)
            .password(password)
    };

    let link_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(connect_as("uimate_link_test", "uimate_link_test_pw"))
        .await
        .expect("connect as account-link runtime role");
    let link_service = AccountLinkService::new(
        PgAccountLinkRepository::new(link_pool.clone()),
        UuidLinkChallengeIssuer,
        SystemAccountLinkClock,
        TestProviderVerifier,
        LinkChallengePolicy::new(Duration::minutes(5)).expect("valid challenge policy"),
    );

    sqlx::query(
        "INSERT INTO app.role_assignments (user_id, role_key) VALUES ($1, 'support_agent')",
    )
    .bind(user_a.as_uuid())
    .execute(&pool)
    .await
    .expect("seed user-scoped role lookup fixture");
    let role_query = RoleQueryService::new(PgRoleQueryRepository::new(link_pool.clone()));
    assert_eq!(
        role_query
            .active_roles(user_a)
            .await
            .expect("read user A roles"),
        vec![PrivilegedRole::SupportAgent],
    );
    assert!(
        role_query
            .active_roles(user_b)
            .await
            .expect("read user B roles")
            .is_empty(),
        "role lookup must not reveal another user's assignments"
    );

    let telegram = ProviderKey::parse("telegram").expect("valid provider");
    let google = ProviderKey::parse("google").expect("valid provider");
    let github = ProviderKey::parse("github").expect("valid provider");
    let discord = ProviderKey::parse("discord").expect("valid provider");

    let first_challenge = link_service
        .create_challenge(user_a, &telegram)
        .await
        .expect("issue Telegram challenge");
    let raw_challenge = first_challenge.secret().expose().to_owned();
    let stored_hash: Vec<u8> = sqlx::query_scalar(
        "SELECT challenge_hash FROM app.account_link_challenges \
         WHERE user_id = $1 AND provider = 'telegram' AND consumed_at IS NULL",
    )
    .bind(user_a.as_uuid())
    .fetch_one(&pool)
    .await
    .expect("read challenge digest");
    let expected_hash: Vec<u8> = sqlx::query_scalar("SELECT sha256(convert_to($1, 'UTF8'))")
        .bind(&raw_challenge)
        .fetch_one(&pool)
        .await
        .expect("calculate expected challenge digest");
    assert_eq!(
        stored_hash, expected_hash,
        "only a challenge digest is persisted"
    );
    assert_ne!(stored_hash.as_slice(), raw_challenge.as_bytes());

    let cross_user = link_service
        .complete(
            user_b,
            &telegram,
            &raw_challenge,
            &format!("verified:{raw_challenge}"),
        )
        .await
        .expect("cross-user challenge attempt is handled");
    assert_eq!(cross_user, CompleteLinkOutcome::InvalidChallenge);

    let proof = format!("verified:{raw_challenge}");
    let (complete_a, complete_b) = tokio::join!(
        link_service.complete(user_a, &telegram, &raw_challenge, &proof),
        link_service.complete(user_a, &telegram, &raw_challenge, &proof),
    );
    let outcome_a = complete_a.expect("first concurrent callback result");
    let outcome_b = complete_b.expect("second concurrent callback result");
    assert_ne!(
        matches!(outcome_a, CompleteLinkOutcome::Linked(_)),
        matches!(outcome_b, CompleteLinkOutcome::Linked(_)),
        "a challenge can be consumed exactly once under concurrency",
    );
    assert!(
        [outcome_a, outcome_b].contains(&CompleteLinkOutcome::InvalidChallenge),
        "the losing callback must see an invalid/consumed challenge",
    );

    let second_challenge = link_service
        .create_challenge(user_a, &google)
        .await
        .expect("issue second provider challenge");
    let second_secret = second_challenge.secret().expose().to_owned();
    assert!(matches!(
        link_service
            .complete(
                user_a,
                &google,
                &second_secret,
                &format!("verified:{second_secret}")
            )
            .await
            .expect("link second provider"),
        CompleteLinkOutcome::Linked(_)
    ));
    let duplicate_challenge = link_service
        .create_challenge(user_b, &telegram)
        .await
        .expect("issue challenge for already-claimed provider identity");
    let duplicate_secret = duplicate_challenge.secret().expose().to_owned();
    assert_eq!(
        link_service
            .complete(
                user_b,
                &telegram,
                &duplicate_secret,
                &format!("verified:{duplicate_secret}"),
            )
            .await
            .expect("duplicate provider identity is handled"),
        CompleteLinkOutcome::IdentityAlreadyLinked,
    );
    assert_eq!(
        link_service
            .complete(
                user_b,
                &telegram,
                &duplicate_secret,
                &format!("verified:{duplicate_secret}"),
            )
            .await
            .expect("duplicate-identity challenge was consumed"),
        CompleteLinkOutcome::InvalidChallenge,
    );

    assert!(matches!(
        link_service
            .unlink(user_a, &telegram)
            .await
            .expect("unlink first identity"),
        UnlinkOutcome::Unlinked(_)
    ));
    assert_eq!(
        link_service
            .unlink(user_a, &google)
            .await
            .expect("protect final identity"),
        UnlinkOutcome::LastExternalIdentity,
    );

    let user_a_link_events: (i64, i64, i64) = sqlx::query_as(
        "SELECT
            COUNT(*) FILTER (WHERE event_type = 'account_link.identity_linked'),
            COUNT(*) FILTER (WHERE event_type = 'account_link.identity_unlinked'),
            COUNT(*) FILTER (WHERE event_type = 'account_link.unlink_rejected')
         FROM app.security_event_outbox WHERE actor_user_id = $1",
    )
    .bind(user_a.as_uuid())
    .fetch_one(&pool)
    .await
    .expect("read account-link lifecycle events");
    assert_eq!(user_a_link_events, (2, 1, 1));

    let provider_subject_leaks: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM app.security_event_outbox
         WHERE actor_user_id = $1 AND metadata::text LIKE '%' || $2 || '%'",
    )
    .bind(user_a.as_uuid())
    .bind(&proof)
    .fetch_one(&pool)
    .await
    .expect("verify provider subjects are absent from outbox metadata");
    assert_eq!(
        provider_subject_leaks, 0,
        "provider subject assertions must not enter audit metadata"
    );

    let expired_challenge = link_service
        .create_challenge(user_c, &github)
        .await
        .expect("issue challenge that will expire");
    let expired_secret = expired_challenge.secret().expose().to_owned();
    sqlx::query(
        "UPDATE app.account_link_challenges SET expires_at = created_at + interval '1 millisecond' \
         WHERE user_id = $1 AND provider = 'github' AND consumed_at IS NULL",
    )
    .bind(user_c.as_uuid())
    .execute(&pool)
    .await
    .expect("set challenge expiry shortly after creation");
    std::thread::sleep(std::time::Duration::from_millis(5));
    assert_eq!(
        link_service
            .complete(
                user_c,
                &github,
                &expired_secret,
                &format!("verified:{expired_secret}"),
            )
            .await
            .expect("expired challenge is handled"),
        CompleteLinkOutcome::InvalidChallenge,
    );

    let old_discord = link_service
        .create_challenge(user_c, &discord)
        .await
        .expect("issue first Discord challenge");
    let old_secret = old_discord.secret().expose().to_owned();
    let new_discord = link_service
        .create_challenge(user_c, &discord)
        .await
        .expect("supersede previous Discord challenge");
    let new_secret = new_discord.secret().expose().to_owned();
    assert_eq!(
        link_service
            .complete(
                user_c,
                &discord,
                &old_secret,
                &format!("verified:{old_secret}"),
            )
            .await
            .expect("superseded challenge is handled"),
        CompleteLinkOutcome::InvalidChallenge,
    );
    assert!(matches!(
        link_service
            .complete(
                user_c,
                &discord,
                &new_secret,
                &format!("verified:{new_secret}"),
            )
            .await
            .expect("latest challenge succeeds"),
        CompleteLinkOutcome::Linked(_)
    ));

    let audit_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(connect_as("uimate_audit_test", "uimate_audit_test_pw"))
        .await
        .expect("connect as audit-only role");
    let audit_writer = PgAuditWriter::new(audit_pool.clone());
    let event = AuditEvent::new(
        Some(user_a),
        "test.identity.link",
        Some("user".to_owned()),
        Some(user_a.as_uuid().to_string()),
        AuditOutcome::Success,
        None,
        "{}",
    )
    .expect("valid audit event");
    audit_writer
        .append(&event)
        .await
        .expect("append audit event with dedicated role");
    assert!(
        sqlx::query("SELECT id FROM app.audit_events LIMIT 1")
            .fetch_optional(&audit_pool)
            .await
            .is_err(),
        "audit writer cannot read audit rows"
    );
    assert!(
        sqlx::query("UPDATE app.audit_events SET action = 'tampered'")
            .execute(&audit_pool)
            .await
            .is_err(),
        "audit writer cannot update audit rows"
    );
    assert!(
        sqlx::query("DELETE FROM app.audit_events")
            .execute(&audit_pool)
            .await
            .is_err(),
        "audit writer cannot delete audit rows"
    );
    assert!(
        sqlx::query("INSERT INTO app.audit_events(action, outcome) VALUES ('forged', 'success')",)
            .execute(&link_pool)
            .await
            .is_err(),
        "ordinary account-link role cannot write audit rows"
    );

    // Seed two admins as the database owner; all subsequent mutations use the
    // separate, narrowly granted security-operator login.
    sqlx::query(
        "INSERT INTO app.role_assignments (user_id, role_key) VALUES ($1, 'admin'), ($2, 'admin')",
    )
    .bind(user_a.as_uuid())
    .bind(user_c.as_uuid())
    .execute(&pool)
    .await
    .expect("seed synthetic administrator fixtures");

    let security_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(connect_as(
            "uimate_security_test",
            "uimate_security_test_pw",
        ))
        .await
        .expect("connect as security operator");
    let role_service =
        RoleManagementService::new(PgRoleAssignmentRepository::new(security_pool.clone()));
    assert_eq!(
        role_service
            .grant(user_a, user_a, PrivilegedRole::Admin)
            .await
            .expect("self-grant is denied"),
        RoleChangeOutcome::NotAuthorized,
    );
    assert_eq!(
        role_service
            .grant(user_a, user_b, PrivilegedRole::SupportAgent)
            .await
            .expect("grant support role"),
        RoleChangeOutcome::Granted,
    );
    assert_eq!(
        role_service
            .grant(user_a, user_b, PrivilegedRole::SupportAgent)
            .await
            .expect("duplicate grant is handled"),
        RoleChangeOutcome::AlreadyAssigned,
    );
    assert_eq!(
        role_service
            .revoke(user_a, user_b, PrivilegedRole::SupportAgent)
            .await
            .expect("revoke support role"),
        RoleChangeOutcome::Revoked,
    );

    assert_eq!(
        role_service
            .grant(user_b, user_a, PrivilegedRole::SupportAgent)
            .await
            .expect("non-admin actor is denied"),
        RoleChangeOutcome::NotAuthorized,
    );
    sqlx::query("UPDATE app.users SET status = 'suspended' WHERE id = $1")
        .bind(user_b.as_uuid())
        .execute(&pool)
        .await
        .expect("suspend synthetic role target");
    assert_eq!(
        role_service
            .grant(user_a, user_b, PrivilegedRole::SupportAgent)
            .await
            .expect("inactive role target is denied"),
        RoleChangeOutcome::TargetInactive,
    );
    assert_eq!(
        role_service
            .revoke(user_a, user_a, PrivilegedRole::Admin)
            .await
            .expect("self-revocation is denied"),
        RoleChangeOutcome::NotAuthorized,
    );

    let (revoke_a, revoke_c) = tokio::join!(
        role_service.revoke(user_a, user_c, PrivilegedRole::Admin),
        role_service.revoke(user_c, user_a, PrivilegedRole::Admin),
    );
    let result_a = revoke_a.expect("administrator A revocation result");
    let result_c = revoke_c.expect("administrator C revocation result");
    assert_ne!(
        result_a == RoleChangeOutcome::Revoked,
        result_c == RoleChangeOutcome::Revoked,
        "concurrent mutual revocation must leave exactly one administrator",
    );
    assert!(
        [result_a, result_c].contains(&RoleChangeOutcome::NotAuthorized),
        "the administrator revoked by the winner must lose authority before its write",
    );
    let active_admins: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM app.role_assignments WHERE role_key = 'admin' AND revoked_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .expect("count active administrators");
    assert_eq!(
        active_admins, 1,
        "concurrent revocations must not remove every administrator"
    );

    assert!(
        sqlx::query("SELECT * FROM app.user_sessions")
            .fetch_all(&security_pool)
            .await
            .is_err(),
        "security operator must not have access to session secrets or records"
    );
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM app.audit_events WHERE action IN ('security.role.grant', 'security.role.revoke')",
    ).fetch_one(&pool).await.expect("verify role changes were audited");
    assert_eq!(
        audit_count, 3,
        "each successful role change and its audit row commit together"
    );

    security_pool.close().await;
    audit_pool.close().await;
    link_pool.close().await;
    test_lock
        .rollback()
        .await
        .expect("release integration-test lock");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn durable_jobs_are_idempotent_leased_and_dead_lettered() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");
    let mut test_lock = pool
        .begin()
        .await
        .expect("begin durable-job integration-test lock");
    sqlx::query("SELECT pg_advisory_xact_lock(741234, 20270101)")
        .execute(&mut *test_lock)
        .await
        .expect("serialize PostgreSQL integration tests");

    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
        .await
        .expect("load SQL migrations");
    migrator.run(&pool).await.expect("apply migrations");

    let scheduler = PgDurableJobScheduler::new(pool.clone());
    let queue = PgDurableJobQueue::new(pool.clone());
    let dedupe_key = format!("sync-test:{}", uuid::Uuid::new_v4());
    let first_id = scheduler
        .enqueue(
            "sync",
            "sync.account",
            &serde_json::json!({"account_id":"synthetic"}),
            &dedupe_key,
            chrono::Utc::now(),
            2,
        )
        .await
        .expect("enqueue synthetic sync job");
    let duplicate_id = scheduler
        .enqueue(
            "sync",
            "sync.account",
            &serde_json::json!({"account_id":"synthetic"}),
            &dedupe_key,
            chrono::Utc::now(),
            2,
        )
        .await
        .expect("idempotent enqueue");
    assert_eq!(first_id, duplicate_id, "dedupe key must return one job");

    let claimed = queue.claim("sync", 10, 60).await.expect("claim sync job");
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].id(), first_id);
    assert_eq!(claimed[0].attempts(), 1);
    assert!(format!("{:?}", claimed[0]).contains("[REDACTED]"));
    assert!(
        queue
            .claim("sync", 10, 60)
            .await
            .expect("no duplicate claim")
            .is_empty()
    );
    assert!(
        queue
            .complete(&claimed[0])
            .await
            .expect("complete owned lease")
    );
    assert!(
        !queue
            .complete(&claimed[0])
            .await
            .expect("old lease cannot complete twice")
    );

    let dead_key = format!("sync-dead-test:{}", uuid::Uuid::new_v4());
    scheduler
        .enqueue(
            "sync",
            "sync.account",
            &serde_json::json!({"account_id":"synthetic"}),
            &dead_key,
            chrono::Utc::now(),
            1,
        )
        .await
        .expect("enqueue one-attempt job");
    let dead_claim = queue
        .claim("sync", 10, 60)
        .await
        .expect("claim one-attempt job")
        .into_iter()
        .find(|job| job.job_type() == "sync.account")
        .expect("one-attempt job is available");
    assert!(
        queue
            .retry(&dead_claim, "temporary_failure", 1)
            .await
            .expect("dead-letter exhausted job")
    );
    let dead_status: String =
        sqlx::query_scalar("SELECT status FROM app.durable_jobs WHERE id = $1")
            .bind(dead_claim.id())
            .fetch_one(&pool)
            .await
            .expect("read dead-letter status");
    assert_eq!(dead_status, "dead");

    test_lock
        .rollback()
        .await
        .expect("release durable-job test lock");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn sync_page_commit_is_idempotent_and_user_scoped() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");
    let pool = PgPoolOptions::new()
        .max_connections(6)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");
    let mut test_lock = pool
        .begin()
        .await
        .expect("begin sync integration-test lock");
    sqlx::query("SELECT pg_advisory_xact_lock(741234, 20270101)")
        .execute(&mut *test_lock)
        .await
        .expect("serialize PostgreSQL integration tests");

    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
        .await
        .expect("load SQL migrations");
    migrator.run(&pool).await.expect("apply migrations");

    let role_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'uimate_sync_test')",
    )
    .fetch_one(&pool)
    .await
    .expect("check sync test role");
    if role_exists {
        sqlx::query("DROP OWNED BY uimate_sync_test")
            .execute(&pool)
            .await
            .expect("drop old sync role grants");
        sqlx::query("DROP ROLE uimate_sync_test")
            .execute(&pool)
            .await
            .expect("drop old sync test role");
    }
    sqlx::query(
        "CREATE ROLE uimate_sync_test LOGIN PASSWORD 'uimate_sync_test_pw' NOSUPERUSER NOBYPASSRLS",
    )
    .execute(&pool)
    .await
    .expect("create ordinary sync runtime role");
    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_sync_test")
        .execute(&pool)
        .await
        .expect("grant sync schema usage");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_sync_test")
        .execute(&pool)
        .await
        .expect("grant sync RLS helper");
    sqlx::query("GRANT SELECT ON app.institutions, app.connector_configs TO uimate_sync_test")
        .execute(&pool)
        .await
        .expect("grant institution configuration reads");
    sqlx::query(
        "GRANT SELECT, INSERT, UPDATE ON app.user_connector_accounts, app.sync_runs, \
         app.sync_checkpoints, app.connector_records TO uimate_sync_test",
    )
    .execute(&pool)
    .await
    .expect("grant user-scoped sync operations");
    sqlx::query(
        "GRANT SELECT, INSERT, UPDATE ON app.academic_courses, app.academic_assignments, \
         app.manual_tasks, app.academic_announcements, app.academic_events \
         TO uimate_sync_test",
    )
    .execute(&pool)
    .await
    .expect("grant user-scoped academic operations");
    sqlx::query("GRANT INSERT ON app.academic_change_events TO uimate_sync_test")
        .execute(&pool)
        .await
        .expect("grant academic change-feed append");

    let user_a = UserId::new();
    let user_b = UserId::new();
    for user in [user_a, user_b] {
        sqlx::query("INSERT INTO app.users (id) VALUES ($1)")
            .bind(user.as_uuid())
            .execute(&pool)
            .await
            .expect("create synthetic sync user");
    }
    let institution_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app.institutions (slug, display_name) \
         VALUES ('sync-test-university', 'Sync Test University') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("create synthetic institution");
    let config_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app.connector_configs (institution_id, connector_key, enabled) \
         VALUES ($1, 'sync-test-lms', true) RETURNING id",
    )
    .bind(institution_id)
    .fetch_one(&pool)
    .await
    .expect("create synthetic connector configuration");
    let account_a: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app.user_connector_accounts \
         (user_id, connector_config_id, external_account_ref) \
         VALUES ($1, $2, 'synthetic-a') RETURNING id",
    )
    .bind(user_a.as_uuid())
    .bind(config_id)
    .fetch_one(&pool)
    .await
    .expect("create user A connector account");
    let account_b: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app.user_connector_accounts \
         (user_id, connector_config_id, external_account_ref) \
         VALUES ($1, $2, 'synthetic-b') RETURNING id",
    )
    .bind(user_b.as_uuid())
    .bind(config_id)
    .fetch_one(&pool)
    .await
    .expect("create user B connector account");

    let sync_options = PgConnectOptions::from_str(&database_url)
        .expect("parse sync test database URL")
        .username("uimate_sync_test")
        .password("uimate_sync_test_pw");
    let sync_pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(sync_options)
        .await
        .expect("connect as ordinary sync runtime role");
    let repository = PgSyncRepository::new(sync_pool.clone());
    let run_id = repository
        .begin_run(user_a, account_a, None)
        .await
        .expect("begin user A sync run");
    assert!(
        repository
            .start_run(user_a, run_id)
            .await
            .expect("start sync run")
    );

    let record = ConnectorRecord::new(
        SyncResource::Assignments,
        "synthetic-assignment-1",
        Some("revision-1".to_owned()),
        &serde_json::json!({"title":"Synthetic assignment","due_at":null}),
    )
    .expect("create synthetic connector record");
    let cursor = SyncCursor::new(&serde_json::json!({"page":2})).expect("create synthetic cursor");
    let first = repository
        .commit_page(
            user_a,
            run_id,
            account_a,
            SyncResource::Assignments,
            std::slice::from_ref(&record),
            Some(&cursor),
            true,
        )
        .await
        .expect("commit first page and checkpoint atomically");
    assert_eq!(first.seen, 1);
    assert_eq!(first.created, 1);
    assert_eq!(first.updated, 0);
    assert_eq!(first.unchanged, 0);

    let replay = repository
        .commit_page(
            user_a,
            run_id,
            account_a,
            SyncResource::Assignments,
            &[record],
            None,
            false,
        )
        .await
        .expect("replay final page idempotently");
    assert_eq!(replay.created, 0);
    assert_eq!(replay.updated, 0);
    assert_eq!(replay.unchanged, 1);

    let status: String = sqlx::query_scalar("SELECT status FROM app.sync_runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .expect("read sync run status");
    assert_eq!(status, "succeeded");
    let record_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM app.connector_records WHERE connector_account_id = $1",
    )
    .bind(account_a)
    .fetch_one(&pool)
    .await
    .expect("count idempotent connector records");
    assert_eq!(record_count, 1);

    let course_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app.academic_courses \
         (user_id, connector_account_id, source_external_id, course_code, title) \
         VALUES ($1, $2, 'course-101', 'CE101', 'Synthetic Algorithms') RETURNING id",
    )
    .bind(user_a.as_uuid())
    .bind(account_a)
    .fetch_one(&pool)
    .await
    .expect("create synthetic academic course");

    let academic = PgAcademicRepository::new(sync_pool.clone());
    let task = ManualTaskDraft::new(
        "Review algorithm notes",
        Some("Prepare for the next class".to_owned()),
        Some(uimate_application::academic::CourseId::from_uuid(course_id)),
        None,
        TaskPriority::High,
    )
    .expect("validate manual task");
    let task_id = academic
        .create_manual_task(user_a, &task)
        .await
        .expect("create user-owned manual task");
    assert!(
        academic
            .complete_manual_task(user_a, task_id)
            .await
            .expect("complete manual task")
    );
    assert!(
        !academic
            .complete_manual_task(user_a, task_id)
            .await
            .expect("completion is idempotent")
    );

    let event_start = chrono::Utc::now();
    let event = AcademicEventDraft::new(
        "Study group",
        None,
        Some(uimate_application::academic::CourseId::from_uuid(course_id)),
        AcademicEventType::Personal,
        event_start,
        Some(event_start + chrono::Duration::hours(1)),
        false,
        Some("Library".to_owned()),
    )
    .expect("validate manual event");
    academic
        .create_manual_event(user_a, &event)
        .await
        .expect("create user-owned calendar event");
    let feed = academic
        .dashboard_feed(
            user_a,
            event_start - chrono::Duration::hours(1),
            event_start + chrono::Duration::hours(2),
            50,
        )
        .await
        .expect("load unified academic feed");
    assert!(feed.iter().any(|item| item.item_type == "manual_task"));
    assert!(feed.iter().any(|item| item.item_type == "event"));
    assert_eq!(
        academic
            .list_courses(user_a)
            .await
            .expect("list own courses")
            .len(),
        1
    );

    let mut user_scope = sync_pool
        .begin()
        .await
        .expect("begin user-scoped connector read");
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(user_a.as_uuid().to_string())
        .execute(&mut *user_scope)
        .await
        .expect("set user A context");
    let cross_user_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM app.connector_records WHERE user_id = $1")
            .bind(user_b.as_uuid())
            .fetch_one(&mut *user_scope)
            .await
            .expect("query user B records under user A context");
    assert_eq!(cross_user_count, 0);
    let hidden_academic_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM app.academic_courses WHERE user_id = $1")
            .bind(user_b.as_uuid())
            .fetch_one(&mut *user_scope)
            .await
            .expect("query another user's academic courses");
    assert_eq!(hidden_academic_count, 0);

    let cross_user_insert = sqlx::query(
        "INSERT INTO app.connector_records \
         (user_id, connector_account_id, resource_type, external_id, payload) \
         VALUES ($1, $2, 'courses', 'forged-course', '{}'::jsonb)",
    )
    .bind(user_b.as_uuid())
    .bind(account_b)
    .execute(&mut *user_scope)
    .await;
    assert!(
        cross_user_insert.is_err(),
        "cross-user connector writes must be denied"
    );
    user_scope
        .rollback()
        .await
        .expect("rollback user-scoped connector transaction");

    let mut task_scope = sync_pool
        .begin()
        .await
        .expect("begin user-scoped academic write");
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(user_a.as_uuid().to_string())
        .execute(&mut *task_scope)
        .await
        .expect("set user A academic context");
    let cross_user_task =
        sqlx::query("INSERT INTO app.manual_tasks (user_id, title) VALUES ($1, 'forged task')")
            .bind(user_b.as_uuid())
            .execute(&mut *task_scope)
            .await;
    assert!(
        cross_user_task.is_err(),
        "cross-user academic task writes must be denied"
    );
    task_scope
        .rollback()
        .await
        .expect("rollback user-scoped academic transaction");

    sync_pool.close().await;
    test_lock
        .rollback()
        .await
        .expect("release sync integration-test lock");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn security_outbox_uses_separate_worker_and_audit_writer_roles() {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must point to a disposable test database");
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&database_url)
        .await
        .expect("connect to test PostgreSQL");
    let mut test_lock = pool
        .begin()
        .await
        .expect("begin outbox integration-test lock");
    sqlx::query("SELECT pg_advisory_xact_lock(741234, 20270101)")
        .execute(&mut *test_lock)
        .await
        .expect("serialize PostgreSQL integration tests");

    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
        .await
        .expect("load SQL migrations");
    migrator.run(&pool).await.expect("apply migrations");

    for (role_name, drop_owned, drop_role) in [
        (
            "uimate_outbox_test_worker",
            "DROP OWNED BY uimate_outbox_test_worker",
            "DROP ROLE uimate_outbox_test_worker",
        ),
        (
            "uimate_outbox_test_audit",
            "DROP OWNED BY uimate_outbox_test_audit",
            "DROP ROLE uimate_outbox_test_audit",
        ),
    ] {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)")
                .bind(role_name)
                .fetch_one(&pool)
                .await
                .expect("check outbox test role");
        if exists {
            sqlx::query(drop_owned)
                .execute(&pool)
                .await
                .expect("drop old outbox test grants");
            sqlx::query(drop_role)
                .execute(&pool)
                .await
                .expect("drop old outbox test role");
        }
    }

    sqlx::query(
        "CREATE ROLE uimate_outbox_test_worker LOGIN PASSWORD 'uimate_outbox_worker_pw' \
         NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS",
    )
    .execute(&pool)
    .await
    .expect("create ordinary outbox worker role");
    sqlx::query(
        "CREATE ROLE uimate_outbox_test_audit LOGIN PASSWORD 'uimate_outbox_audit_pw' \
         NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS",
    )
    .execute(&pool)
    .await
    .expect("create isolated audit writer role");
    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_outbox_test_worker, uimate_outbox_test_audit")
        .execute(&pool)
        .await
        .expect("grant outbox test schema usage");
    sqlx::query("GRANT SELECT ON app.security_event_outbox TO uimate_outbox_test_worker")
        .execute(&pool)
        .await
        .expect("grant outbox worker reads");
    sqlx::query(
        "GRANT UPDATE (available_at, attempts, locked_at, lease_token, delivered_at, \
         dead_lettered_at, last_error_code) ON app.security_event_outbox \
         TO uimate_outbox_test_worker",
    )
    .execute(&pool)
    .await
    .expect("grant outbox lease and delivery columns only");
    sqlx::query("GRANT INSERT ON app.audit_events TO uimate_outbox_test_audit")
        .execute(&pool)
        .await
        .expect("grant audit append only");
    sqlx::query("GRANT INSERT ON app.audit_delivery_receipts TO uimate_outbox_test_audit")
        .execute(&pool)
        .await
        .expect("grant idempotency receipt insert only");

    let actor = UserId::new();
    sqlx::query("INSERT INTO app.users (id) VALUES ($1)")
        .bind(actor.as_uuid())
        .execute(&pool)
        .await
        .expect("create synthetic outbox actor");
    let outbox_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO app.security_event_outbox \
         (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key) \
         VALUES ('security.test.event', $1, 'test', 'synthetic-target', 'success', \
                 '{}'::jsonb, $2) RETURNING id",
    )
    .bind(actor.as_uuid())
    .bind(format!("outbox-test:{}", uuid::Uuid::new_v4()))
    .fetch_one(&pool)
    .await
    .expect("insert synthetic outbox event");

    let outbox_options = PgConnectOptions::from_str(&database_url)
        .expect("parse outbox test URL")
        .username("uimate_outbox_test_worker")
        .password("uimate_outbox_worker_pw");
    let audit_options = PgConnectOptions::from_str(&database_url)
        .expect("parse audit test URL")
        .username("uimate_outbox_test_audit")
        .password("uimate_outbox_audit_pw");
    let outbox_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(outbox_options)
        .await
        .expect("connect with least-privilege outbox worker role");
    let audit_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(audit_options)
        .await
        .expect("connect with INSERT-only audit writer role");

    let audit_current_user: String = sqlx::query_scalar("SELECT current_user")
        .fetch_one(&audit_pool)
        .await
        .expect("read audit writer database role");
    assert_eq!(audit_current_user, "uimate_outbox_test_audit");
    let audit_insert_granted: bool = sqlx::query_scalar(
        "SELECT has_table_privilege('uimate_outbox_test_audit', 'app.audit_events', 'INSERT')",
    )
    .fetch_one(&pool)
    .await
    .expect("check audit writer table privilege");
    assert!(
        audit_insert_granted,
        "audit writer must have table-level INSERT"
    );

    let dispatcher = PgSecurityEventOutbox::new(outbox_pool.clone(), audit_pool.clone());
    let pending_before_dispatch: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM app.security_event_outbox
         WHERE delivered_at IS NULL AND dead_lettered_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .expect("count pending security events");
    let first = dispatcher
        .dispatch_once(100)
        .await
        .expect("dispatch pending security events");
    assert_eq!(i64::from(first.delivered), pending_before_dispatch);
    assert_eq!(first.failed, 0);
    let second = dispatcher
        .dispatch_once(8)
        .await
        .expect("verify idempotent second dispatch");
    assert_eq!(second.delivered, 0);

    let delivered_at: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT delivered_at FROM app.security_event_outbox WHERE id = $1")
            .bind(outbox_id)
            .fetch_one(&pool)
            .await
            .expect("read outbox delivery state");
    assert!(delivered_at.is_some());
    let audit_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM app.audit_events WHERE source_outbox_id = $1")
            .bind(outbox_id)
            .fetch_one(&pool)
            .await
            .expect("verify idempotent audit insertion");
    assert_eq!(audit_count, 1);

    outbox_pool.close().await;
    audit_pool.close().await;
    test_lock
        .rollback()
        .await
        .expect("release outbox test lock");
}
