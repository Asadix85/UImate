//! Server-side WebAuthn passkey ceremonies.
//!
//! Ceremony state is serialised only so it can be stored in PostgreSQL. It must
//! never be returned to, or stored by, the browser. Cryptographic validation is
//! delegated to the audited webauthn-rs implementation.

#![forbid(unsafe_code)]

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;
use webauthn_rs::prelude::{
    CredentialID, DiscoverableAuthentication, Passkey, PasskeyAuthentication, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, Webauthn, WebauthnBuilder,
};

/// Opaque failure returned by the passkey provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasskeyProviderError {
    /// The relying-party configuration is invalid or unsafe.
    InvalidConfiguration,
    /// The WebAuthn library rejected a ceremony or credential.
    CeremonyRejected,
    /// Server-side ceremony state or credential data could not be encoded.
    Serialization,
    /// The ceremony response did not contain a valid challenge.
    InvalidChallenge,
    /// The returned credential did not match the authentication result.
    CredentialMismatch,
}

impl std::fmt::Display for PasskeyProviderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidConfiguration => "passkey relying-party configuration is invalid",
            Self::CeremonyRejected => "passkey ceremony was rejected",
            Self::Serialization => "passkey server state could not be processed",
            Self::InvalidChallenge => "passkey challenge is invalid",
            Self::CredentialMismatch => "passkey credential does not match the response",
        })
    }
}
impl std::error::Error for PasskeyProviderError {}

/// A challenge response for the browser and its paired server-only state.
pub struct PasskeyCeremonyStart {
    response: Value,
    challenge_hash: Vec<u8>,
    state_payload: Value,
}

impl PasskeyCeremonyStart {
    /// Returns the JSON challenge response intended for the browser.
    #[must_use]
    pub const fn response(&self) -> &Value {
        &self.response
    }

    /// Returns the SHA-256 digest used to locate the challenge in PostgreSQL.
    #[must_use]
    pub fn challenge_hash(&self) -> &[u8] {
        &self.challenge_hash
    }

    /// Returns the paired state payload for server-side persistence only.
    #[must_use]
    pub(crate) const fn state_payload(&self) -> &Value {
        &self.state_payload
    }
}

impl std::fmt::Debug for PasskeyCeremonyStart {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PasskeyCeremonyStart")
            .field("response", &"[CLIENT CHALLENGE]")
            .field("challenge_hash", &"[REDACTED]")
            .field("state_payload", &"[SERVER STATE REDACTED]")
            .finish()
    }
}

/// A canonical projection of a verified passkey for PostgreSQL storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyCredentialRecord {
    /// Credential identifier bytes.
    pub credential_id: Vec<u8>,
    /// Current authenticator counter.
    pub sign_count: i64,
    /// Transport hints reported by the authenticator.
    pub transports: Vec<String>,
    /// Whether the credential is backup eligible.
    pub backup_eligible: bool,
    /// Whether the credential is currently backed up.
    pub backup_state: bool,
    /// Complete webauthn-rs credential payload; this is the verification source of truth.
    pub credential_data: Value,
}

/// Validated WebAuthn relying-party service.
pub struct PasskeyProvider {
    webauthn: Webauthn,
    rp_id: String,
    origin: Url,
}

impl PasskeyProvider {
    /// Returns the configured relying-party identifier.
    #[must_use]
    pub fn rp_id(&self) -> &str {
        &self.rp_id
    }

    /// Returns the configured WebAuthn origin.
    #[must_use]
    pub fn origin(&self) -> &Url {
        &self.origin
    }

