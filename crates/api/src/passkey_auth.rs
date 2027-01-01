//! Public, account-enumeration-safe discoverable passkey sign-in routes.

#![forbid(unsafe_code)]

use std::{env, fmt, sync::Arc};

use axum::{
    Json, Router,
    extract::State,
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{ORIGIN, SET_COOKIE},
    },
    response::{IntoResponse, Response},
    routing::post,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use uimate_application::sessions::SessionTokenIssuer;
use uimate_infrastructure::{
    passkey_repository::PgPasskeyRepository, passkeys::PasskeyProvider,
    sessions::UuidSessionTokenIssuer,
};
use url::Url;
use utoipa::ToSchema;
use uuid::Uuid;

const SESSION_COOKIE_NAME: &str = "__Host-uimate_session";
const SESSION_LIFETIME_SECONDS: u64 = 30 * 24 * 60 * 60;
const MAX_AUTHENTICATOR_RESPONSE_BYTES: usize = 32 * 1024;

/// State for public discoverable passkey sign-in endpoints.
#[derive(Clone)]
pub struct PasskeyAuthState {
    repository: PgPasskeyRepository,
    provider: Option<Arc<PasskeyProvider>>,
    expected_origin: Option<String>,
}

impl PasskeyAuthState {
    /// Builds the passkey routes from optional deployment configuration.
    ///
    /// All WebAuthn variables must be supplied together. Leaving all three unset
    /// disables sign-in safely; partial or unsafe configuration fails startup.
    ///
    /// # Errors
    /// Returns an error for partial or invalid WebAuthn/origin configuration.
    pub fn from_env(
        pool: PgPool,
        app_origin: Option<&str>,
    ) -> Result<Self, PasskeyAuthConfigError> {
        let rp_id = env::var("WEBAUTHN_RP_ID").ok();
        let origin = env::var("WEBAUTHN_ORIGIN").ok();
        let rp_name = env::var("WEBAUTHN_RP_NAME").ok();

        let provider = match (rp_id, origin, rp_name) {
            (None, None, None) => None,
            (Some(rp_id), Some(origin), Some(rp_name)) => {
                let origin = Url::parse(&origin).map_err(|_| PasskeyAuthConfigError)?;
                Some(Arc::new(
                    PasskeyProvider::new(&rp_id, origin, &rp_name)
                        .map_err(|_| PasskeyAuthConfigError)?,
                ))
            }
            _ => return Err(PasskeyAuthConfigError),
        };

        let expected_origin = app_origin
            .map(|value| normalize_origin(value).ok_or(PasskeyAuthConfigError))
            .transpose()?;
        if let (Some(provider), Some(expected)) = (provider.as_deref(), expected_origin.as_deref())
        {
            if provider.origin().origin().ascii_serialization() != expected {
                return Err(PasskeyAuthConfigError);
            }
        }

        Ok(Self {
            repository: PgPasskeyRepository::new(pool),
            provider,
            expected_origin,
        })
    }
}

/// Opaque passkey route configuration error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasskeyAuthConfigError;

impl fmt::Display for PasskeyAuthConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("passkey authentication configuration is invalid")
    }
}
impl std::error::Error for PasskeyAuthConfigError {}

/// Request body for completing a discoverable passkey assertion.
#[derive(Debug, Deserialize, ToSchema)]
pub struct FinishAuthenticationRequest {
    /// Opaque server-side challenge identifier.
    pub challenge_id: String,
    /// Browser WebAuthn assertion response.
    pub response: Value,
}

/// Browser-safe options returned by the authentication start route.
#[derive(Debug, Serialize, ToSchema)]
pub struct AuthenticationStartResponse {
    /// Opaque challenge identifier required by the callback.
    pub challenge_id: String,
    /// Public WebAuthn request options; never includes server ceremony state.
    pub public_key: Value,
}

/// Generic public authentication failure.
#[derive(Debug, Serialize, ToSchema)]
pub struct PasskeyAuthErrorResponse {
    /// Stable, non-sensitive error code.
    pub error: &'static str,
}

