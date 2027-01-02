//! Public institutional OIDC sign-in endpoints.

#![forbid(unsafe_code)]

use std::{env, fmt};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{COOKIE, ORIGIN, SET_COOKIE},
    },
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use chrono::{Duration, Utc};
use serde::Deserialize;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uimate_application::{
    account_links::CompleteLinkOutcome,
    sessions::{SessionRepository, SessionTokenIssuer},
};
use uimate_domain::UserId;
use uimate_infrastructure::{
    account_links::PgAccountLinkRepository,
    oidc::{InstitutionalOidcProvider, OidcExpectedEndpoints},
    oidc_config::{InstitutionSsoConfig, PgInstitutionSsoConfigRepository},
    oidc_transactions::PgOidcTransactionRepository,
    sessions::{PgSessionRepository, UuidSessionTokenIssuer},
};
use url::Url;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

const SESSION_COOKIE_NAME: &str = "__Host-uimate_session";
const SESSION_LIFETIME_SECONDS: u64 = 30 * 24 * 60 * 60;

/// State for public institutional OIDC sign-in.
#[derive(Clone)]
pub struct OidcAuthState {
    pool: PgPool,
    callback_url: Option<String>,
    protocol_key: Option<[u8; 32]>,
    expected_origin: Option<String>,
}

impl OidcAuthState {
    /// Loads callback URL and transaction encryption key from deployment secrets.
    ///
    /// OIDC remains disabled when both variables are absent. Supplying only one,
    /// or supplying invalid values, fails startup rather than silently weakening
    /// the transaction protection.
    ///
    /// # Errors
    /// Returns an error for partial or malformed OIDC runtime configuration.
    pub fn from_env(pool: PgPool, app_origin: Option<&str>) -> Result<Self, OidcAuthConfigError> {
        let callback_url = env::var("UIMATE_OIDC_CALLBACK_URL").ok();
        let protocol_key = env::var("UIMATE_OIDC_PROTOCOL_KEY_HEX").ok();
        let (callback_url, protocol_key) = match (callback_url, protocol_key) {
            (None, None) => (None, None),
            (Some(callback), Some(key)) => {
                let callback = normalize_callback_url(&callback).ok_or(OidcAuthConfigError)?;
                let key = decode_protocol_key(&key).ok_or(OidcAuthConfigError)?;
                (Some(callback), Some(key))
            }
            _ => return Err(OidcAuthConfigError),
        };
        let expected_origin = app_origin
            .map(|origin| normalize_origin(origin).ok_or(OidcAuthConfigError))
            .transpose()?;
        if callback_url.is_some() && expected_origin.is_none() {
            return Err(OidcAuthConfigError);
        }
        Ok(Self {
            pool,
            callback_url,
            protocol_key,
            expected_origin,
        })
    }

    fn repositories(
        &self,
    ) -> Result<
        (
            PgInstitutionSsoConfigRepository,
            PgOidcTransactionRepository,
        ),
        OidcAuthConfigError,
    > {
        let key = self.protocol_key.ok_or(OidcAuthConfigError)?;
        Ok((
            PgInstitutionSsoConfigRepository::new(self.pool.clone()),
            PgOidcTransactionRepository::new(self.pool.clone(), &key)
                .map_err(|_| OidcAuthConfigError)?,
        ))
    }
}

/// Opaque OIDC runtime configuration error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OidcAuthConfigError;

impl fmt::Display for OidcAuthConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("institutional OIDC runtime configuration is invalid")
    }
}
impl std::error::Error for OidcAuthConfigError {}

/// OAuth callback query parameters.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OidcCallbackQuery {
    /// Authorization code returned by the institution.
    pub code: Option<String>,
    /// One-time state generated before redirecting to the institution.
    pub state: Option<String>,
    /// Provider error code; never echoed to the browser.
    pub error: Option<String>,
}

