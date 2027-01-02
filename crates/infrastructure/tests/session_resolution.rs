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

    let migrator = sqlx::migrate::Migrator::new(Path::new(MIGRATIONS_DIR))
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
    sqlx::query("GRANT SELECT ON app.users, app.user_sessions, app.external_identities TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("grant minimal authentication lookup access");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.current_user_id() TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("grant auth lookup RLS context helper");
    sqlx::query(
        "GRANT INSERT ON app.user_sessions, app.security_event_outbox TO uimate_auth_lookup",
    )
    .execute(&mut *transaction)
    .await
    .expect("grant narrow session issuance writes");
    sqlx::query("GRANT UPDATE (revoked_at) ON app.user_sessions TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("grant narrow predecessor revocation");
    sqlx::query("ALTER FUNCTION app.resolve_session(text) OWNER TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("transfer session resolver to restricted definer role");
    sqlx::query("ALTER FUNCTION app.issue_oidc_session(text, text, text, timestamptz) OWNER TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("transfer OIDC session issuer to restricted definer role");
    sqlx::query("ALTER FUNCTION app.rotate_session(text, text, timestamptz, text) OWNER TO uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("transfer atomic session rotation to restricted definer role");
    sqlx::query("REVOKE CREATE ON SCHEMA app FROM uimate_auth_lookup")
        .execute(&mut *transaction)
        .await
        .expect("remove temporary schema creation privilege");
    sqlx::query("GRANT USAGE ON SCHEMA app TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant runtime schema access");
    sqlx::query(
        "GRANT SELECT ON app.users, app.user_sessions, app.external_identities TO uimate_runtime",
    )
    .execute(&mut *transaction)
    .await
    .expect("grant ordinary runtime read privileges");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.resolve_session(text) TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant runtime access to session resolver");
    sqlx::query(
        "REVOKE ALL ON FUNCTION app.issue_oidc_session(text, text, text, timestamptz) FROM PUBLIC",
    )
    .execute(&mut *transaction)
    .await
    .expect("remove public OIDC session issuer access");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.issue_oidc_session(text, text, text, timestamptz) TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant runtime access to narrow OIDC session issuer");
    sqlx::query(
        "REVOKE ALL ON FUNCTION app.rotate_session(text, text, timestamptz, text) FROM PUBLIC",
    )
    .execute(&mut *transaction)
    .await
    .expect("remove public session rotation access");
    sqlx::query("GRANT EXECUTE ON FUNCTION app.rotate_session(text, text, timestamptz, text) TO uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("grant runtime access to atomic session rotation");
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

    let oidc_provider = "oidc.test-provider";
    let active_subject = "institution-subject-active";
    let suspended_subject = "institution-subject-suspended";
    sqlx::query(
        "INSERT INTO app.external_identities (user_id, provider, provider_subject, verified_at) \
         VALUES ($1, $3, $4, now()), ($2, $3, $5, now())",
    )
    .bind(active_user)
    .bind(suspended_user)
    .bind(oidc_provider)
    .bind(active_subject)
    .bind(suspended_subject)
    .execute(&mut *transaction)
    .await
    .expect("insert linked OIDC identity fixtures");

    let valid_token = "testsessiontokenvalid0123456789012345";
    let expired_token = "testsessiontokenexpired";
    let revoked_token = "testsessiontokenrevoked";
    let suspended_token = "testsessiontokensuspended";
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
            "INSERT INTO app.user_sessions (user_id, token_hash, created_at, expires_at, revoked_at, authenticated_at) \
             VALUES ($1, sha256(convert_to($2, 'UTF8')), $3, $4, CASE WHEN $5 THEN $3 ELSE NULL END, $3)",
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

    let resolved = sqlx::query(
        "SELECT session_id, user_id, expires_at, authenticated_at FROM app.resolve_session($1)",
    )
    .bind(valid_token)
    .fetch_one(&mut *transaction)
    .await
    .expect("resolve valid token through restricted function");
    assert_eq!(resolved.get::<Uuid, _>("user_id"), active_user);
    let original_authentication_time = resolved.get::<chrono::DateTime<Utc>, _>("authenticated_at");
    assert!(
        original_authentication_time <= now,
        "resolver returns the original authentication time"
    );

    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(active_user.to_string())
        .execute(&mut *transaction)
        .await
        .expect("set user context for session rotation");
    let rotated_token = "testsessiontokenrotated0123456789012345";
    let rotated_expiry = Utc::now() + Duration::days(29);
    let rotated_session = sqlx::query("SELECT session_id FROM app.rotate_session($1, $2, $3, $4)")
        .bind(valid_token)
        .bind(rotated_token)
        .bind(rotated_expiry)
        .bind("integration-test")
        .fetch_optional(&mut *transaction)
        .await
        .expect("rotate session through restricted database function");
    let rotated_session_id: Uuid = rotated_session
        .expect("active predecessor rotates exactly once")
        .get("session_id");
    let rotated_principal = sqlx::query("SELECT authenticated_at FROM app.resolve_session($1)")
        .bind(rotated_token)
        .fetch_one(&mut *transaction)
        .await
        .expect("resolve rotated successor");
    assert_eq!(
        rotated_principal.get::<chrono::DateTime<Utc>, _>("authenticated_at"),
        original_authentication_time,
        "rotation must preserve original authentication time"
    );
    assert!(
        sqlx::query("SELECT session_id FROM app.resolve_session($1)")
            .bind(valid_token)
            .fetch_optional(&mut *transaction)
            .await
            .expect("old session is revoked after rotation")
            .is_none()
    );
    sqlx::query("RESET ROLE")
        .execute(&mut *transaction)
        .await
        .expect("restore test owner role for privileged audit assertion");
    let rotation_audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM app.security_event_outbox WHERE target_id = $1 AND event_type = 'session.rotated'",
    )
    .bind(rotated_session_id.to_string())
    .fetch_one(&mut *transaction)
    .await
    .expect("read session rotation audit event");
    assert_eq!(rotation_audit_count, 1);
    sqlx::query("SET LOCAL ROLE uimate_runtime")
        .execute(&mut *transaction)
        .await
        .expect("resume ordinary runtime role after audit assertion");
    sqlx::query("SELECT set_config('app.user_id', '', true)")
        .execute(&mut *transaction)
        .await
        .expect("clear user context before privileged identity lookup test");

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

    let direct_identity_visibility: i64 =
        sqlx::query("SELECT count(*) AS count FROM app.external_identities")
            .fetch_one(&mut *transaction)
            .await
            .expect("query identity table without user context")
            .get("count");
    assert_eq!(
        direct_identity_visibility, 0,
        "runtime must not enumerate external identities"
    );

    let oidc_token = "testoidcsessiontoken12345678901234567890";
    let oidc_expiry = now + Duration::hours(1);
    let issued =
        sqlx::query("SELECT user_id, session_id FROM app.issue_oidc_session($1, $2, $3, $4)")
            .bind(oidc_provider)
            .bind(active_subject)
            .bind(oidc_token)
            .bind(oidc_expiry)
            .fetch_one(&mut *transaction)
            .await
            .expect("issue session for previously linked active OIDC identity");
    let oidc_session_id: Uuid = issued.get("session_id");
    assert_eq!(issued.get::<Uuid, _>("user_id"), active_user);

    let suspended_issue =
        sqlx::query("SELECT session_id FROM app.issue_oidc_session($1, $2, $3, $4)")
            .bind(oidc_provider)
            .bind(suspended_subject)
            .bind("testoidcsessiontokensuspended123456")
            .bind(oidc_expiry)
            .fetch_optional(&mut *transaction)
            .await
            .expect("suspended identity is a normal authentication miss");
    assert!(suspended_issue.is_none());

    let unknown_issue =
        sqlx::query("SELECT session_id FROM app.issue_oidc_session($1, $2, $3, $4)")
            .bind(oidc_provider)
            .bind("unknown-subject")
            .bind("test-oidc-session-token-unknown-1234567890")
            .bind(oidc_expiry)
            .fetch_optional(&mut *transaction)
            .await
            .expect("unknown identity is a normal authentication miss");
    assert!(unknown_issue.is_none());

    sqlx::query("RESET ROLE")
        .execute(&mut *transaction)
        .await
        .expect("restore database owner role for assertions");
    let stored_hash: Vec<u8> =
        sqlx::query_scalar("SELECT token_hash FROM app.user_sessions WHERE id = $1")
            .bind(oidc_session_id)
            .fetch_one(&mut *transaction)
            .await
            .expect("read OIDC session token digest");
    let expected_hash = sqlx::query_scalar::<_, Vec<u8>>("SELECT sha256(convert_to($1, 'UTF8'))")
        .bind(oidc_token)
        .fetch_one(&mut *transaction)
        .await
        .expect("compute expected session digest");
    assert_eq!(stored_hash, expected_hash);

    let oidc_audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM app.security_event_outbox WHERE target_id = $1 AND event_type IN ('oidc.authenticated', 'session.created')",
    )
    .bind(oidc_session_id.to_string())
    .fetch_one(&mut *transaction)
    .await
    .expect("read OIDC session audit events");
    assert_eq!(oidc_audit_count, 2);

    transaction
        .rollback()
        .await
        .expect("rollback all role and data fixtures");
    pool.close().await;
}