fn failure(status: StatusCode, code: &'static str) -> Response {
    let mut response = (status, Json(PasskeyAuthErrorResponse { error: code })).into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

/// Builds public passkey routes. These routes do not require an existing session.
pub fn router(state: PasskeyAuthState) -> Router {
    Router::new()
        .route("/authentication/start", post(start_authentication))
        .route("/authentication/finish", post(finish_authentication))
        .layer(axum::extract::DefaultBodyLimit::max(
            MAX_AUTHENTICATOR_RESPONSE_BYTES,
        ))
        .with_state(state)
}

#[utoipa::path(
    post,
    path = "/api/v1/passkey/authentication/start",
    responses(
        (status = 200, description = "Public discoverable WebAuthn request options", body = AuthenticationStartResponse),
        (status = 403, description = "Origin rejected", body = PasskeyAuthErrorResponse),
        (status = 503, description = "Passkey authentication unavailable", body = PasskeyAuthErrorResponse)
    )
)]
pub async fn start_authentication(
    State(state): State<PasskeyAuthState>,
    headers: HeaderMap,
) -> Response {
    if !origin_is_allowed(&headers, state.expected_origin.as_deref()) {
        return failure(StatusCode::FORBIDDEN, "origin_rejected");
    }
    let Some(provider) = state.provider.as_deref() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "passkey_unavailable");
    };

    let expires_at = Utc::now() + Duration::minutes(5);
    match state
        .repository
        .start_discoverable_authentication(provider, expires_at)
        .await
    {
        Ok(grant) => {
            let body = AuthenticationStartResponse {
                challenge_id: grant.challenge_id().to_string(),
                public_key: grant.response().clone(),
            };
            let mut response = (StatusCode::OK, Json(body)).into_response();
            response.headers_mut().insert(
                axum::http::header::CACHE_CONTROL,
                HeaderValue::from_static("no-store"),
            );
            response
        }
        Err(_) => {
            tracing::error!("discoverable passkey challenge creation failed");
            failure(
                StatusCode::SERVICE_UNAVAILABLE,
                "authentication_unavailable",
            )
        }
    }
}

#[utoipa::path(
    post,
    path = "/api/v1/passkey/authentication/finish",
    request_body = FinishAuthenticationRequest,
    responses(
        (status = 204, description = "Passkey verified and session cookie issued"),
        (status = 401, description = "Authentication failed", body = PasskeyAuthErrorResponse),
        (status = 403, description = "Origin rejected", body = PasskeyAuthErrorResponse),
        (status = 503, description = "Passkey authentication unavailable", body = PasskeyAuthErrorResponse)
    )
)]
pub async fn finish_authentication(
    State(state): State<PasskeyAuthState>,
    headers: HeaderMap,
    Json(request): Json<FinishAuthenticationRequest>,
) -> Response {
    if !origin_is_allowed(&headers, state.expected_origin.as_deref()) {
        return failure(StatusCode::FORBIDDEN, "origin_rejected");
    }
    let Some(provider) = state.provider.as_deref() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "passkey_unavailable");
    };

    let Ok(challenge_id) = Uuid::parse_str(&request.challenge_id) else {
        return failure(StatusCode::UNAUTHORIZED, "authentication_failed");
    };
    let token = UuidSessionTokenIssuer.issue();
    let expires_at = Utc::now() + Duration::days(30);
    match state
        .repository
        .finish_discoverable_authentication(
            provider,
            challenge_id,
            &request.response,
            token.expose(),
            expires_at,
        )
        .await
    {
        Ok(_) => session_cookie_response(token.expose()),
        Err(_) => failure(StatusCode::UNAUTHORIZED, "authentication_failed"),
    }
}

fn origin_is_allowed(headers: &HeaderMap, expected_origin: Option<&str>) -> bool {
    let (Some(expected), Some(actual)) = (
        expected_origin,
        headers.get(ORIGIN).and_then(|value| value.to_str().ok()),
    ) else {
        return false;
    };
    actual == expected
}

fn normalize_origin(value: &str) -> Option<String> {
    let parsed = Url::parse(value).ok()?;
    let local_development = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (parsed.scheme() != "https" && !(parsed.scheme() == "http" && local_development))
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || (parsed.path() != "/" && !parsed.path().is_empty())
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

fn session_cookie_response(token: &str) -> Response {
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={token}; Path=/; Max-Age={SESSION_LIFETIME_SECONDS}; HttpOnly; Secure; SameSite=Lax"
    );
    let mut response = StatusCode::NO_CONTENT.into_response();
    let Ok(value) = HeaderValue::from_str(&cookie) else {
        return failure(StatusCode::INTERNAL_SERVER_ERROR, "response_failed");
    };
    response.headers_mut().insert(SET_COOKIE, value);
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue, header::ORIGIN};

    use super::{normalize_origin, origin_is_allowed};

    #[test]
    fn origin_check_is_exact_and_requires_configuration() {
        let mut headers = HeaderMap::new();
        headers.insert(ORIGIN, HeaderValue::from_static("https://uimate.example"));
        assert!(origin_is_allowed(&headers, Some("https://uimate.example")));
        assert!(!origin_is_allowed(
            &headers,
            Some("https://attacker.example")
        ));
        assert!(!origin_is_allowed(&headers, None));
    }

    #[test]
    fn origin_configuration_rejects_remote_http_and_paths() {
        assert_eq!(normalize_origin("http://uimate.example"), None);
        assert_eq!(normalize_origin("https://uimate.example/path"), None);
        assert_eq!(
            normalize_origin("http://localhost:5173").as_deref(),
            Some("http://localhost:5173")
        );
    }
}
