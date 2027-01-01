//! Provider-neutral LMS connector contracts for the academic sync pipeline.

#![forbid(unsafe_code)]

use std::{collections::HashSet, fmt, future::Future};

use serde_json::Value;
use uuid::Uuid;

/// Academic resource that a connector can synchronize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyncResource {
    /// Courses and course metadata.
    Courses,
    /// Student enrollments.
    Enrollments,
    /// Assignments and deadlines.
    Assignments,
    /// Course announcements and messages.
    Announcements,
    /// Timetable entries and academic events.
    Schedule,
}

impl SyncResource {
    /// Returns the stable database/API key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Courses => "courses",
            Self::Enrollments => "enrollments",
            Self::Assignments => "assignments",
            Self::Announcements => "announcements",
            Self::Schedule => "schedule",
        }
    }
}

/// A user-owned connector account reference. It deliberately contains no credentials.
#[derive(Clone)]
pub struct ConnectorAccount {
    account_id: Uuid,
    institution_slug: String,
    connector_key: String,
    external_account_ref: String,
}

impl fmt::Debug for ConnectorAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConnectorAccount")
            .field("account_id", &self.account_id)
            .field("institution_slug", &self.institution_slug)
            .field("connector_key", &self.connector_key)
            .field("external_account_ref", &"[REDACTED]")
            .finish()
    }
}

impl ConnectorAccount {
    /// Creates an account reference from server-validated identifiers.
    ///
    /// # Errors
    /// Returns `InvalidAccount` for malformed identifiers.
    pub fn new(
        account_id: Uuid,
        institution_slug: impl Into<String>,
        connector_key: impl Into<String>,
        external_account_ref: impl Into<String>,
    ) -> Result<Self, ConnectorContractError> {
        let institution_slug = institution_slug.into();
        let connector_key = connector_key.into();
        let external_account_ref = external_account_ref.into();
        if !valid_key(&institution_slug, 80)
            || !valid_key(&connector_key, 64)
            || external_account_ref.trim().is_empty()
            || external_account_ref.len() > 255
        {
            return Err(ConnectorContractError::InvalidAccount);
        }
        Ok(Self {
            account_id,
            institution_slug,
            connector_key,
            external_account_ref,
        })
    }

    /// Returns the internal connector-account identifier.
    #[must_use]
    pub const fn account_id(&self) -> Uuid {
        self.account_id
    }

    /// Returns the configured institution key.
    #[must_use]
    pub fn institution_slug(&self) -> &str {
        &self.institution_slug
    }

    /// Returns the connector implementation key.
    #[must_use]
    pub fn connector_key(&self) -> &str {
        &self.connector_key
    }

    /// Returns the upstream account reference. Never log or expose this value.
    #[must_use]
    pub fn external_account_ref(&self) -> &str {
        &self.external_account_ref
    }
}

/// Opaque, bounded continuation cursor. Debug output never reveals cursor contents.
#[derive(Clone)]
pub struct SyncCursor(String);

impl fmt::Debug for SyncCursor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SyncCursor([REDACTED])")
    }
}

impl SyncCursor {
    /// Validates and stores an opaque JSON object cursor.
    ///
    /// # Errors
    /// Returns `InvalidCursor` for non-object or oversized cursors.
    pub fn new(cursor: &Value) -> Result<Self, ConnectorContractError> {
        if !cursor.is_object() {
            return Err(ConnectorContractError::InvalidCursor);
        }
        let serialized =
            serde_json::to_string(&cursor).map_err(|_| ConnectorContractError::InvalidCursor)?;
        if serialized.len() > 8192 {
            return Err(ConnectorContractError::InvalidCursor);
        }
        Ok(Self(serialized))
    }

    /// Returns the cursor JSON text for persistence. Treat it as sensitive opaque state.
    #[must_use]
    pub fn as_json(&self) -> &str {
        &self.0
    }
}

/// One normalized upstream item. The payload is not included in Debug output.
#[derive(Clone)]
pub struct ConnectorRecord {
    resource: SyncResource,
    external_id: String,
    revision: Option<String>,
    payload_json: String,
}

impl fmt::Debug for ConnectorRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConnectorRecord")
            .field("resource", &self.resource)
            .field("external_id", &"[REDACTED]")
            .field("revision", &self.revision)
            .field("payload_json", &"[REDACTED]")
            .finish()
    }
}

impl ConnectorRecord {
    /// Creates a normalized record from a JSON object.
    ///
    /// # Errors
    /// Returns `InvalidRecord` for invalid identifiers, payload shape or size.
    pub fn new(
        resource: SyncResource,
        external_id: impl Into<String>,
        revision: Option<String>,
        payload: &Value,
    ) -> Result<Self, ConnectorContractError> {
        let external_id = external_id.into();
        if external_id.trim().is_empty()
            || external_id.len() > 255
            || revision.as_ref().is_some_and(|value| value.len() > 255)
            || !payload.is_object()
        {
            return Err(ConnectorContractError::InvalidRecord);
        }
        let payload_json =
            serde_json::to_string(&payload).map_err(|_| ConnectorContractError::InvalidRecord)?;
        if payload_json.len() > 65_536 {
            return Err(ConnectorContractError::InvalidRecord);
        }
        Ok(Self {
            resource,
            external_id,
            revision,
            payload_json,
        })
    }

    /// Returns the normalized resource kind.
    #[must_use]
    pub const fn resource(&self) -> SyncResource {
        self.resource
    }

