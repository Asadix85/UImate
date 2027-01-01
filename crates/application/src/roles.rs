//! Privileged role-management use cases and persistence port.

#![forbid(unsafe_code)]

use std::{fmt, future::Future};
use uimate_domain::UserId;

/// Roles that may be granted by an already-authorized administrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivilegedRole {
    /// Limited support access.
    SupportAgent,
    /// Full application administration.
    Admin,
}

impl PrivilegedRole {
    /// Returns the stable database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SupportAgent => "support_agent",
            Self::Admin => "admin",
        }
    }
}

/// Result of a privileged role mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleChangeOutcome {
    /// The role was granted.
    Granted,
    /// The role was revoked.
    Revoked,
    /// The target already has the active role.
    AlreadyAssigned,
    /// The target does not have the active role.
    NotAssigned,
    /// The actor is not an active administrator or attempted self-modification.
    NotAuthorized,
    /// The target account is not active.
    TargetInactive,
    /// The operation would remove the last active administrator.
    LastAdministrator,
}

/// Privileged role repository. Its adapter must use a dedicated, least-privilege pool.
pub trait RoleAssignmentRepository: Send + Sync {
    /// Grants a role after verifying the actor is an active administrator.
    ///
    /// # Errors
    /// Returns an error when the role repository fails.
    fn grant(
        &self,
        actor: UserId,
        target: UserId,
        role: PrivilegedRole,
    ) -> impl Future<Output = Result<RoleChangeOutcome, RoleRepositoryError>> + Send + '_;

    /// Revokes a role after verifying the actor is an active administrator.
    ///
    /// # Errors
    /// Returns an error when the role repository fails.
    fn revoke(
        &self,
        actor: UserId,
        target: UserId,
        role: PrivilegedRole,
    ) -> impl Future<Output = Result<RoleChangeOutcome, RoleRepositoryError>> + Send + '_;
}

/// User-scoped role lookup persistence port. Its adapter must use the ordinary RLS runtime pool.
pub trait RoleQueryRepository: Send + Sync {
    /// Returns active roles visible to the supplied authenticated user.
    ///
    /// # Errors
    /// Returns an error when persistence fails or an unknown role key is encountered.
    fn active_roles<'a>(
        &'a self,
        user_id: UserId,
    ) -> impl Future<Output = Result<Vec<PrivilegedRole>, RoleRepositoryError>> + Send + 'a;
}

/// Reads the current user's active role assignments through the ordinary RLS pool.
pub struct RoleQueryService<R> {
    repository: R,
}

impl<R: RoleQueryRepository> RoleQueryService<R> {
    /// Creates a role query service.
    #[must_use]
    pub const fn new(repository: R) -> Self {
        Self { repository }
    }

    /// Returns the active roles for an authenticated user.
    ///
    /// # Errors
    /// Returns an error when the role query fails.
    pub async fn active_roles(
        &self,
        user_id: UserId,
    ) -> Result<Vec<PrivilegedRole>, RoleRepositoryError> {
        self.repository.active_roles(user_id).await
    }
}

/// Opaque role persistence failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleRepositoryError;

impl fmt::Display for RoleRepositoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("role-management operation failed")
    }
}
impl std::error::Error for RoleRepositoryError {}

/// Coordinates administrator-only role changes.
pub struct RoleManagementService<R> {
    repository: R,
}

impl<R: RoleAssignmentRepository> RoleManagementService<R> {
    /// Creates a role service backed by a dedicated security-operator repository.
    #[must_use]
    pub const fn new(repository: R) -> Self {
        Self { repository }
    }

    /// Grants a role. Actor identity must come from authenticated server context.
    ///
    /// # Errors
    /// Returns an error when the security repository fails.
    pub async fn grant(
        &self,
        actor: UserId,
        target: UserId,
        role: PrivilegedRole,
    ) -> Result<RoleChangeOutcome, RoleRepositoryError> {
        self.repository.grant(actor, target, role).await
    }

    /// Revokes a role. The adapter protects the final active administrator.
    ///
    /// # Errors
    /// Returns an error when the security repository fails.
    pub async fn revoke(
        &self,
        actor: UserId,
        target: UserId,
        role: PrivilegedRole,
    ) -> Result<RoleChangeOutcome, RoleRepositoryError> {
        self.repository.revoke(actor, target, role).await
    }
}
