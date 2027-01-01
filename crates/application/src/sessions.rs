//! Application use cases and ports for revocable user sessions.

#![forbid(unsafe_code)]

use std::{fmt, future::Future};

use chrono::{DateTime, Duration, Utc};
use uimate_domain::{SessionId, UserId};

/// Opaque bearer credential. Its debug representation is always redacted.
pub struct SessionSecret(String);

impl SessionSecret {
    /// Wraps a newly issued opaque token.
    ///
    /// Callers must only construct this from a cryptographically secure issuer.
    #[must_use]
    pub fn from_issued_value(value: String) -> Self {
        Self(value)
    }

    /// Exposes the token for a single transport boundary, such as a secure cookie.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionSecret([REDACTED])")
    }
}

/// Issues unpredictable opaque session credentials.
pub trait SessionTokenIssuer: Send + Sync {
    /// Creates a new bearer credential.
    fn issue(&self) -> SessionSecret;
}

/// Supplies UTC time to make session policy deterministic in tests.
pub trait SessionClock: Send + Sync {
    /// Returns the current UTC instant.
    fn now(&self) -> DateTime<Utc>;
}

/// Authenticated identity resolved from an active opaque session token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionPrincipal {
    id: SessionId,
    user_id: UserId,
    expires_at: DateTime<Utc>,
    authenticated_at: DateTime<Utc>,
}

impl SessionPrincipal {
    /// Creates a principal from a trusted session repository result.
    #[must_use]
    pub const fn new(id: SessionId, user_id: UserId, expires_at: DateTime<Utc>) -> Self {
        Self::new_with_authentication_time(id, user_id, expires_at, DateTime::<Utc>::MIN_UTC)
    }

    /// Creates a principal with the original successful authentication instant.
    #[must_use]
    pub const fn new_with_authentication_time(
        id: SessionId,
        user_id: UserId,
        expires_at: DateTime<Utc>,
        authenticated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            user_id,
            expires_at,
            authenticated_at,
        }
    }

    /// Returns the resolved session identifier.
    #[must_use]
    pub const fn id(self) -> SessionId {
        self.id
    }

    /// Returns the canonical `UImate` user identifier.
    #[must_use]
    pub const fn user_id(self) -> UserId {
        self.user_id
    }

    /// Returns the session's absolute expiry instant.
    #[must_use]
    pub const fn expires_at(self) -> DateTime<Utc> {
        self.expires_at
    }

    /// Returns the time of the original successful authentication.
    ///
    /// This timestamp is preserved across routine session rotations and can be
    /// used to require step-up authentication for sensitive account changes.
    #[must_use]
    pub const fn authenticated_at(self) -> DateTime<Utc> {
        self.authenticated_at
    }
}

/// Persistence boundary for session state transitions.
///
/// Implementations must perform rotation atomically and scope every query to
/// the supplied user. Raw credentials may be used only to compute their
/// database digest and must never be persisted or logged.
pub trait SessionRepository: Send + Sync {
    /// Resolves a raw bearer token to its active principal without user RLS context.
    ///
    /// Implementations must use a narrowly privileged database function, hash the
    /// supplied token inside the database boundary, reject revoked/expired sessions
    /// and inactive users, and never log or persist the raw token.
    ///
    /// # Errors
    /// Returns an error when persistence fails.
    fn resolve_session<'a>(
        &'a self,
        token: &'a str,
    ) -> impl Future<Output = Result<Option<SessionPrincipal>, SessionRepositoryError>> + Send + 'a;

    /// Persists a session only when the user is allowed to authenticate.
    ///
    /// # Errors
    ///
    /// Returns an error when the user is inactive or persistence fails.
    fn create_session<'a>(
        &'a self,
        user_id: UserId,
        token: &'a str,
        expires_at: DateTime<Utc>,
        device_label: Option<&'a str>,
    ) -> impl Future<Output = Result<SessionId, SessionRepositoryError>> + Send + 'a;

    /// Atomically revokes an active predecessor and creates its successor.
    ///
    /// Returns no identifier when the predecessor is missing, expired, revoked,
    /// or belongs to a different user.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails.
    fn rotate_session<'a>(
        &'a self,
        user_id: UserId,
        current_token: &'a str,
        next_token: &'a str,
        expires_at: DateTime<Utc>,
        device_label: Option<&'a str>,
    ) -> impl Future<Output = Result<Option<SessionId>, SessionRepositoryError>> + Send + 'a;

    /// Revokes the matching active session, returning whether it was changed.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails.
    fn revoke_session<'a>(
        &'a self,
        user_id: UserId,
        token: &'a str,
    ) -> impl Future<Output = Result<bool, SessionRepositoryError>> + Send + 'a;

    /// Revokes every non-revoked session belonging to the user.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails.
    fn revoke_all_sessions(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = Result<u64, SessionRepositoryError>> + Send + '_;
}

