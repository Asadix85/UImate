//! Server-side verification of Telegram Mini App initData.
//!
//! Never trust initData fields before this verifier succeeds. The bot token is
//! kept private and its Debug representation is redacted.

use std::{
    collections::BTreeMap,
    fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::Sha256;

/// A verified Telegram user identity. Profile fields are intentionally omitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TelegramIdentity {
    user_id: u64,
    auth_date: SystemTime,
}

impl TelegramIdentity {
    /// Telegram's stable numeric user identifier.
    #[must_use]
    pub const fn user_id(self) -> u64 {
        self.user_id
    }

    /// The timestamp Telegram signed into initData.
    #[must_use]
    pub const fn auth_date(self) -> SystemTime {
        self.auth_date
    }
}

/// Verification policy for signed Telegram Mini App initData.
#[derive(Debug, Clone, Copy)]
pub struct TelegramInitDataPolicy {
    max_age: Duration,
    max_future_skew: Duration,
}

impl TelegramInitDataPolicy {
    /// Creates a policy with bounded age and clock-skew allowances.
    ///
    /// # Errors
    /// Returns an error when `max_age` is zero or future skew exceeds one minute.
    pub fn new(
        max_age: Duration,
        max_future_skew: Duration,
    ) -> Result<Self, TelegramInitDataError> {
        if max_age.is_zero() || max_future_skew > Duration::from_secs(60) {
            return Err(TelegramInitDataError::InvalidPolicy);
        }
        Ok(Self {
            max_age,
            max_future_skew,
        })
    }
}

/// Verifies Telegram's documented HMAC-SHA-256 initData signature.
pub struct TelegramInitDataVerifier {
    bot_token: String,
    policy: TelegramInitDataPolicy,
}

impl fmt::Debug for TelegramInitDataVerifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TelegramInitDataVerifier")
            .field("bot_token", &"[REDACTED]")
            .field("policy", &self.policy)
            .finish()
    }
}

impl TelegramInitDataVerifier {
    /// Creates a verifier. The bot token must come from server-side secret storage.
    ///
    /// # Errors
    /// Returns an error when the token is empty.
    pub fn new(
        bot_token: impl Into<String>,
        policy: TelegramInitDataPolicy,
    ) -> Result<Self, TelegramInitDataError> {
        let bot_token = bot_token.into();
        if bot_token.trim().is_empty() {
            return Err(TelegramInitDataError::InvalidConfiguration);
        }
        Ok(Self { bot_token, policy })
    }

