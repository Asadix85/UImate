//! Cookie-backed authenticated session boundary for browser and Mini App clients.

#![forbid(unsafe_code)]

use std::fmt;

use axum::{
    Extension, Json, Router,
    extract::{Request, State},
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{COOKIE, ORIGIN, SET_COOKIE},
    },
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::Duration;
use serde::Serialize;
use sqlx::PgPool;
use uimate_application::sessions::{
    SessionPolicy, SessionPrincipal, SessionRepository, SessionService,
};
use uimate_infrastructure::sessions::{
    PgSessionRepository, SystemSessionClock, UuidSessionTokenIssuer,
};
use url::Url;
use utoipa::ToSchema;

const SESSION_COOKIE_NAME: &str = "__Host-uimate_session";
const SESSION_LIFETIME_SECONDS: u64 = 30 * 24 * 60 * 60;

/// Shared state for the authenticated HTTP boundary.
#[derive(Clone)]
pub struct AuthState {
    repository: PgSessionRepository,
    policy: SessionPolicy,
    expected_origin: Option<String>,
}

impl AuthState {
    /// Builds auth state using the ordinary least-privilege application pool.
    ///
    /// An absent or invalid `APP_ORIGIN` disables cookie-mutating endpoints rather
    /// than silently weakening CSRF protection.
    ///
    /// # Errors
    /// Returns an error if the session policy cannot be constructed.
    pub fn new(pool: PgPool, app_origin: Option<&str>) -> Result<Self, AuthConfigError> {
        let expected_origin = app_origin
            .map(|origin| normalize_allowed_origin(origin).ok_or(AuthConfigError))
            .transpose()?;
        let policy = SessionPolicy::new(Duration::days(30)).map_err(|_| AuthConfigError)?;
        Ok(Self {
            repository: PgSessionRepository::new(pool),
            policy,
            expected_origin,
        })
    }

    pub(crate) fn origin_is_allowed(&self, headers: &HeaderMap) -> bool {
        origin_is_allowed(headers, self.expected_origin.as_deref())
    }
}

/// Opaque configuration error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthConfigError;

impl fmt::Display for AuthConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("authentication HTTP configuration is invalid")
    }
}
impl std::error::Error for AuthConfigError {}

/// Authenticated session attached by the route guard.
#[derive(Clone)]
pub struct AuthenticatedSession {
    principal: SessionPrincipal,
    token: String,
}

impl AuthenticatedSession {
    pub(crate) fn user_id(&self) -> uimate_domain::UserId {
        self.principal.user_id()
    }

    fn principal(&self) -> SessionPrincipal {
        self.principal
    }

    fn token(&self) -> &str {
        &self.token
    }
}



impl fmt::Debug for AuthenticatedSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AuthenticatedSession")
            .field("principal", &self.principal)
            .field("token", &"[REDACTED]")
            .finish()
    }
}

/// Public, non-secret representation of the current authenticated session.
#[derive(Debug, Serialize, ToSchema)]
pub struct SessionResponse {
    /// Stable server-side session identifier.
    pub session_id: String,
    /// Absolute session expiry in RFC 3339 UTC format.
    pub expires_at: String,
}

/// Generic authentication error; internal persistence details are never exposed.
#[derive(Debug, Serialize, ToSchema)]
pub struct AuthErrorResponse {
    /// Stable machine-readable error code.
    pub error: &'static str,
}

fn error(status: StatusCode, code: &'static str) -> Response {
    let mut response = (status, Json(AuthErrorResponse { error: code })).into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

/// Builds the versioned session endpoints. All routes require a valid session.
pub fn router(state: AuthState) -> Router {
    Router::new()
        .route("/session", get(current_session))
        .route("/session/rotate", post(rotate_session))
        .route("/logout", post(logout))
        .route("/logout-all", post(logout_all))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_session,
        ))
        .with_state(state)
}