/// Opaque persistence failure; implementation details stay outside API errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionRepositoryError;

impl fmt::Display for SessionRepositoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("session persistence operation failed")
    }
}

impl std::error::Error for SessionRepositoryError {}

/// Session lifetime supplied by approved application configuration.
#[derive(Debug, Clone, Copy)]
pub struct SessionPolicy {
    lifetime: Duration,
}

impl SessionPolicy {
    /// Creates a policy with a positive session lifetime.
    ///
    /// # Errors
    ///
    /// Returns `SessionError::InvalidPolicy` when the lifetime is not positive.
    pub fn new(lifetime: Duration) -> Result<Self, SessionError> {
        if lifetime <= Duration::zero() {
            return Err(SessionError::InvalidPolicy);
        }

        Ok(Self { lifetime })
    }
}

/// A newly created session. The bearer token is intentionally redacted in logs.
#[derive(Debug)]
pub struct SessionGrant {
    id: SessionId,
    token: SessionSecret,
    expires_at: DateTime<Utc>,
}

impl SessionGrant {
    /// Returns the stable session identifier.
    #[must_use]
    pub const fn id(&self) -> SessionId {
        self.id
    }

    /// Returns the bearer token for secure one-time delivery to the client.
    #[must_use]
    pub fn token(&self) -> &SessionSecret {
        &self.token
    }

    /// Returns the expiry instant.
    #[must_use]
    pub const fn expires_at(&self) -> DateTime<Utc> {
        self.expires_at
    }
}

/// Errors returned by session use cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionError {
    /// The configured lifetime is invalid or cannot be represented.
    InvalidPolicy,
    /// The optional device label is empty or exceeds the schema limit.
    InvalidDeviceLabel,
    /// The supplied session is not active and cannot be used.
    InvalidSession,
    /// Persistence failed; the underlying database detail is not exposed.
    Repository,
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidPolicy => "session policy is invalid",
            Self::InvalidDeviceLabel => "device label is invalid",
            Self::InvalidSession => "session is not active",
            Self::Repository => "session operation failed",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for SessionError {}

/// Coordinates session creation, rotation, logout and global revocation.
pub struct SessionService<R, I, C> {
    repository: R,
    issuer: I,
    clock: C,
    policy: SessionPolicy,
}

impl<R, I, C> SessionService<R, I, C>
where
    R: SessionRepository,
    I: SessionTokenIssuer,
    C: SessionClock,
{
    /// Creates a service using explicit persistence, token, clock and lifetime policies.
    #[must_use]
    pub const fn new(repository: R, issuer: I, clock: C, policy: SessionPolicy) -> Self {
        Self {
            repository,
            issuer,
            clock,
            policy,
        }
    }

    /// Creates a session for an already authenticated user.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid device label, unrepresentable expiry,
    /// inactive user, or persistence failure.
    pub async fn create(
        &self,
        user_id: UserId,
        device_label: Option<String>,
    ) -> Result<SessionGrant, SessionError> {
        let device_label = normalize_device_label(device_label)?;
        let expires_at = self.expiry_from_now()?;
        let token = self.issuer.issue();
        let id = self
            .repository
            .create_session(user_id, token.expose(), expires_at, device_label.as_deref())
            .await
            .map_err(|_| SessionError::Repository)?;

        Ok(SessionGrant {
            id,
            token,
            expires_at,
        })
    }

    /// Rotates a session, invalidating its predecessor in the same transaction.
    ///
    /// # Errors
    ///
    /// Returns `InvalidSession` when the current credential is no longer active,
    /// or a persistence/policy error otherwise.
    pub async fn rotate(
        &self,
        user_id: UserId,
        current_token: &str,
        device_label: Option<String>,
    ) -> Result<SessionGrant, SessionError> {
        if current_token.is_empty() || current_token.len() > 256 {
            return Err(SessionError::InvalidSession);
        }

        let device_label = normalize_device_label(device_label)?;
        let expires_at = self.expiry_from_now()?;
        let next_token = self.issuer.issue();
        let id = self
            .repository
            .rotate_session(
                user_id,
                current_token,
                next_token.expose(),
                expires_at,
                device_label.as_deref(),
            )
            .await
            .map_err(|_| SessionError::Repository)?
            .ok_or(SessionError::InvalidSession)?;

        Ok(SessionGrant {
            id,
            token: next_token,
            expires_at,
        })
    }

    /// Logs out the current session without affecting other devices.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails.
    pub async fn logout(&self, user_id: UserId, current_token: &str) -> Result<bool, SessionError> {
        if current_token.is_empty() || current_token.len() > 256 {
            return Ok(false);
        }

        self.repository
            .revoke_session(user_id, current_token)
            .await
            .map_err(|_| SessionError::Repository)
    }

    /// Revokes all active sessions for the user, including the current one.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails.
    pub async fn revoke_all(&self, user_id: UserId) -> Result<u64, SessionError> {
        self.repository
            .revoke_all_sessions(user_id)
            .await
            .map_err(|_| SessionError::Repository)
    }

    fn expiry_from_now(&self) -> Result<DateTime<Utc>, SessionError> {
        self.clock
            .now()
            .checked_add_signed(self.policy.lifetime)
            .ok_or(SessionError::InvalidPolicy)
    }
}