/// Authorization URL returned when linking an institution account.
#[derive(Debug, Serialize, ToSchema)]
pub struct OidcLinkStartResponse {
    /// Provider authorization URL; the browser should navigate to this URL.
    pub authorization_url: String,
}

/// Generic OIDC failure response.
#[derive(Debug, Serialize, ToSchema)]
pub struct OidcAuthErrorResponse {
    /// Stable non-sensitive error code.
    pub error: &'static str,
}

fn failure(status: StatusCode, code: &'static str) -> Response {
    let mut response = (status, Json(OidcAuthErrorResponse { error: code })).into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

/// Public OIDC routes. A successful callback issues a session only for an
/// already-linked, active external identity; this route never auto-provisions.
pub fn router(state: OidcAuthState) -> Router {
    Router::new()
        .route("/{institution_slug}/start", get(start_sign_in))
        .route("/{institution_slug}/link/start", post(start_link))
        .route("/callback", get(callback))
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/api/v1/oidc/{institution_slug}/start",
    params(("institution_slug" = String, Path, description = "Institution slug")),
    responses(
        (status = 307, description = "Redirect to the configured institution identity provider"),
        (status = 404, description = "Institution SSO is not enabled", body = OidcAuthErrorResponse),
        (status = 503, description = "OIDC sign-in is unavailable", body = OidcAuthErrorResponse)
    )
)]
pub async fn start_sign_in(
    State(state): State<OidcAuthState>,
    Path(institution_slug): Path<String>,
) -> Response {
    let Some(callback_url) = state.callback_url.as_deref() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Ok((configs, transactions)) = state.repositories() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let config = match configs.by_institution_slug(&institution_slug).await {
        Ok(Some(config)) => config,
        Ok(None) => return failure(StatusCode::NOT_FOUND, "institution_sso_unavailable"),
        Err(_) => return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable"),
    };
    let Ok(provider) = build_provider(&config, callback_url).await else {
        tracing::error!(sso_config_id = %config.id, "institution OIDC provider configuration rejected");
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Ok(start) = provider.start_authorization() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    if transactions
        .create(
            config.id,
            None,
            &start,
            callback_url,
            Utc::now() + Duration::minutes(5),
        )
        .await
        .is_err()
    {
        tracing::error!(sso_config_id = %config.id, "OIDC transaction creation failed");
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    }

    let mut response = Redirect::temporary(start.authorization_url.as_str()).into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

#[utoipa::path(
    post,
    path = "/api/v1/oidc/{institution_slug}/link/start",
    params(("institution_slug" = String, Path, description = "Institution slug")),
    responses(
        (status = 200, description = "Authorization URL for linking the current account", body = OidcLinkStartResponse),
        (status = 401, description = "A valid current session is required", body = OidcAuthErrorResponse),
        (status = 403, description = "Request origin rejected", body = OidcAuthErrorResponse),
        (status = 404, description = "Institution SSO is not enabled", body = OidcAuthErrorResponse),
        (status = 503, description = "OIDC linking is unavailable", body = OidcAuthErrorResponse)
    )
)]
pub async fn start_link(
    State(state): State<OidcAuthState>,
    Path(institution_slug): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !origin_is_allowed(&headers, state.expected_origin.as_deref()) {
        return failure(StatusCode::FORBIDDEN, "origin_rejected");
    }
    let Some(callback_url) = state.callback_url.as_deref() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Some(token) = read_session_cookie(&headers) else {
        return failure(StatusCode::UNAUTHORIZED, "unauthenticated");
    };
    let sessions = PgSessionRepository::new(state.pool.clone());
    let Ok(Some(principal)) = sessions.resolve_session(&token).await else {
        return failure(StatusCode::UNAUTHORIZED, "unauthenticated");
    };
    if !is_recent_authentication(principal.authenticated_at()) {
        return failure(StatusCode::FORBIDDEN, "reauthentication_required");
    }
    let Ok((configs, transactions)) = state.repositories() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let config = match configs.by_institution_slug(&institution_slug).await {
        Ok(Some(config)) => config,
        Ok(None) => return failure(StatusCode::NOT_FOUND, "institution_sso_unavailable"),
        Err(_) => return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable"),
    };
    let Ok(provider) = build_provider(&config, callback_url).await else {
        tracing::error!(sso_config_id = %config.id, "institution OIDC link configuration rejected");
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Ok(start) = provider.start_authorization() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    if transactions
        .create(
            config.id,
            Some(principal.user_id().as_uuid()),
            &start,
            callback_url,
            Utc::now() + Duration::minutes(5),
        )
        .await
        .is_err()
    {
        tracing::error!(sso_config_id = %config.id, "OIDC link transaction creation failed");
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    }

    let mut response = (
        StatusCode::OK,
        Json(OidcLinkStartResponse {
            authorization_url: start.authorization_url.to_string(),
        }),
    )
        .into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

#[utoipa::path(
    get,
    path = "/api/v1/oidc/callback",
    params(OidcCallbackQuery),
    responses(
        (status = 204, description = "OIDC identity verified and session cookie issued"),
        (status = 401, description = "OIDC callback rejected", body = OidcAuthErrorResponse),
        (status = 403, description = "Verified identity is not linked to a UImate account", body = OidcAuthErrorResponse),
        (status = 503, description = "OIDC sign-in is unavailable", body = OidcAuthErrorResponse)
    )
)]
// Keep state consumption, provider verification, optional account linking and session
// issuance in one auditable callback flow; each branch is security-sensitive.
#[allow(clippy::too_many_lines)]
pub async fn callback(
    State(state): State<OidcAuthState>,
    Query(query): Query<OidcCallbackQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(callback_url) = state.callback_url.as_deref() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Ok((configs, transactions)) = state.repositories() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Some(state_value) = query.state.as_deref() else {
        return failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected");
    };
    if state_value.len() < 16 || state_value.len() > 256 {
        return failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected");
    }

    let Ok(Some(grant)) = transactions.consume(state_value, callback_url).await else {
        return failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected");
    };
    if query.error.is_some() {
        return failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected");
    }
    let Some(code) = query.code.as_deref() else {
        return failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected");
    };
    if code.is_empty() || code.len() > 4096 {
        return failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected");
    }

    let Ok(Some(config)) = configs.by_id(grant.sso_config_id).await else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Ok(provider) = build_provider(&config, callback_url).await else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Ok(identity) = provider
        .complete_authorization(code, grant.pkce_verifier(), grant.nonce())
        .await
    else {
        return failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected");
    };

    let provider_key = provider_key_for_issuer(identity.issuer());
    if let Some(link_user_uuid) = grant.user_id {
        let Some(session_token) = read_session_cookie(&headers) else {
            return failure(StatusCode::UNAUTHORIZED, "unauthenticated");
        };
        let sessions = PgSessionRepository::new(state.pool.clone());
        let session_matches = matches!(
            sessions.resolve_session(&session_token).await,
            Ok(Some(principal))
                if principal.user_id().as_uuid() == link_user_uuid
                    && is_recent_authentication(principal.authenticated_at())
        );
        if !session_matches {
            return failure(StatusCode::UNAUTHORIZED, "unauthenticated");
        }
        let account_links = PgAccountLinkRepository::new(state.pool.clone());
        let outcome = account_links
            .link_oidc_identity(
                UserId::from_uuid(link_user_uuid),
                grant.id,
                grant.sso_config_id,
                &provider_key,
                &identity,
                Utc::now(),
            )
            .await;
        return match outcome {
            Ok(CompleteLinkOutcome::Linked(_)) => frontend_redirect(&state, Some("oidc=linked")),
            Ok(CompleteLinkOutcome::IdentityAlreadyLinked) => {
                failure(StatusCode::CONFLICT, "identity_link_conflict")
            }
            Ok(CompleteLinkOutcome::InactiveUser | CompleteLinkOutcome::InvalidChallenge) => {
                failure(StatusCode::UNAUTHORIZED, "oidc_callback_rejected")
            }
            Err(_) => failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable"),
        };
    }
    let token = UuidSessionTokenIssuer.issue();
    let expires_at = Utc::now() + Duration::days(30);
    let issued = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT user_id, session_id FROM app.issue_oidc_session($1, $2, $3, $4)",
    )
    .bind(provider_key)
    .bind(identity.subject())
    .bind(token.expose())
    .bind(expires_at)
    .fetch_optional(&state.pool)
    .await;
    match issued {
        Ok(Some((_user_id, _session_id))) => {
            let Some(destination) = state.expected_origin.as_deref() else {
                return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
            };
            session_cookie_redirect(token.expose(), destination)
        }
        Ok(None) => failure(StatusCode::FORBIDDEN, "account_not_linked"),
        Err(error) => {
            tracing::error!(error = %error, "OIDC session issuance failed");
            failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable")
        }
    }
}

