//! HTTP API entry point for the `UImate` service.

use std::{env, net::SocketAddr};

mod academic;
mod auth;
mod oidc_auth;
mod passkey_auth;
pub mod telegram_init_data;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

#[derive(Serialize, utoipa::ToSchema)]
struct HealthResponse {
    status: &'static str,
}

#[derive(Clone)]
struct AppState {
    database: PgPool,
}

#[utoipa::path(
    get,
    path = "/health/live",
    responses(
        (status = 200, description = "The API process is alive", body = HealthResponse)
    )
)]
async fn live() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

#[utoipa::path(
    get,
    path = "/health/ready",
    responses(
        (status = 200, description = "The API and required database are ready", body = HealthResponse),
        (status = 503, description = "A required dependency is unavailable", body = HealthResponse)
    )
)]
async fn ready(State(state): State<AppState>) -> Response {
    match sqlx::query("SELECT 1").execute(&state.database).await {
        Ok(_) => (StatusCode::OK, Json(HealthResponse { status: "ready" })).into_response(),
        Err(error) => {
            // Do not expose database errors or connection details to clients.
            tracing::error!(error = %error, "database readiness check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(HealthResponse {
                    status: "not_ready",
                }),
            )
                .into_response()
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        live,
        ready,
        auth::current_session,
        auth::rotate_session,
        auth::logout,
        auth::logout_all,
        passkey_auth::start_authentication,
        passkey_auth::finish_authentication,
        oidc_auth::start_sign_in,
        oidc_auth::start_link,
        oidc_auth::callback,
        academic::list_courses,
        academic::list_assignments,
        academic::list_announcements,
        academic::dashboard_feed,
        academic::create_manual_task,
        academic::complete_manual_task,
        academic::create_manual_event
    ),
    components(schemas(
        HealthResponse,
        auth::SessionResponse,
        auth::AuthErrorResponse,
        passkey_auth::AuthenticationStartResponse,
        passkey_auth::FinishAuthenticationRequest,
        passkey_auth::PasskeyAuthErrorResponse,
        oidc_auth::OidcLinkStartResponse,
        oidc_auth::OidcAuthErrorResponse,
        academic::AcademicErrorResponse,
        academic::CourseResponse,
        academic::AssignmentResponse,
        academic::AnnouncementResponse,
        academic::FeedItemResponse,
        academic::CreateManualTaskRequest,
        academic::CreateManualEventRequest,
        academic::CreatedIdResponse
    )),
    info(
        title = "UImate API",
        version = "0.1.0",
        description = "Health, authentication, academic courses, assignments, announcements, feed and personal task/calendar endpoints for UImate."
    )
)]
struct ApiDoc;

async fn openapi() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("uimate_api=info,tower_http=info"));
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .init();

    let database_url =
        env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set; see .env.example")?;
    let listen_addr: SocketAddr = env::var("LISTEN_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:3000".to_owned())
        .parse()?;

    let database = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await?;

    let app_origin = env::var("APP_ORIGIN").ok();
    if app_origin.is_none() {
        tracing::warn!(
            "APP_ORIGIN is unset; state-changing authentication endpoints will reject requests"
        );
    }
    let auth_state = auth::AuthState::new(database.clone(), app_origin.as_deref())?;
    let passkey_state =
        passkey_auth::PasskeyAuthState::from_env(database.clone(), app_origin.as_deref())?;
    let oidc_state = oidc_auth::OidcAuthState::from_env(database.clone(), app_origin.as_deref())?;
    let academic_state = academic::AcademicState::new(
        uimate_infrastructure::academic::PgAcademicRepository::new(database.clone()),
        auth_state.clone(),
    );
    let state = AppState { database };
    let app = Router::new()
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .route("/openapi.json", get(openapi))
        .with_state(state)
        .nest("/api/v1/auth", auth::router(auth_state.clone()))
        .nest("/api/v1/passkey", passkey_auth::router(passkey_state))
        .nest("/api/v1/oidc", oidc_auth::router(oidc_state))
        .nest("/api/v1/academic", academic::router(academic_state))
        .layer(TraceLayer::new_for_http());

    let listener = TcpListener::bind(listen_addr).await?;
    tracing::info!(address = %listener.local_addr()?, "UImate API listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("shutdown signal received");
        })
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ApiDoc;
    use utoipa::OpenApi;

    #[test]
    fn openapi_contains_health_endpoints() {
        let document = ApiDoc::openapi();
        let paths = document.paths.paths;

        assert!(paths.contains_key("/health/live"));
        assert!(paths.contains_key("/health/ready"));
        assert!(paths.contains_key("/api/v1/auth/session"));
        assert!(paths.contains_key("/api/v1/auth/session/rotate"));
        assert!(paths.contains_key("/api/v1/auth/logout"));
        assert!(paths.contains_key("/api/v1/auth/logout-all"));
        assert!(paths.contains_key("/api/v1/passkey/authentication/start"));
        assert!(paths.contains_key("/api/v1/passkey/authentication/finish"));
        assert!(paths.contains_key("/api/v1/oidc/{institution_slug}/start"));
        assert!(paths.contains_key("/api/v1/oidc/{institution_slug}/link/start"));
        assert!(paths.contains_key("/api/v1/oidc/callback"));
        assert!(paths.contains_key("/api/v1/academic/courses"));
        assert!(paths.contains_key("/api/v1/academic/assignments"));
        assert!(paths.contains_key("/api/v1/academic/announcements"));
        assert!(paths.contains_key("/api/v1/academic/feed"));
        assert!(paths.contains_key("/api/v1/academic/tasks"));
        assert!(paths.contains_key("/api/v1/academic/tasks/{task_id}/complete"));
        assert!(paths.contains_key("/api/v1/academic/events"));
    }
}