fn normalize_device_label(value: Option<String>) -> Result<Option<String>, SessionError> {
    value
        .map(|label| {
            let normalized = label.trim();
            if normalized.is_empty() || normalized.chars().count() > 100 {
                return Err(SessionError::InvalidDeviceLabel);
            }
            Ok(normalized.to_owned())
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use chrono::{DateTime, Duration, Utc};
    use uimate_domain::{SessionId, UserId};

    use super::{
        SessionClock, SessionError, SessionPolicy, SessionRepository, SessionRepositoryError,
        SessionSecret, SessionService, SessionTokenIssuer,
    };

    #[derive(Default)]
    struct MemoryRepository(Mutex<Vec<MemorySession>>);

    struct MemorySession {
        id: SessionId,
        user_id: UserId,
        token: String,
        expires_at: DateTime<Utc>,
        revoked: bool,
    }

    // Keep the explicit Send future return type required by the production port.
    #[allow(clippy::manual_async_fn)]
    impl SessionRepository for MemoryRepository {
        fn resolve_session<'a>(
            &'a self,
            token: &'a str,
        ) -> impl std::future::Future<
            Output = Result<Option<super::SessionPrincipal>, SessionRepositoryError>,
        > + Send
        + 'a {
            async move {
                if token.is_empty() || token.len() > 256 {
                    return Ok(None);
                }
                let sessions = self.0.lock().expect("memory lock");
                Ok(sessions
                    .iter()
                    .find(|session| {
                        session.token == token
                            && !session.revoked
                            && session.expires_at > Utc::now()
                    })
                    .map(|session| {
                        super::SessionPrincipal::new(
                            session.id,
                            session.user_id,
                            session.expires_at,
                        )
                    }))
            }
        }

        fn create_session<'a>(
            &'a self,
            user_id: UserId,
            token: &'a str,
            expires_at: DateTime<Utc>,
            _device_label: Option<&'a str>,
        ) -> impl std::future::Future<Output = Result<SessionId, SessionRepositoryError>> + Send + 'a
        {
            async move {
                let id = SessionId::new();
                self.0.lock().expect("memory lock").push(MemorySession {
                    id,
                    user_id,
                    token: token.to_owned(),
                    expires_at,
                    revoked: false,
                });
                Ok(id)
            }
        }

        fn rotate_session<'a>(
            &'a self,
            user_id: UserId,
            current_token: &'a str,
            next_token: &'a str,
            expires_at: DateTime<Utc>,
            _device_label: Option<&'a str>,
        ) -> impl std::future::Future<Output = Result<Option<SessionId>, SessionRepositoryError>>
        + Send
        + 'a {
            async move {
                let mut sessions = self.0.lock().expect("memory lock");
                let Some(current) = sessions.iter_mut().find(|session| {
                    session.user_id == user_id && session.token == current_token && !session.revoked
                }) else {
                    return Ok(None);
                };
                current.revoked = true;
                let id = SessionId::new();
                sessions.push(MemorySession {
                    id,
                    user_id,
                    token: next_token.to_owned(),
                    expires_at,
                    revoked: false,
                });
                Ok(Some(id))
            }
        }

        fn revoke_session<'a>(
            &'a self,
            user_id: UserId,
            token: &'a str,
        ) -> impl std::future::Future<Output = Result<bool, SessionRepositoryError>> + Send + 'a
        {
            async move {
                let mut sessions = self.0.lock().expect("memory lock");
                let Some(session) = sessions.iter_mut().find(|session| {
                    session.user_id == user_id && session.token == token && !session.revoked
                }) else {
                    return Ok(false);
                };
                session.revoked = true;
                Ok(true)
            }
        }

        fn revoke_all_sessions(
            &self,
            user_id: UserId,
        ) -> impl std::future::Future<Output = Result<u64, SessionRepositoryError>> + Send + '_
        {
            async move {
                let mut sessions = self.0.lock().expect("memory lock");
                let mut revoked = 0;
                for session in sessions.iter_mut() {
                    if session.user_id == user_id && !session.revoked {
                        session.revoked = true;
                        revoked += 1;
                    }
                }
                Ok(revoked)
            }
        }
    }

    struct TestIssuer(AtomicUsize);

    impl SessionTokenIssuer for TestIssuer {
        fn issue(&self) -> SessionSecret {
            let next = self.0.fetch_add(1, Ordering::SeqCst);
            SessionSecret::from_issued_value(format!("test-token-{next}"))
        }
    }

    struct FixedClock(DateTime<Utc>);

    impl SessionClock for FixedClock {
        fn now(&self) -> DateTime<Utc> {
            self.0
        }
    }

    fn service() -> SessionService<MemoryRepository, TestIssuer, FixedClock> {
        let policy = SessionPolicy::new(Duration::hours(1)).expect("valid policy");
        SessionService::new(
            MemoryRepository::default(),
            TestIssuer(AtomicUsize::new(1)),
            FixedClock(
                DateTime::parse_from_rfc3339("2027-01-01T12:00:00Z")
                    .expect("valid timestamp")
                    .with_timezone(&Utc),
            ),
            policy,
        )
    }

    fn token(grant: &super::SessionGrant) -> &str {
        grant.token().expose()
    }

    #[tokio::test]
    async fn create_rotate_logout_and_revoke_all_follow_expected_lifecycle() {
        let service = service();
        let user_id = UserId::new();
        let first = service
            .create(user_id, Some("  Laptop  ".to_owned()))
            .await
            .expect("create session");
        assert_eq!(token(&first), "test-token-1");
        assert_eq!(first.expires_at().to_rfc3339(), "2027-01-01T13:00:00+00:00");

        let second = service
            .rotate(user_id, token(&first), Some("Laptop".to_owned()))
            .await
            .expect("rotate session");
        assert_eq!(token(&second), "test-token-2");
        assert!(
            !service
                .logout(user_id, token(&first))
                .await
                .expect("logout old session")
        );
        assert!(
            service
                .logout(user_id, token(&second))
                .await
                .expect("logout current session")
        );
        let third = service
            .create(user_id, None)
            .await
            .expect("create another session");
        assert_eq!(token(&third), "test-token-3");
        assert_eq!(service.revoke_all(user_id).await.expect("revoke all"), 1);
        assert!(
            !service
                .logout(user_id, token(&third))
                .await
                .expect("revoked session stays revoked")
        );
    }

    #[tokio::test]
    async fn repository_resolves_only_active_unexpired_sessions() {
        let repository = MemoryRepository::default();
        let user_id = UserId::new();
        let expiry = Utc::now() + Duration::hours(1);
        let session_id = repository
            .create_session(user_id, "valid-token", expiry, None)
            .await
            .expect("create session");

        let principal = repository
            .resolve_session("valid-token")
            .await
            .expect("resolve session")
            .expect("active session");
        assert_eq!(principal.id(), session_id);
        assert_eq!(principal.user_id(), user_id);
        assert_eq!(principal.expires_at(), expiry);
        assert!(
            repository
                .resolve_session("unknown-token")
                .await
                .expect("lookup")
                .is_none()
        );
        assert!(
            repository
                .resolve_session("")
                .await
                .expect("empty lookup")
                .is_none()
        );

        assert!(
            repository
                .revoke_session(user_id, "valid-token")
                .await
                .expect("revoke")
        );
        assert!(
            repository
                .resolve_session("valid-token")
                .await
                .expect("lookup revoked")
                .is_none()
        );

        repository
            .create_session(
                user_id,
                "expired-token",
                Utc::now() - Duration::minutes(1),
                None,
            )
            .await
            .expect("create expired session fixture");
        assert!(
            repository
                .resolve_session("expired-token")
                .await
                .expect("lookup expired")
                .is_none()
        );
    }

    #[tokio::test]
    async fn concurrent_rotation_has_only_one_winner() {
        let service = service();
        let user_id = UserId::new();
        let first = service.create(user_id, None).await.expect("create session");
        let current_token = token(&first).to_owned();

        let (left, right) = tokio::join!(
            service.rotate(user_id, &current_token, None),
            service.rotate(user_id, &current_token, None)
        );
        assert_ne!(left.is_ok(), right.is_ok());
    }

    #[tokio::test]
    async fn invalid_device_labels_and_credentials_fail_closed() {
        let service = service();
        let user_id = UserId::new();

        assert_eq!(
            service.create(user_id, Some("   ".to_owned())).await.err(),
            Some(SessionError::InvalidDeviceLabel)
        );
        assert_eq!(
            service.rotate(user_id, "", None).await.err(),
            Some(SessionError::InvalidSession)
        );
        assert!(
            !service
                .logout(user_id, "")
                .await
                .expect("empty logout is harmless")
        );
    }

    #[test]
    fn session_secrets_are_redacted_from_debug_output() {
        let secret = SessionSecret::from_issued_value("never-log-this".to_owned());
        assert!(!format!("{secret:?}").contains("never-log-this"));
    }
}
