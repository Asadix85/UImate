//! Dedicated PostgreSQL adapter for administrator-authorized role changes.

#![forbid(unsafe_code)]

use sqlx::{PgPool, Postgres, Transaction};
use uimate_application::roles::{
    PrivilegedRole, RoleAssignmentRepository, RoleChangeOutcome, RoleQueryRepository,
    RoleRepositoryError,
};
use uimate_domain::UserId;

/// User-scoped role query adapter using the ordinary RLS runtime pool.
#[derive(Clone)]
pub struct PgRoleQueryRepository {
    pool: PgPool,
}

impl PgRoleQueryRepository {
    /// Creates the query adapter from the ordinary non-BYPASSRLS runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[allow(clippy::manual_async_fn)]
impl RoleQueryRepository for PgRoleQueryRepository {
    fn active_roles(
        &self,
        user_id: UserId,
    ) -> impl std::future::Future<Output = Result<Vec<PrivilegedRole>, RoleRepositoryError>> + Send + '_
    {
        async move {
            let mut tx = self.pool.begin().await.map_err(storage_error)?;
            sqlx::query("SELECT set_config('app.user_id', $1, true)")
                .bind(user_id.as_uuid().to_string())
                .execute(&mut *tx)
                .await
                .map_err(storage_error)?;

            let role_keys: Vec<String> = sqlx::query_scalar(
                "SELECT assignments.role_key FROM app.role_assignments AS assignments \
                 INNER JOIN app.users AS users ON users.id = assignments.user_id \
                 WHERE assignments.user_id = $1 AND assignments.revoked_at IS NULL \
                   AND users.status = 'active' ORDER BY assignments.role_key",
            )
            .bind(user_id.as_uuid())
            .fetch_all(&mut *tx)
            .await
            .map_err(storage_error)?;

            let mut roles = Vec::with_capacity(role_keys.len());
            for role_key in role_keys {
                let role = match role_key.as_str() {
                    "admin" => PrivilegedRole::Admin,
                    "support_agent" => PrivilegedRole::SupportAgent,
                    _ => {
                        tracing::error!(role_key = %role_key, "unknown role key in database");
                        return Err(RoleRepositoryError);
                    }
                };
                roles.push(role);
            }

            tx.commit().await.map_err(storage_error)?;
            Ok(roles)
        }
    }
}

/// Privileged adapter. Its pool must use the isolated BYPASSRLS security-operator role.
#[derive(Clone)]
pub struct PgRoleAssignmentRepository {
    pool: PgPool,
}

impl PgRoleAssignmentRepository {
    /// Creates the repository from a dedicated security-operator pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn actor_is_admin(
        tx: &mut Transaction<'_, Postgres>,
        actor: UserId,
    ) -> Result<bool, RoleRepositoryError> {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM app.users WHERE id = $1 AND status = 'active') \
             AND EXISTS (SELECT 1 FROM app.role_assignments \
                         WHERE user_id = $1 AND role_key = 'admin' AND revoked_at IS NULL)",
        )
        .bind(actor.as_uuid())
        .fetch_one(&mut **tx)
        .await
        .map_err(storage_error)
    }

    async fn target_is_active(
        tx: &mut Transaction<'_, Postgres>,
        target: UserId,
    ) -> Result<bool, RoleRepositoryError> {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM app.users WHERE id = $1 AND status = 'active')",
        )
        .bind(target.as_uuid())
        .fetch_one(&mut **tx)
        .await
        .map_err(storage_error)
    }

    async fn append_role_audit(
        tx: &mut Transaction<'_, Postgres>,
        actor: UserId,
        target: UserId,
        role: PrivilegedRole,
        action: &str,
    ) -> Result<(), RoleRepositoryError> {
        let metadata = format!("{{\"role\":\"{}\"}}", role.as_str());
        sqlx::query(
            "INSERT INTO app.security_event_outbox \
             (event_type, actor_user_id, target_type, target_id, outcome, metadata, dedupe_key) \
             VALUES ($1, $2, 'user', $3, 'success', $4::jsonb, 'role-change:' || gen_random_uuid()::text)",
        )
        .bind(action)
        .bind(actor.as_uuid())
        .bind(target.as_uuid().to_string())
        .bind(metadata)
        .execute(&mut **tx)
        .await
        .map_err(storage_error)?;
        Ok(())
    }
}