pub(crate) async fn require_session(
    State(state): State<AuthState>,
    mut request: Request,
    next: Next,
) -> Response {
    let token = match read_session_cookie(request.headers()) {
        Ok(Some(token)) => token,
        Ok(None) | Err(SessionCookieError::Malformed) => {
            return error(StatusCode::UNAUTHORIZED, "unauthenticated");
        }
    };

    let principal = match state.repository.resolve_session(&token).await {
        Ok(Some(principal)) => principal,
        Ok(None) => return error(StatusCode::UNAUTHORIZED, "unauthenticated"),
        Err(_) => {
            tracing::error!("session resolution failed");
            return error(
                StatusCode::SERVICE_UNAVAILABLE,
                "authentication_unavailable",
            );
        }
    };

    match state
        .repository
        .touch_session(principal.id(), principal.user_id())
        .await
    {
        Ok(true) => {}
        Ok(false) => return error(StatusCode::UNAUTHORIZED, "unauthenticated"),
        Err(_) => {
            tracing::error!("session activity update failed");
            return error(
                StatusCode::SERVICE_UNAVAILABLE,
                "authentication_unavailable",
            );
        }
    }

    request
        .extensions_mut()
        .insert(AuthenticatedSession { principal, token });
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

/// Returns the current session without exposing its bearer credential.
#[utoipa::path(
    get,
    path = "/api/v1/auth/session",
    responses(
        (status = 200, description = "Current authenticated session", body = SessionResponse),
        (status = 401, description = "No valid session", body = AuthErrorResponse),
        (status = 503, description = "Authentication store unavailable", body = AuthErrorResponse)
    )
)]
pub async fn current_session(
    Extension(session): Extension<AuthenticatedSession>,
) -> Json<SessionResponse> {
    Json(SessionResponse {
        session_id: session.principal().id().as_uuid().to_string(),
        expires_at: session.principal().expires_at().to_rfc3339(),
    })
}

/// Rotates the current cookie and revokes its predecessor atomically.
#[utoipa::path(
    post,
    path = "/api/v1/auth/session/rotate",
    responses(
        (status = 204, description = "Session rotated and cookie replaced"),
        (status = 401, description = "Session is no longer active", body = AuthErrorResponse),
        (status = 403, description = "Request origin rejected", body = AuthErrorResponse),
        (status = 503, description = "Authentication store unavailable", body = AuthErrorResponse)
    )
)]
pub async fn rotate_session(
    State(state): State<AuthState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
) -> Response {
    if !origin_is_allowed(&headers, state.expected_origin.as_deref()) {
        return error(StatusCode::FORBIDDEN, "origin_rejected");
    }

    let service = SessionService::new(
        state.repository.clone(),
        UuidSessionTokenIssuer,
        SystemSessionClock,
        state.policy,
    );
    match service
        .rotate(session.principal().user_id(), session.token(), None)
        .await
    {
        Ok(grant) => cookie_response(grant.token().expose()),
        Err(uimate_application::sessions::SessionError::InvalidSession) => {
            clear_cookie(error(StatusCode::UNAUTHORIZED, "unauthenticated"))
        }
        Err(_) => {
            tracing::error!("session rotation failed");
            error(
                StatusCode::SERVICE_UNAVAILABLE,
                "authentication_unavailable",
            )
        }
    }
}

/// Revokes only the current session and clears the browser cookie.
#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    responses(
        (status = 204, description = "Current session revoked"),
        (status = 403, description = "Request origin rejected", body = AuthErrorResponse),
        (status = 503, description = "Authentication store unavailable", body = AuthErrorResponse)
    )
)]
pub async fn logout(
    State(state): State<AuthState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
) -> Response {
    if !origin_is_allowed(&headers, state.expected_origin.as_deref()) {
        return error(StatusCode::FORBIDDEN, "origin_rejected");
    }

    if state
        .repository
        .revoke_session(session.principal().user_id(), session.token())
        .await
        .is_ok()
    {
        clear_cookie(StatusCode::NO_CONTENT.into_response())
    } else {
        tracing::error!("session logout failed");
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication_unavailable",
        )
    }
}