    /// Returns the upstream stable identifier. Do not use it as a `UImate` ID.
    #[must_use]
    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    /// Returns the upstream revision marker, when provided.
    #[must_use]
    pub fn revision(&self) -> Option<&str> {
        self.revision.as_deref()
    }

    /// Returns normalized JSON payload text for persistence.
    #[must_use]
    pub fn payload_json(&self) -> &str {
        &self.payload_json
    }
}

/// A page returned by a connector.
#[derive(Clone, Debug)]
pub struct ConnectorPage {
    records: Vec<ConnectorRecord>,
    next_cursor: Option<SyncCursor>,
    has_more: bool,
}

impl ConnectorPage {
    /// Creates a bounded page. Empty pages may still carry a continuation cursor.
    ///
    /// # Errors
    /// Returns `InvalidPage` if the page exceeds the requested maximum.
    pub fn new(
        records: Vec<ConnectorRecord>,
        next_cursor: Option<SyncCursor>,
        has_more: bool,
        maximum_records: usize,
    ) -> Result<Self, ConnectorContractError> {
        if records.len() > maximum_records || (has_more && next_cursor.is_none()) {
            return Err(ConnectorContractError::InvalidPage);
        }
        let mut unique_ids = HashSet::with_capacity(records.len());
        if records
            .iter()
            .any(|record| !unique_ids.insert((record.resource(), record.external_id().to_owned())))
        {
            return Err(ConnectorContractError::InvalidPage);
        }
        Ok(Self {
            records,
            next_cursor,
            has_more,
        })
    }

    /// Returns normalized records in source order.
    #[must_use]
    pub fn records(&self) -> &[ConnectorRecord] {
        &self.records
    }

    /// Returns the continuation cursor, if any.
    #[must_use]
    pub const fn next_cursor(&self) -> Option<&SyncCursor> {
        self.next_cursor.as_ref()
    }

    /// Returns whether another page is available.
    #[must_use]
    pub const fn has_more(&self) -> bool {
        self.has_more
    }
}

/// Stable error categories used by retry and re-authentication policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectorError {
    /// The linked account needs fresh authentication.
    AuthenticationRequired,
    /// The provider asked the connector to slow down.
    RateLimited,
    /// The failure may succeed on retry.
    Transient,
    /// The provider rejected the request permanently.
    Permanent,
    /// The provider response violated the connector contract.
    MalformedResponse,
}

/// Invalid connector input or provider output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectorContractError {
    /// Account identifiers are malformed.
    InvalidAccount,
    /// Cursor is not a bounded JSON object.
    InvalidCursor,
    /// Record identifiers or payload are invalid.
    InvalidRecord,
    /// Page violates size or continuation invariants.
    InvalidPage,
}

impl fmt::Display for ConnectorContractError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidAccount => "connector account reference is invalid",
            Self::InvalidCursor => "connector cursor is invalid",
            Self::InvalidRecord => "connector record is invalid",
            Self::InvalidPage => "connector page is invalid",
        })
    }
}

impl std::error::Error for ConnectorContractError {}

/// Provider adapter contract. Implementations must not log credentials or raw payloads.
pub trait LmsConnector: Send + Sync {
    /// Returns the stable connector key registered by the server.
    fn key(&self) -> &'static str;

    /// Fetches one bounded page for a user-owned connector account.
    ///
    /// # Errors
    /// Returns a stable error category; never include raw provider responses or secrets.
    fn fetch_page<'a>(
        &'a self,
        account: &'a ConnectorAccount,
        resource: SyncResource,
        cursor: Option<&'a SyncCursor>,
        page_size: u16,
    ) -> impl Future<Output = Result<ConnectorPage, ConnectorError>> + Send + 'a;
}

fn valid_key(value: &str, maximum: usize) -> bool {
    let bytes = value.as_bytes();
    (2..=maximum).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::{
        ConnectorAccount, ConnectorContractError, ConnectorPage, ConnectorRecord, SyncCursor,
        SyncResource,
    };

    #[test]
    fn cursors_are_bounded_json_objects_and_redacted() {
        let cursor = SyncCursor::new(&json!({"offset": 25})).expect("valid cursor");
        assert!(format!("{cursor:?}").contains("[REDACTED]"));
        assert_eq!(
            SyncCursor::new(&json!([])).expect_err("array is not a cursor object"),
            ConnectorContractError::InvalidCursor
        );
    }

    #[test]
    fn connector_accounts_do_not_expose_upstream_identity_in_debug() {
        let account = ConnectorAccount::new(
            Uuid::new_v4(),
            "university-of-isfahan",
            "ui-lms",
            "student-account-reference",
        )
        .expect("valid account reference");
        assert!(!format!("{account:?}").contains("student-account-reference"));
    }

    #[test]
    fn connector_records_and_pages_enforce_contract_limits() {
        let record = ConnectorRecord::new(
            SyncResource::Assignments,
            "assignment-1",
            Some("revision-1".to_owned()),
            &json!({"title":"Synthetic assignment","due_at":null}),
        )
        .expect("valid synthetic record");
        let page = ConnectorPage::new(vec![record], None, false, 100).expect("valid final page");
        assert_eq!(page.records().len(), 1);
        assert!(page.next_cursor().is_none());
        assert_eq!(
            ConnectorPage::new(Vec::new(), None, true, 100)
                .expect_err("continuation requires cursor"),
            ConnectorContractError::InvalidPage
        );
    }
}