#[allow(clippy::manual_async_fn)]
impl RoleAssignmentRepository for PgRoleAssignmentRepository {
    fn grant(
        &self,
        actor: UserId,
        target: UserId,
        role: PrivilegedRole,
    ) -> impl std::future::Future<Output = Result<RoleChangeOutcome, RoleRepositoryError>> + Send + '_
    {
        async move {
            let mut tx = self.pool.begin().await.map_err(storage_error)?;
            if actor == target {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::NotAuthorized);
            }
            // Serialize privileged mutations against administrator revocation. The
            // authorization check must happen after acquiring these locks.
            sqlx::query(
                "SELECT id FROM app.role_assignments \
                 WHERE role_key = 'admin' AND revoked_at IS NULL FOR UPDATE",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(storage_error)?;
            if !Self::actor_is_admin(&mut tx, actor).await? {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::NotAuthorized);
            }
            if !Self::target_is_active(&mut tx, target).await? {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::TargetInactive);
            }

            let inserted = sqlx::query_scalar::<_, uuid::Uuid>(
                "INSERT INTO app.role_assignments (user_id, role_key, granted_by_user_id) \
                 VALUES ($1, $2, $3) ON CONFLICT (user_id, role_key) WHERE revoked_at IS NULL \
                 DO NOTHING RETURNING id",
            )
            .bind(target.as_uuid())
            .bind(role.as_str())
            .bind(actor.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage_error)?;
            if inserted.is_none() {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::AlreadyAssigned);
            }

            Self::append_role_audit(&mut tx, actor, target, role, "security.role.grant").await?;
            tx.commit().await.map_err(storage_error)?;
            Ok(RoleChangeOutcome::Granted)
        }
    }

    fn revoke(
        &self,
        actor: UserId,
        target: UserId,
        role: PrivilegedRole,
    ) -> impl std::future::Future<Output = Result<RoleChangeOutcome, RoleRepositoryError>> + Send + '_
    {
        async move {
            let mut tx = self.pool.begin().await.map_err(storage_error)?;
            if actor == target {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::NotAuthorized);
            }
            // Serialize privileged mutations against administrator revocation. The
            // authorization check must happen after acquiring these locks.
            sqlx::query(
                "SELECT id FROM app.role_assignments \
                 WHERE role_key = 'admin' AND revoked_at IS NULL FOR UPDATE",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(storage_error)?;
            if !Self::actor_is_admin(&mut tx, actor).await? {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::NotAuthorized);
            }
            if !Self::target_is_active(&mut tx, target).await? {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::TargetInactive);
            }

            if role == PrivilegedRole::Admin {
                // Lock all active admin rows to serialize concurrent last-admin revocations.
                sqlx::query(
                    "SELECT id FROM app.role_assignments \
                     WHERE role_key = 'admin' AND revoked_at IS NULL FOR UPDATE",
                )
                .fetch_all(&mut *tx)
                .await
                .map_err(storage_error)?;
                let active_admins: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM app.role_assignments \
                     WHERE role_key = 'admin' AND revoked_at IS NULL",
                )
                .fetch_one(&mut *tx)
                .await
                .map_err(storage_error)?;
                if active_admins <= 1 {
                    tx.commit().await.map_err(storage_error)?;
                    return Ok(RoleChangeOutcome::LastAdministrator);
                }
            }

            let revoked = sqlx::query_scalar::<_, uuid::Uuid>(
                "UPDATE app.role_assignments SET revoked_at = now() \
                 WHERE user_id = $1 AND role_key = $2 AND revoked_at IS NULL RETURNING id",
            )
            .bind(target.as_uuid())
            .bind(role.as_str())
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage_error)?;
            if revoked.is_none() {
                tx.commit().await.map_err(storage_error)?;
                return Ok(RoleChangeOutcome::NotAssigned);
            }

            Self::append_role_audit(&mut tx, actor, target, role, "security.role.revoke").await?;
            tx.commit().await.map_err(storage_error)?;
            Ok(RoleChangeOutcome::Revoked)
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
fn storage_error(error: sqlx::Error) -> RoleRepositoryError {
    tracing::error!(error = %error, "role-management persistence operation failed");
    RoleRepositoryError
}
