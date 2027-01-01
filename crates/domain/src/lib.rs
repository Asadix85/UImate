//! Framework-independent identity primitives and business invariants for `UImate`.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A stable internal identifier for a `UImate` user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UserId(Uuid);

impl UserId {
    /// Creates a new random user identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Wraps an existing UUID as a user identifier.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for UserId {
    fn default() -> Self {
        Self::new()
    }
}

/// A stable identifier for a `UImate` application session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(Uuid);

impl SessionId {
    /// Creates a new random session identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Wraps an existing UUID as a session identifier.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

/// A stable identifier for a linked external identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExternalIdentityId(Uuid);

impl ExternalIdentityId {
    /// Creates a new random external identity identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Wraps an existing UUID as an external identity identifier.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for ExternalIdentityId {
    fn default() -> Self {
        Self::new()
    }
}

/// Lifecycle state for a `UImate` user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserStatus {
    /// The user may authenticate and use permitted features.
    Active,
    /// Authentication is blocked pending an administrative decision.
    Suspended,
    /// The account is undergoing the approved deletion workflow.
    DeletionPending,
    /// The account is logically deleted and cannot authenticate.
    Deleted,
}

/// A minimal user aggregate; authentication credentials live elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct User {
    id: UserId,
    status: UserStatus,
}

impl User {
    /// Creates a user aggregate from its identity and lifecycle state.
    #[must_use]
    pub const fn new(id: UserId, status: UserStatus) -> Self {
        Self { id, status }
    }

    /// Returns the stable user identifier.
    #[must_use]
    pub const fn id(self) -> UserId {
        self.id
    }

    /// Returns the current lifecycle state.
    #[must_use]
    pub const fn status(self) -> UserStatus {
        self.status
    }

    /// Returns whether the account is allowed to start an authenticated session.
    #[must_use]
    pub const fn can_authenticate(self) -> bool {
        matches!(self.status, UserStatus::Active)
    }
}

/// A normalized provider key for an external identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ProviderKey(String);

impl ProviderKey {
    /// Validates and creates a provider key.
    ///
    /// Keys are lowercase ASCII identifiers compatible with the database
    /// constraint: 2–64 characters, beginning with a lowercase letter or digit.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidProviderKey`] when the value is outside that format.
    pub fn parse(value: impl Into<String>) -> Result<Self, InvalidProviderKey> {
        let value = value.into();
        let bytes = value.as_bytes();
        let valid_start = bytes
            .first()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
        let valid_body = bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(byte)
        });

        if !(2..=64).contains(&bytes.len()) || !valid_start || !valid_body {
            return Err(InvalidProviderKey);
        }

        Ok(Self(value))
    }

    /// Returns the normalized provider key.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Error returned when an external provider key is malformed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidProviderKey;

impl std::fmt::Display for InvalidProviderKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .write_str("provider key must be 2–64 lowercase ASCII letters, digits, '.', '_' or '-'")
    }
}

impl std::error::Error for InvalidProviderKey {}

#[cfg(test)]
mod tests {
    use super::{ProviderKey, User, UserId, UserStatus};

    #[test]
    fn only_active_users_can_authenticate() {
        let id = UserId::new();

        assert!(User::new(id, UserStatus::Active).can_authenticate());
        assert!(!User::new(id, UserStatus::Suspended).can_authenticate());
        assert!(!User::new(id, UserStatus::DeletionPending).can_authenticate());
        assert!(!User::new(id, UserStatus::Deleted).can_authenticate());
    }

    #[test]
    fn provider_keys_follow_database_constraints() {
        assert_eq!(
            ProviderKey::parse("telegram")
                .expect("valid provider key")
                .as_str(),
            "telegram"
        );
        assert!(ProviderKey::parse("Google").is_err());
        assert!(ProviderKey::parse("x").is_err());
        assert!(ProviderKey::parse("telegram/unsafe").is_err());
        assert!(ProviderKey::parse("provider-that-is-way-too-long-".repeat(3)).is_err());
    }
}