    /// Verifies a URL-encoded initData query against a supplied clock instant.
    ///
    /// The caller should pass the raw `Telegram.WebApp.initData` string, not
    /// `initDataUnsafe`. Duplicate parameters, malformed hashes, stale/future
    /// timestamps, malformed user objects and invalid signatures are rejected.
    ///
    /// # Errors
    /// Returns a generic verification error without exposing token or signature material.
    pub fn verify(
        &self,
        raw_init_data: &str,
        now: SystemTime,
    ) -> Result<TelegramIdentity, TelegramInitDataError> {
        if raw_init_data.is_empty() || raw_init_data.len() > 16_384 {
            return Err(TelegramInitDataError::InvalidPayload);
        }

        let mut fields = BTreeMap::<String, String>::new();
        for (key, value) in form_urlencoded::parse(raw_init_data.as_bytes()) {
            if key.is_empty()
                || fields
                    .insert(key.into_owned(), value.into_owned())
                    .is_some()
            {
                return Err(TelegramInitDataError::InvalidPayload);
            }
        }

        let supplied_hash = fields
            .remove("hash")
            .ok_or(TelegramInitDataError::InvalidPayload)?;
        let expected_hash =
            decode_hex_digest(&supplied_hash).ok_or(TelegramInitDataError::InvalidPayload)?;

        let data_check_string = fields
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("\n");

        let mut secret_mac = Hmac::<Sha256>::new_from_slice(b"WebAppData")
            .map_err(|_| TelegramInitDataError::InvalidConfiguration)?;
        secret_mac.update(self.bot_token.as_bytes());
        let secret_key = secret_mac.finalize().into_bytes();

        let mut signature_mac = Hmac::<Sha256>::new_from_slice(&secret_key)
            .map_err(|_| TelegramInitDataError::InvalidConfiguration)?;
        signature_mac.update(data_check_string.as_bytes());
        signature_mac
            .verify_slice(&expected_hash)
            .map_err(|_| TelegramInitDataError::InvalidSignature)?;

        // Interpret identity and freshness claims only after authenticating the
        // complete query string, avoiding useful error distinctions for forged data.
        let auth_date_raw = fields
            .get("auth_date")
            .ok_or(TelegramInitDataError::InvalidPayload)?;
        let auth_timestamp = auth_date_raw
            .parse::<u64>()
            .map_err(|_| TelegramInitDataError::InvalidPayload)?;
        let auth_date = UNIX_EPOCH
            .checked_add(Duration::from_secs(auth_timestamp))
            .ok_or(TelegramInitDataError::InvalidPayload)?;

        match now.duration_since(auth_date) {
            Ok(age) if age <= self.policy.max_age => {}
            Ok(_) => return Err(TelegramInitDataError::Expired),
            Err(error) if error.duration() <= self.policy.max_future_skew => {}
            Err(_) => return Err(TelegramInitDataError::FutureTimestamp),
        }

        let user_json = fields
            .get("user")
            .ok_or(TelegramInitDataError::InvalidPayload)?;
        let user: TelegramUser =
            serde_json::from_str(user_json).map_err(|_| TelegramInitDataError::InvalidPayload)?;
        if user.id == 0 {
            return Err(TelegramInitDataError::InvalidPayload);
        }

        Ok(TelegramIdentity {
            user_id: user.id,
            auth_date,
        })
    }
}

