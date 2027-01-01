//! Append-only audit event contract.

#![forbid(unsafe_code)]

use std::{fmt, future::Future};

use serde_json::Value;
use uimate_domain::UserId;
use uuid::Uuid;

/// Outcome recorded for an auditable action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditOutcome {
    /// The action completed successfully.
    Success,
    /// The action was denied by policy.
    Denied,
    /// The action failed.
    Failure,
}

impl AuditOutcome {
    /// Returns the stable database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Denied => "denied",
            Self::Failure => "failure",
        }
    }
}

/// A validated, privacy-conscious audit event.
#[derive(Clone)]
pub struct AuditEvent {
    actor_user_id: Option<UserId>,
    action: String,
    target_type: Option<String>,
    target_id: Option<String>,
    outcome: AuditOutcome,
    request_id: Option<Uuid>,
    metadata_json: String,
}

impl fmt::Debug for AuditEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted_target = self.target_id.as_ref().map(|_| "[REDACTED]");
        formatter
            .debug_struct("AuditEvent")
            .field("actor_user_id", &self.actor_user_id)
            .field("action", &self.action)
            .field("target_type", &self.target_type)
            .field("target_id", &redacted_target)
            .field("outcome", &self.outcome)
            .field("request_id", &self.request_id)
            .field("metadata_json", &"[REDACTED]")
            .finish()
    }
}

impl AuditEvent {
    /// Creates an event. Metadata must be a JSON object without secrets or raw personal data.
    ///
    /// # Errors
    /// Returns `InvalidEvent` when a field exceeds the database contract.
    pub fn new(
        actor_user_id: Option<UserId>,
        action: impl Into<String>,
        target_type: Option<String>,
        target_id: Option<String>,
        outcome: AuditOutcome,
        request_id: Option<Uuid>,
        metadata_json: impl Into<String>,
    ) -> Result<Self, AuditError> {
        let action = action.into();
        let metadata_json = metadata_json.into();
        if action.trim().is_empty()
            || action.chars().count() > 120
            || target_type.as_ref().is_some_and(|v| v.chars().count() > 80)
            || target_id.as_ref().is_some_and(|v| v.chars().count() > 255)
            || metadata_json.len() > 8192
        {
            return Err(AuditError::InvalidEvent);
        }
        let metadata: Value =
            serde_json::from_str(&metadata_json).map_err(|_| AuditError::InvalidEvent)?;
        if !metadata.is_object() || contains_sensitive_metadata_key(&metadata) {
            return Err(AuditError::InvalidEvent);
        }
        Ok(Self {
            actor_user_id,
            action,
            target_type,
            target_id,
            outcome,
            request_id,
            metadata_json,
        })
    }

    /// Returns the actor identifier.
    #[must_use]
    pub const fn actor_user_id(&self) -> Option<UserId> {
        self.actor_user_id
    }
    /// Returns the action key.
    #[must_use]
    pub fn action(&self) -> &str {
        &self.action
    }
    /// Returns the target type.
    #[must_use]
    pub fn target_type(&self) -> Option<&str> {
        self.target_type.as_deref()
    }
    /// Returns the target identifier.
    #[must_use]
    pub fn target_id(&self) -> Option<&str> {
        self.target_id.as_deref()
    }
    /// Returns the outcome.
    #[must_use]
    pub const fn outcome(&self) -> AuditOutcome {
        self.outcome
    }
    /// Returns the request correlation identifier.
    #[must_use]
    pub const fn request_id(&self) -> Option<Uuid> {
        self.request_id
    }
    /// Returns the JSON metadata object text.
    #[must_use]
    pub fn metadata_json(&self) -> &str {
        &self.metadata_json
    }
}

/// Audit persistence failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditError {
    /// Event fields violate the audit schema contract.
    InvalidEvent,
    /// The dedicated audit-writer database role rejected or failed the write.
    Persistence,
}

impl fmt::Display for AuditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidEvent => "audit event is invalid",
            Self::Persistence => "audit event could not be persisted",
        })
    }
}
impl std::error::Error for AuditError {}

/// Dedicated append-only audit persistence port.
pub trait AuditWriter: Send + Sync {
    /// Appends one event; implementations must not update or delete prior events.
    ///
    /// # Errors
    /// Returns an error when the dedicated audit-writer role cannot append the event.
    fn append<'a>(
        &'a self,
        event: &'a AuditEvent,
    ) -> impl Future<Output = Result<(), AuditError>> + Send + 'a;
}

fn contains_sensitive_metadata_key(value: &Value) -> bool {
    const SENSITIVE_KEYS: &[&str] = &[
        "password",
        "token",
        "accesstoken",
        "refreshtoken",
        "authorization",
        "cookie",
        "initdata",
        "challenge",
        "secret",
        "credential",
        "credentials",
        "privatekey",
        "email",
        "phone",
        "studentid",
        "studentnumber",
        "telegramid",
        "providersubject",
    ];

    match value {
        Value::Object(entries) => entries.iter().any(|(key, nested)| {
            let normalized: String = key
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|character| character.to_ascii_lowercase())
                .collect();
            SENSITIVE_KEYS.contains(&normalized.as_str()) || contains_sensitive_metadata_key(nested)
        }),
        Value::Array(values) => values.iter().any(contains_sensitive_metadata_key),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{AuditError, AuditEvent, AuditOutcome};

    #[test]
    fn audit_metadata_must_be_a_json_object() {
        assert!(
            AuditEvent::new(
                None,
                "test.action",
                None,
                None,
                AuditOutcome::Success,
                None,
                "[]"
            )
            .is_err()
        );
        assert!(
            AuditEvent::new(
                None,
                "test.action",
                None,
                None,
                AuditOutcome::Success,
                None,
                "not-json"
            )
            .is_err()
        );
    }

    #[test]
    fn audit_metadata_rejects_sensitive_keys_recursively() {
        for metadata in [
            r#"{"access_token":"secret"}"#,
            r#"{"nested":{"studentNumber":"123"}}"#,
            r#"{"cookie":"session"}"#,
        ] {
            assert_eq!(
                AuditEvent::new(
                    None,
                    "test.action",
                    None,
                    None,
                    AuditOutcome::Success,
                    None,
                    metadata
                )
                .expect_err("sensitive metadata must be rejected"),
                AuditError::InvalidEvent,
            );
        }
    }

    #[test]
    fn debug_output_redacts_target_and_metadata() {
        let event = AuditEvent::new(
            None,
            "test.action",
            Some("user".to_owned()),
            Some("synthetic-sensitive-target".to_owned()),
            AuditOutcome::Success,
            None,
            r#"{"provider":"telegram"}"#,
        )
        .expect("valid event");
        let debug = format!("{event:?}");
        assert!(!debug.contains("synthetic-sensitive-target"));
        assert!(!debug.contains("telegram"));
        assert!(debug.contains("[REDACTED]"));
    }

    #[test]
    fn audit_metadata_accepts_safe_operational_fields() {
        assert!(
            AuditEvent::new(
                None,
                "test.action",
                Some("user".to_owned()),
                Some("synthetic-id".to_owned()),
                AuditOutcome::Success,
                None,
                r#"{"provider":"telegram","attempt":2}"#,
            )
            .is_ok()
        );
    }
}