async fn build_provider(
    config: &InstitutionSsoConfig,
    callback_url: &str,
) -> Result<InstitutionalOidcProvider, OidcAuthConfigError> {
    if config.redirect_uri != callback_url || !config.has_supported_audience() {
        return Err(OidcAuthConfigError);
    }
    let secret = config
        .resolve_client_secret()
        .map_err(|_| OidcAuthConfigError)?;
    let allowed_hosts = config.allowed_hosts().map_err(|_| OidcAuthConfigError)?;
    let expected_endpoints = OidcExpectedEndpoints {
        authorization_endpoint: &config.authorization_endpoint,
        token_endpoint: &config.token_endpoint,
        jwks_uri: &config.jwks_uri,
    };
    InstitutionalOidcProvider::discover(
        &config.issuer_url,
        &config.client_id,
        &secret,
        &config.redirect_uri,
        &expected_endpoints,
        &allowed_hosts,
    )
    .await
    .map_err(|_| OidcAuthConfigError)
}

fn decode_protocol_key(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut key = [0_u8; 32];
    let (pairs, remainder) = value.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    for (index, pair) in pairs.iter().enumerate() {
        let high = (pair[0] as char).to_digit(16)?;
        let low = (pair[1] as char).to_digit(16)?;
        key[index] = u8::try_from(high * 16 + low).ok()?;
    }
    Some(key)
}