#[derive(Deserialize)]
struct TelegramUser {
    id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Errors that can occur while validating Telegram Mini App `initData`.
pub enum TelegramInitDataError {
    /// Server-side bot token or verifier setup is invalid.
    InvalidConfiguration,
    /// The configured timestamp policy is invalid.
    InvalidPolicy,
    /// The signed query string is malformed or incomplete.
    InvalidPayload,
    /// The supplied HMAC does not match the signed query data.
    InvalidSignature,
    /// The signed authentication timestamp is older than policy allows.
    Expired,
    /// The signed authentication timestamp is too far in the future.
    FutureTimestamp,
}

impl fmt::Display for TelegramInitDataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidConfiguration => "Telegram initData verifier configuration is invalid",
            Self::InvalidPolicy => "Telegram initData verification policy is invalid",
            Self::InvalidPayload => "Telegram initData payload is invalid",
            Self::InvalidSignature => "Telegram initData signature is invalid",
            Self::Expired => "Telegram initData has expired",
            Self::FutureTimestamp => "Telegram initData timestamp is in the future",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for TelegramInitDataError {}

fn decode_hex_digest(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 {
        return None;
    }
    let mut output = [0_u8; 32];
    for (index, [high, low]) in value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .enumerate()
    {
        let high = hex_nibble(high)?;
        let low = hex_nibble(low)?;
        output[index] = (high << 4) | low;
    }
    Some(output)
}

fn hex_nibble(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    const BOT_TOKEN: &str = "123456789:TEST_ONLY_NOT_A_REAL_TOKEN";

    fn verifier() -> TelegramInitDataVerifier {
        TelegramInitDataVerifier::new(
            BOT_TOKEN,
            TelegramInitDataPolicy::new(Duration::from_secs(300), Duration::from_secs(10))
                .expect("valid policy"),
        )
        .expect("valid verifier")
    }

    fn signed_payload(auth_timestamp: u64) -> String {
        let mut fields = BTreeMap::from([
            ("auth_date", auth_timestamp.to_string()),
            ("query_id", "AAEAAAE".to_owned()),
            ("user", r#"{"id":987654321,"first_name":"Test"}"#.to_owned()),
        ]);
        let check = fields
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut secret_mac = Hmac::<Sha256>::new_from_slice(b"WebAppData").unwrap();
        secret_mac.update(BOT_TOKEN.as_bytes());
        let secret = secret_mac.finalize().into_bytes();
        let mut signature_mac = Hmac::<Sha256>::new_from_slice(&secret).unwrap();
        signature_mac.update(check.as_bytes());
        let hash = signature_mac.finalize().into_bytes();
        let mut hash_hex = String::with_capacity(64);
        for byte in hash {
            use std::fmt::Write as _;
            write!(&mut hash_hex, "{byte:02x}").expect("writing to a String cannot fail");
        }
        fields.insert("hash", hash_hex);
        form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish()
    }

    fn fixed_now() -> SystemTime {
        UNIX_EPOCH + Duration::from_hours(500_000)
    }

    #[test]
    fn accepts_valid_fresh_payload_and_returns_only_stable_identity() {
        let now = fixed_now();
        let payload = signed_payload(1_800_000_000);
        let identity = verifier().verify(&payload, now).expect("valid signature");
        assert_eq!(identity.user_id(), 987_654_321);
        assert_eq!(identity.auth_date(), now);
    }

    #[test]
    fn rejects_tampered_payload() {
        let now = fixed_now();
        let payload =
            signed_payload(1_800_000_000).replace("query_id=AAEAAAE", "query_id=attacker");
        assert_eq!(
            verifier().verify(&payload, now),
            Err(TelegramInitDataError::InvalidSignature)
        );
    }

    #[test]
    fn rejects_expired_payload() {
        let now = fixed_now();
        let payload = signed_payload(1_799_999_000);
        assert_eq!(
            verifier().verify(&payload, now),
            Err(TelegramInitDataError::Expired)
        );
    }

    #[test]
    fn rejects_duplicate_parameters() {
        let now = fixed_now();
        let payload = format!("{}&auth_date=1800000000", signed_payload(1_800_000_000));
        assert_eq!(
            verifier().verify(&payload, now),
            Err(TelegramInitDataError::InvalidPayload)
        );
    }

    #[test]
    fn rejects_future_timestamp_outside_clock_skew() {
        let now = fixed_now();
        let payload = signed_payload(1_800_000_100);
        assert_eq!(
            verifier().verify(&payload, now),
            Err(TelegramInitDataError::FutureTimestamp)
        );
    }

    #[test]
    fn rejects_malformed_hash_and_oversized_payload() {
        let now = fixed_now();
        let malformed = signed_payload(1_800_000_000).replace(
            signed_payload(1_800_000_000)
                .split("hash=")
                .nth(1)
                .expect("signed hash"),
            "not-a-digest",
        );
        assert_eq!(
            verifier().verify(&malformed, now),
            Err(TelegramInitDataError::InvalidPayload)
        );
        assert_eq!(
            verifier().verify(&"x".repeat(16_385), now),
            Err(TelegramInitDataError::InvalidPayload)
        );
    }

    #[test]
    fn rejects_invalid_policy_and_empty_bot_token() {
        assert_eq!(
            TelegramInitDataPolicy::new(Duration::ZERO, Duration::ZERO).err(),
            Some(TelegramInitDataError::InvalidPolicy)
        );
        assert_eq!(
            TelegramInitDataPolicy::new(Duration::from_secs(60), Duration::from_secs(61)).err(),
            Some(TelegramInitDataError::InvalidPolicy)
        );
        assert_eq!(
            TelegramInitDataVerifier::new(
                "   ",
                TelegramInitDataPolicy::new(Duration::from_secs(60), Duration::ZERO)
                    .expect("valid policy"),
            )
            .err(),
            Some(TelegramInitDataError::InvalidConfiguration)
        );
    }

    #[test]
    fn debug_output_never_contains_bot_token() {
        assert!(!format!("{:?}", verifier()).contains(BOT_TOKEN));
    }
}