/// Revokes every session for the current user, including this browser.
#[utoipa::path(
    post,
    path = "/api/v1/auth/logout-all",
    responses(
        (status = 204, description = "All user sessions revoked"),
        (status = 403, description = "Request origin rejected", body = AuthErrorResponse),
        (status = 503, description = "Authentication store unavailable", body = AuthErrorResponse)
    )
)]
pub async fn logout_all(
    State(state): State<AuthState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
) -> Response {
    if !origin_is_allowed(&headers, state.expected_origin.as_deref()) {
        return error(StatusCode::FORBIDDEN, "origin_rejected");
    }

    if state
        .repository
        .revoke_all_sessions(session.principal().user_id())
        .await
        .is_ok()
    {
        clear_cookie(StatusCode::NO_CONTENT.into_response())
    } else {
        tracing::error!("global session revocation failed");
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "authentication_unavailable",
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionCookieError {
    Malformed,
}

fn read_session_cookie(headers: &HeaderMap) -> Result<Option<String>, SessionCookieError> {
    let mut session_token = None;
    for header in headers.get_all(COOKIE) {
        let value = header.to_str().map_err(|_| SessionCookieError::Malformed)?;
        for pair in value.split(';') {
            let Some((name, value)) = pair.trim().split_once('=') else {
                continue;
            };
            if name != SESSION_COOKIE_NAME {
                continue;
            }
            if session_token.is_some() {
                return Err(SessionCookieError::Malformed);
            }
            let value = value.trim();
            if value.is_empty()
                || value.len() > 256
                || !value.bytes().all(|byte| byte.is_ascii_alphanumeric())
            {
                return Err(SessionCookieError::Malformed);
            }
            session_token = Some(value.to_owned());
        }
    }
    Ok(session_token)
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

fn normalize_allowed_origin(value: &str) -> Option<String> {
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

fn cookie_response(token: &str) -> Response {
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={token}; Path=/; Max-Age={SESSION_LIFETIME_SECONDS}; HttpOnly; Secure; SameSite=Lax"
    );
    let mut response = StatusCode::NO_CONTENT.into_response();
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(SET_COOKIE, value);
    } else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "response_failed");
    }
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

fn clear_cookie(mut response: Response) -> Response {
    response.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_static(
            "__Host-uimate_session=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax",
        ),
    );
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

#[cfg(test)]
mod tests {
    use axum::{
        http::{
            HeaderMap, HeaderValue,
            header::{COOKIE, ORIGIN},
        },
        response::IntoResponse,
    };

    use super::{normalize_allowed_origin, origin_is_allowed, read_session_cookie};

    #[test]
    fn cookie_parser_accepts_one_well_formed_session_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("theme=dark; __Host-uimate_session=abc123"),
        );
        assert_eq!(
            read_session_cookie(&headers)
                .expect("valid cookie")
                .as_deref(),
            Some("abc123")
        );
    }

    #[test]
    fn cookie_parser_rejects_duplicate_or_malformed_session_cookies() {
        for value in [
            "__Host-uimate_session=first; __Host-uimate_session=second",
            "__Host-uimate_session=bad%20token",
            "__Host-uimate_session=",
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(COOKIE, HeaderValue::from_str(value).expect("header"));
            assert!(read_session_cookie(&headers).is_err());
        }
    }

    #[test]
    fn origin_validation_is_exact_and_requires_configuration() {
        let mut headers = HeaderMap::new();
        headers.insert(ORIGIN, HeaderValue::from_static("https://uimate.example"));
        assert!(origin_is_allowed(&headers, Some("https://uimate.example")));
        assert!(!origin_is_allowed(
            &headers,
            Some("https://attacker.example")
        ));
        assert!(!origin_is_allowed(&headers, None));
        headers.remove(ORIGIN);
        assert!(!origin_is_allowed(&headers, Some("https://uimate.example")));
    }

    #[test]
    fn origin_configuration_rejects_paths_and_insecure_remote_hosts() {
        assert_eq!(
            normalize_allowed_origin("https://uimate.example/path"),
            None
        );
        assert_eq!(normalize_allowed_origin("http://uimate.example"), None);
        assert_eq!(
            normalize_allowed_origin("http://localhost:3000").as_deref(),
            Some("http://localhost:3000")
        );
    }

    #[test]
    fn session_cookie_is_host_only_and_not_script_accessible() {
        let response = super::cookie_response("0123456789abcdef");
        let cookie = response
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .expect("session cookie")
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
    fn logout_cookie_is_expired_with_matching_host_prefix_attributes() {
        let response = super::clear_cookie(axum::http::StatusCode::NO_CONTENT.into_response());
        let cookie = response
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .expect("cleared session cookie")
            .to_str()
            .expect("valid cookie header");
        assert!(cookie.contains("__Host-uimate_session="));
        assert!(cookie.contains("Path=/"));
        assert!(cookie.contains("Max-Age=0"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
    }
}