fn normalize_callback_url(value: &str) -> Option<String> {
    let parsed = Url::parse(value).ok()?;
    let local_development = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (parsed.scheme() != "https" && !(parsed.scheme() == "http" && local_development))
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.path() != "/api/v1/oidc/callback"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    Some(parsed.as_str().trim_end_matches('/').to_owned())
}

fn is_recent_authentication(authenticated_at: chrono::DateTime<Utc>) -> bool {
    let age = Utc::now().signed_duration_since(authenticated_at);
    age >= Duration::zero() && age <= Duration::minutes(10)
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

fn read_session_cookie(headers: &HeaderMap) -> Option<String> {
    let mut token = None;
    for header in headers.get_all(COOKIE) {
        let value = header.to_str().ok()?;
        for pair in value.split(';') {
            let Some((name, value)) = pair.trim().split_once('=') else {
                continue;
            };
            if name != SESSION_COOKIE_NAME {
                continue;
            }
            if token.is_some()
                || value.is_empty()
                || value.len() > 256
                || !value.bytes().all(|byte| byte.is_ascii_alphanumeric())
            {
                return None;
            }
            token = Some(value.to_owned());
        }
    }
    token
}

fn provider_key_for_issuer(issuer: &str) -> String {
    let digest = Sha256::digest(issuer.as_bytes());
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    format!("oidc.{}", Uuid::from_bytes(bytes).simple())
}

fn session_cookie_redirect(token: &str, destination: &str) -> Response {
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={token}; Path=/; Max-Age={SESSION_LIFETIME_SECONDS}; HttpOnly; Secure; SameSite=Lax"
    );
    let Ok(value) = HeaderValue::from_str(&cookie) else {
        return failure(StatusCode::INTERNAL_SERVER_ERROR, "response_failed");
    };
    let mut response = Redirect::to(destination).into_response();
    response.headers_mut().insert(SET_COOKIE, value);
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

fn frontend_redirect(state: &OidcAuthState, query: Option<&str>) -> Response {
    let Some(origin) = state.expected_origin.as_deref() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    let Ok(mut destination) = Url::parse(origin) else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "oidc_unavailable");
    };
    if let Some(query) = query {
        destination.set_query(Some(query));
    }
    let mut response = Redirect::to(destination.as_str()).into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::{decode_protocol_key, normalize_callback_url, provider_key_for_issuer};

    #[tokio::test]
    async fn disabled_oidc_start_fails_closed_without_database_access() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://uimate:unused@127.0.0.1/uimate")
            .expect("valid lazy pool URL");
        let state = super::OidcAuthState {
            pool,
            callback_url: None,
            protocol_key: None,
            expected_origin: None,
        };
        let response = super::start_sign_in(
            axum::extract::State(state),
            axum::extract::Path("university".to_owned()),
        )
        .await;
        assert_eq!(
            response.status(),
            axum::http::StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            response
                .headers()
                .get(axum::http::header::CACHE_CONTROL)
                .and_then(|value| value.to_str().ok()),
            Some("no-store")
        );
    }

    #[tokio::test]
    async fn disabled_oidc_callback_fails_closed_without_database_access() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://uimate:unused@127.0.0.1/uimate")
            .expect("valid lazy pool URL");
        let state = super::OidcAuthState {
            pool,
            callback_url: None,
            protocol_key: None,
            expected_origin: None,
        };
        let response = super::callback(
            axum::extract::State(state),
            axum::extract::Query(super::OidcCallbackQuery {
                code: None,
                state: None,
                error: None,
            }),
            axum::http::HeaderMap::new(),
        )
        .await;
        assert_eq!(
            response.status(),
            axum::http::StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn oidc_session_cookie_is_secure_host_only_and_not_script_accessible() {
        let response = super::session_cookie_redirect("0123456789abcdef", "https://uimate.example");
        let cookie = response
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .expect("OIDC session cookie")
            .to_str()
            .expect("valid cookie header");
        assert!(cookie.starts_with("__Host-uimate_session=0123456789abcdef;"));
        assert!(cookie.contains("Path=/"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(!cookie.contains("Domain="));
    }

    #[test]
    fn origin_check_is_exact_and_requires_the_expected_origin() {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            axum::http::header::ORIGIN,
            axum::http::HeaderValue::from_static("https://uimate.example"),
        );
        assert!(super::origin_is_allowed(
            &headers,
            Some("https://uimate.example")
        ));
        assert!(!super::origin_is_allowed(
            &headers,
            Some("https://attacker.example")
        ));
        assert!(!super::origin_is_allowed(&headers, None));
    }

    #[test]
    fn session_cookie_parser_rejects_duplicates_and_malformed_tokens() {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            axum::http::header::COOKIE,
            axum::http::HeaderValue::from_static(
                "__Host-uimate_session=0123456789abcdef; theme=dark",
            ),
        );
        assert_eq!(
            super::read_session_cookie(&headers).as_deref(),
            Some("0123456789abcdef")
        );
        headers.insert(
            axum::http::header::COOKIE,
            axum::http::HeaderValue::from_static(
                "__Host-uimate_session=0123456789abcdef; __Host-uimate_session=abcdef0123456789",
            ),
        );
        assert!(super::read_session_cookie(&headers).is_none());
        headers.insert(
            axum::http::header::COOKIE,
            axum::http::HeaderValue::from_static("__Host-uimate_session=bad token"),
        );
        assert!(super::read_session_cookie(&headers).is_none());
    }

    #[tokio::test]
    async fn oidc_link_start_rejects_cross_origin_before_database_access() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://uimate:unused@127.0.0.1/uimate")
            .expect("valid lazy pool URL");
        let state = super::OidcAuthState {
            pool,
            callback_url: None,
            protocol_key: None,
            expected_origin: Some("https://uimate.example".to_owned()),
        };
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            axum::http::header::ORIGIN,
            axum::http::HeaderValue::from_static("https://attacker.example"),
        );
        let response = super::start_link(
            axum::extract::State(state),
            axum::extract::Path("university".to_owned()),
            headers,
        )
        .await;
        assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
    }

    #[test]
    fn account_linking_requires_authentication_within_ten_minutes() {
        let now = chrono::Utc::now();
        assert!(super::is_recent_authentication(
            now - chrono::Duration::minutes(5)
        ));
        assert!(!super::is_recent_authentication(
            now - chrono::Duration::minutes(11)
        ));
        assert!(!super::is_recent_authentication(
            now + chrono::Duration::minutes(1)
        ));
    }

    #[test]
    fn protocol_key_requires_exact_32_byte_hex_encoding() {
        assert!(decode_protocol_key(&"a5".repeat(32)).is_some());
        assert!(decode_protocol_key("not-a-key").is_none());
        assert!(decode_protocol_key(&"a5".repeat(31)).is_none());
    }

    #[test]
    fn callback_url_is_exact_https_endpoint_except_local_development() {
        assert_eq!(
            normalize_callback_url("https://api.uimate.example/api/v1/oidc/callback").as_deref(),
            Some("https://api.uimate.example/api/v1/oidc/callback")
        );
        assert!(normalize_callback_url("http://api.uimate.example/api/v1/oidc/callback").is_none());
        assert!(normalize_callback_url("https://api.uimate.example/other").is_none());
        assert!(normalize_callback_url("http://localhost:3000/api/v1/oidc/callback").is_some());
    }

    #[test]
    fn issuer_provider_key_is_stable_and_contains_no_issuer_text() {
        let first = provider_key_for_issuer("https://sso.example.edu");
        let second = provider_key_for_issuer("https://sso.example.edu");
        assert_eq!(first, second);
        assert!(first.starts_with("oidc."));
        assert!(!first.contains("example.edu"));
    }

    #[allow(clippy::too_many_lines)]
    #[tokio::test]
    async fn callback_consumes_state_before_handling_provider_error_and_rejects_replay() {
        use chrono::{Duration, Utc};
        use sha2::{Digest, Sha256};
        use sqlx::postgres::PgPoolOptions;
        use uimate_infrastructure::{
            oidc::OidcAuthorizationStart, oidc_transactions::PgOidcTransactionRepository,
        };
        use uuid::Uuid;

        let Ok(database_url) = std::env::var("UIMATE_TEST_DATABASE_URL") else {
            return;
        };
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&database_url)
            .await
            .expect("connect to disposable PostgreSQL test database");
        let mut test_lock = pool.begin().await.expect("begin OIDC API test lock");
        sqlx::query("SELECT pg_advisory_xact_lock(741234, 20270101)")
            .execute(&mut *test_lock)
            .await
            .expect("serialize OIDC integration test");

        let migrations_dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
        let migrator = sqlx::migrate::Migrator::new(migrations_dir.as_path())
            .await
            .expect("load repository migrations");
        migrator
            .run(&pool)
            .await
            .expect("apply repository migrations");

        let institution_id = Uuid::new_v4();
        let config_id = Uuid::new_v4();
        let transaction_id;
        let slug = format!("oidc-api-test-{}", Uuid::new_v4().simple());
        let callback_url = "https://api.uimate.example/api/v1/oidc/callback";
        sqlx::query(
            "INSERT INTO app.institutions (id, slug, display_name) VALUES ($1, $2, 'OIDC API test')",
        )
        .bind(institution_id)
        .bind(&slug)
        .execute(&pool)
        .await
        .expect("create test institution");
        sqlx::query(
            "INSERT INTO app.institution_sso_configs \\
             (id, institution_id, issuer_url, client_id, client_secret_ref, authorization_endpoint, \\
              token_endpoint, jwks_uri, redirect_uri, allowed_audiences, enabled) \\
             VALUES ($1, $2, 'https://issuer.example.edu', 'uimate-test', 'env://UIMATE_TEST_SECRET', \\
                     'https://issuer.example.edu/authorize', 'https://issuer.example.edu/token', \\
                     'https://issuer.example.edu/jwks', $3, ARRAY['uimate-test'], true)",
        )
        .bind(config_id)
        .bind(institution_id)
        .bind(callback_url)
        .execute(&pool)
        .await
        .expect("create test SSO configuration");

        let state_value = format!("state-{}", Uuid::new_v4().simple());
        let nonce = format!("nonce-{}", Uuid::new_v4().simple());
        let verifier = format!("pkce-{}", Uuid::new_v4().simple());
        let start = OidcAuthorizationStart {
            authorization_url: Url::parse("https://issuer.example.edu/authorize")
                .expect("valid authorization URL"),
            state_hash: Sha256::digest(state_value.as_bytes()).to_vec(),
            nonce_hash: Sha256::digest(nonce.as_bytes()).to_vec(),
            pkce_verifier: verifier,
            nonce,
        };
        let transactions = PgOidcTransactionRepository::new(pool.clone(), &[0x42; 32])
            .expect("valid OIDC protocol key");
        transaction_id = transactions
            .create(
                config_id,
                None,
                &start,
                callback_url,
                Utc::now() + Duration::minutes(5),
            )
            .await
            .expect("persist OIDC transaction");

        let state = super::OidcAuthState {
            pool: pool.clone(),
            callback_url: Some(callback_url.to_owned()),
            protocol_key: Some([0x42; 32]),
            expected_origin: Some("https://uimate.example".to_owned()),
        };
        let invoke_callback = || {
            super::callback(
                axum::extract::State(state.clone()),
                axum::extract::Query(super::OidcCallbackQuery {
                    code: None,
                    state: Some(state_value.clone()),
                    error: Some("access_denied".to_owned()),
                }),
                axum::http::HeaderMap::new(),
            )
        };

        let first = invoke_callback().await;
        assert_eq!(first.status(), axum::http::StatusCode::UNAUTHORIZED);
        let replay = invoke_callback().await;
        assert_eq!(replay.status(), axum::http::StatusCode::UNAUTHORIZED);

        let consumed: bool = sqlx::query_scalar(
            "SELECT consumed_at IS NOT NULL FROM app.oidc_auth_transactions WHERE id = $1",
        )
        .bind(transaction_id)
        .fetch_one(&pool)
        .await
        .expect("verify callback state was consumed");
        assert!(consumed);
        let consumed_events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM app.security_event_outbox WHERE target_id = $1 AND event_type = 'oidc.transaction_consumed'",
        )
        .bind(transaction_id.to_string())
        .fetch_one(&pool)
        .await
        .expect("count OIDC consume audit events");
        assert_eq!(consumed_events, 1);

        sqlx::query("DELETE FROM app.security_event_outbox WHERE target_id = $1")
            .bind(transaction_id.to_string())
            .execute(&pool)
            .await
            .expect("remove OIDC audit fixture");
        sqlx::query("DELETE FROM app.oidc_auth_transactions WHERE id = $1")
            .bind(transaction_id)
            .execute(&pool)
            .await
            .expect("remove OIDC transaction fixture");
        sqlx::query("DELETE FROM app.institution_sso_configs WHERE id = $1")
            .bind(config_id)
            .execute(&pool)
            .await
            .expect("remove SSO config fixture");
        sqlx::query("DELETE FROM app.institutions WHERE id = $1")
            .bind(institution_id)
            .execute(&pool)
            .await
            .expect("remove institution fixture");
        test_lock
            .rollback()
            .await
            .expect("release OIDC API test lock");
        pool.close().await;
    }
}