    /// Builds a WebAuthn verifier from fixed server configuration.
    ///
    /// Production origins must use HTTPS. HTTP is accepted only for localhost
    /// development. RP ID and origin consistency is checked by webauthn-rs.
    ///
    /// # Errors
    /// Returns `InvalidConfiguration` for an unsafe origin or invalid RP settings.
    pub fn new(rp_id: &str, origin: Url, rp_name: &str) -> Result<Self, PasskeyProviderError> {
        let local_development =
            matches!(origin.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if (origin.scheme() != "https" && !(origin.scheme() == "http" && local_development))
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.query().is_some()
            || origin.fragment().is_some()
            || (origin.path() != "/" && !origin.path().is_empty())
            || rp_id.is_empty()
            || rp_name.is_empty()
            || rp_name.chars().count() > 120
        {
            return Err(PasskeyProviderError::InvalidConfiguration);
        }

        let webauthn = WebauthnBuilder::new(rp_id, &origin)
            .map_err(|_| PasskeyProviderError::InvalidConfiguration)?
            .rp_name(rp_name)
            .build()
            .map_err(|_| PasskeyProviderError::InvalidConfiguration)?;

        Ok(Self {
            webauthn,
            rp_id: rp_id.to_owned(),
            origin,
        })
    }

    /// Starts passkey registration for an already authenticated user.
    ///
    /// The user ID must come from the authenticated session, never the request body.
    ///
    /// # Errors
    /// Returns an error if WebAuthn cannot create the ceremony or state.
    pub fn start_registration(
        &self,
        user_id: Uuid,
        user_name: &str,
        display_name: &str,
        exclude_credentials: Option<Vec<CredentialID>>,
    ) -> Result<PasskeyCeremonyStart, PasskeyProviderError> {
        let (response, state) = self
            .webauthn
            .start_passkey_registration(user_id, user_name, display_name, exclude_credentials)
            .map_err(|_| PasskeyProviderError::CeremonyRejected)?;
        let response =
            serde_json::to_value(response).map_err(|_| PasskeyProviderError::Serialization)?;
        let state_payload =
            serde_json::to_value(state).map_err(|_| PasskeyProviderError::Serialization)?;
        let challenge_hash = challenge_hash_from_response(&response)?;
        Ok(PasskeyCeremonyStart {
            response,
            challenge_hash,
            state_payload,
        })
    }

    /// Verifies and completes a registration using server-side state.
    ///
    /// # Errors
    /// Returns an error if the state or browser response is invalid.
    pub fn finish_registration(
        &self,
        state_payload: &Value,
        response: &Value,
    ) -> Result<Passkey, PasskeyProviderError> {
        let state: PasskeyRegistration = serde_json::from_value(state_payload.clone())
            .map_err(|_| PasskeyProviderError::Serialization)?;
        let response: RegisterPublicKeyCredential = serde_json::from_value(response.clone())
            .map_err(|_| PasskeyProviderError::Serialization)?;
        self.webauthn
            .finish_passkey_registration(&response, &state)
            .map_err(|_| PasskeyProviderError::CeremonyRejected)
    }

    /// Starts authentication for the supplied account's active passkeys.
    ///
    /// # Errors
    /// Returns an error when no usable credentials exist or the ceremony cannot start.
    pub fn start_authentication(
        &self,
        credentials: &[Passkey],
    ) -> Result<PasskeyCeremonyStart, PasskeyProviderError> {
        if credentials.is_empty() {
            return Err(PasskeyProviderError::CeremonyRejected);
        }
        let (response, state) = self
            .webauthn
            .start_passkey_authentication(credentials)
            .map_err(|_| PasskeyProviderError::CeremonyRejected)?;
        let response =
            serde_json::to_value(response).map_err(|_| PasskeyProviderError::Serialization)?;
        let state_payload =
            serde_json::to_value(state).map_err(|_| PasskeyProviderError::Serialization)?;
        let challenge_hash = challenge_hash_from_response(&response)?;
        Ok(PasskeyCeremonyStart {
            response,
            challenge_hash,
            state_payload,
        })
    }

    /// Verifies an authentication response and updates the credential counter/state.
    ///
    /// # Errors
    /// Returns an error if the server state, response, or credential binding is invalid.
    pub fn finish_authentication(
        &self,
        state_payload: &Value,
        response: &Value,
        credentials: &mut [Passkey],
    ) -> Result<Vec<u8>, PasskeyProviderError> {
        let state: PasskeyAuthentication = serde_json::from_value(state_payload.clone())
            .map_err(|_| PasskeyProviderError::Serialization)?;
        let response: PublicKeyCredential = serde_json::from_value(response.clone())
            .map_err(|_| PasskeyProviderError::Serialization)?;
        let result = self
            .webauthn
            .finish_passkey_authentication(&response, &state)
            .map_err(|_| PasskeyProviderError::CeremonyRejected)?;

        let mut matched_credential_id = None;
        for credential in credentials {
            if credential.update_credential(&result).is_some() {
                if matched_credential_id.is_some() {
                    return Err(PasskeyProviderError::CredentialMismatch);
                }
                matched_credential_id = Some(credential.cred_id().clone());
            }
        }
        matched_credential_id.ok_or(PasskeyProviderError::CredentialMismatch)
    }

    /// Starts a usernameless discoverable-credential authentication ceremony.
    ///
    /// The paired state is server-only and must be persisted until the callback.
    ///
    /// # Errors
    /// Returns an error if WebAuthn cannot create or serialize the ceremony.
    pub fn start_discoverable_authentication(
        &self,
    ) -> Result<PasskeyCeremonyStart, PasskeyProviderError> {
        let (response, state) = self
            .webauthn
            .start_discoverable_authentication()
            .map_err(|_| PasskeyProviderError::CeremonyRejected)?;
        let response =
            serde_json::to_value(response).map_err(|_| PasskeyProviderError::Serialization)?;
        let state_payload =
            serde_json::to_value(state).map_err(|_| PasskeyProviderError::Serialization)?;
        let challenge_hash = challenge_hash_from_response(&response)?;
        Ok(PasskeyCeremonyStart {
            response,
            challenge_hash,
            state_payload,
        })
    }

    /// Identifies the account and credential named by a discoverable assertion.
    ///
    /// These values are untrusted hints until signature verification succeeds.
    ///
    /// # Errors
    /// Returns an error when the response is malformed or lacks a valid user handle.
    pub fn identify_discoverable_authentication(
        &self,
        response: &Value,
    ) -> Result<(Uuid, Vec<u8>), PasskeyProviderError> {
        let response: PublicKeyCredential = serde_json::from_value(response.clone())
            .map_err(|_| PasskeyProviderError::Serialization)?;
        let (user_id, credential_id) = self
            .webauthn
            .identify_discoverable_authentication(&response)
            .map_err(|_| PasskeyProviderError::CeremonyRejected)?;
        Ok((user_id, credential_id.to_vec()))
    }

    /// Verifies a discoverable assertion against its one matching stored credential.
    ///
    /// The returned credential contains the updated authenticator counter and state.
    ///
    /// # Errors
    /// Returns an error if the state, assertion, user verification or credential is invalid.
    pub fn finish_discoverable_authentication(
        &self,
        state_payload: &Value,
        response: &Value,
        credential: &Passkey,
    ) -> Result<Passkey, PasskeyProviderError> {
        let state: DiscoverableAuthentication = serde_json::from_value(state_payload.clone())
            .map_err(|_| PasskeyProviderError::Serialization)?;
        let response: PublicKeyCredential = serde_json::from_value(response.clone())
            .map_err(|_| PasskeyProviderError::Serialization)?;
        let result = self
            .webauthn
            .finish_discoverable_authentication_v2(&response, state, credential)
            .map_err(|_| PasskeyProviderError::CeremonyRejected)?;
        let mut updated = credential.clone();
        if updated.update_credential(&result).is_none() {
            return Err(PasskeyProviderError::CredentialMismatch);
        }
        Ok(updated)
    }

    /// Converts a verified credential into its canonical database representation.
    ///
    /// # Errors
    /// Returns an error if the credential cannot be serialised.
    pub fn credential_record(
        credential: &Passkey,
    ) -> Result<PasskeyCredentialRecord, PasskeyProviderError> {
        let credential_data =
            serde_json::to_value(credential).map_err(|_| PasskeyProviderError::Serialization)?;
        let inner = credential_data
            .get("cred")
            .ok_or(PasskeyProviderError::Serialization)?;
        let sign_count = inner
            .get("counter")
            .and_then(Value::as_u64)
            .and_then(|value| i64::try_from(value).ok())
            .ok_or(PasskeyProviderError::Serialization)?;
        let transports = inner
            .get("transports")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let backup_eligible = inner
            .get("backup_eligible")
            .and_then(Value::as_bool)
            .ok_or(PasskeyProviderError::Serialization)?;
        let backup_state = inner
            .get("backup_state")
            .and_then(Value::as_bool)
            .ok_or(PasskeyProviderError::Serialization)?;

        Ok(PasskeyCredentialRecord {
            credential_id: credential.cred_id().clone(),
            sign_count,
            transports,
            backup_eligible,
            backup_state,
            credential_data,
        })
    }

    /// Reconstructs a passkey from its persisted server-side JSON payload.
    ///
    /// # Errors
    /// Returns an error if the stored payload is malformed.
    pub fn credential_from_record(value: Value) -> Result<Passkey, PasskeyProviderError> {
        serde_json::from_value(value).map_err(|_| PasskeyProviderError::Serialization)
    }
}

fn challenge_hash_from_response(response: &Value) -> Result<Vec<u8>, PasskeyProviderError> {
    let challenge = response
        .pointer("/publicKey/challenge")
        .and_then(Value::as_str)
        .ok_or(PasskeyProviderError::InvalidChallenge)?;
    let challenge = URL_SAFE_NO_PAD
        .decode(challenge)
        .map_err(|_| PasskeyProviderError::InvalidChallenge)?;
    Ok(Sha256::digest(challenge).to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> PasskeyProvider {
        PasskeyProvider::new(
            "example.com",
            Url::parse("https://example.com").expect("valid URL"),
            "UImate",
        )
        .expect("valid WebAuthn provider")
    }

    #[test]
    fn rejects_insecure_non_local_origin() {
        assert_eq!(
            PasskeyProvider::new(
                "example.com",
                Url::parse("http://example.com").expect("valid URL"),
                "UImate",
            )
            .err(),
            Some(PasskeyProviderError::InvalidConfiguration)
        );
    }

    #[test]
    fn rejects_origin_outside_relying_party_domain() {
        assert_eq!(
            PasskeyProvider::new(
                "example.com",
                Url::parse("https://attacker.invalid").expect("valid URL"),
                "UImate",
            )
            .err(),
            Some(PasskeyProviderError::InvalidConfiguration)
        );
    }

    #[test]
    fn registration_state_is_serialisable_but_not_part_of_client_response() {
        let start = provider()
            .start_registration(Uuid::new_v4(), "student-123", "Student", None)
            .expect("registration ceremony");
        assert_eq!(start.challenge_hash().len(), 32);
        assert!(start.response().pointer("/publicKey/challenge").is_some());
        assert!(start.state_payload().is_object());

        let state: PasskeyRegistration =
            serde_json::from_value(start.state_payload().clone()).expect("stored state roundtrip");
        let stored_again = serde_json::to_value(state).expect("state serialization");
        assert!(stored_again.is_object());
        assert_ne!(start.response(), &stored_again);
    }

    #[test]
    fn discoverable_authentication_state_is_serialized_server_side() {
        let start = provider()
            .start_discoverable_authentication()
            .expect("discoverable ceremony");
        assert_eq!(start.challenge_hash().len(), 32);
        assert!(start.response().pointer("/publicKey/challenge").is_some());
        assert!(start.state_payload().is_object());
        assert_ne!(start.response(), start.state_payload());
    }

    #[test]
    fn rejects_empty_authentication_credential_set() {
        assert_eq!(
            provider().start_authentication(&[]).err(),
            Some(PasskeyProviderError::CeremonyRejected)
        );
    }
}
