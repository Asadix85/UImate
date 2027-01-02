//! Authenticated HTTP journeys for the student's academic workspace.

#![forbid(unsafe_code)]

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uimate_application::academic::{
    AcademicEventDraft, AcademicEventType, ManualTaskDraft, TaskPriority,
};
use uimate_infrastructure::academic::PgAcademicRepository;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::{self, AuthState, AuthenticatedSession};

#[derive(Clone)]
pub struct AcademicState {
    repository: PgAcademicRepository,
    auth_state: AuthState,
}

impl AcademicState {
    #[must_use]
    pub fn new(repository: PgAcademicRepository, auth_state: AuthState) -> Self {
        Self {
            repository,
            auth_state,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowError {
    InvalidRange,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AcademicErrorResponse {
    pub error: &'static str,
}

fn error(status: StatusCode, code: &'static str) -> Response {
    (status, Json(AcademicErrorResponse { error: code })).into_response()
}

fn unavailable() -> Response {
    tracing::error!("academic repository operation failed");
    error(StatusCode::SERVICE_UNAVAILABLE, "academic_data_unavailable")
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CourseResponse {
    pub id: String,
    pub course_code: Option<String>,
    pub title: String,
    pub term_label: Option<String>,
    pub instructor_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AssignmentResponse {
    pub id: String,
    pub course_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    #[schema(value_type = Option<String>)]
    pub due_at: Option<DateTime<Utc>>,
    #[schema(value_type = Option<String>)]
    pub published_at: Option<DateTime<Utc>>,
    pub status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AnnouncementResponse {
    pub id: String,
    pub course_id: Option<String>,
    pub title: String,
    pub body: Option<String>,
    #[schema(value_type = Option<String>)]
    pub published_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FeedItemResponse {
    pub id: String,
    pub item_type: String,
    pub title: String,
    pub description: Option<String>,
    #[schema(value_type = Option<String>)]
    pub occurs_at: Option<DateTime<Utc>>,
    pub status: Option<String>,
    pub course_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AcademicWindowQuery {
    pub from: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    pub limit: Option<i64>,
}

impl AcademicWindowQuery {
    fn resolve(self) -> Result<(DateTime<Utc>, DateTime<Utc>, i64), WindowError> {
        let now = Utc::now();
        let from = self.from.unwrap_or(now - Duration::days(30));
        let until = self.until.unwrap_or(now + Duration::days(180));
        if until <= from || until - from > Duration::days(366) {
            return Err(WindowError::InvalidRange);
        }
        Ok((from, until, self.limit.unwrap_or(100).clamp(1, 200)))
    }
}

/// Lists the authenticated user's courses.
#[utoipa::path(
    get,
    path = "/api/v1/academic/courses",
    responses(
        (status = 200, description = "User-owned courses", body = [CourseResponse]),
        (status = 401, description = "Authentication required", body = AcademicErrorResponse),
        (status = 503, description = "Academic store unavailable", body = AcademicErrorResponse)
    )
)]
pub async fn list_courses(
    State(state): State<AcademicState>,
    Extension(session): Extension<AuthenticatedSession>,
) -> Response {
    match state.repository.list_courses(session.user_id()).await {
        Ok(courses) => Json(
            courses
                .into_iter()
                .map(|course| CourseResponse {
                    id: course.id.to_string(),
                    course_code: course.course_code,
                    title: course.title,
                    term_label: course.term_label,
                    instructor_name: course.instructor_name,
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(_) => unavailable(),
    }
}

/// Lists assignments in a bounded window. Defaults to 30 days back and 180 days ahead.
#[utoipa::path(
    get,
    path = "/api/v1/academic/assignments",
    params(
        ("from" = Option<String>, Query, description = "Inclusive RFC3339 lower bound"),
        ("until" = Option<String>, Query, description = "Exclusive RFC3339 upper bound"),
        ("limit" = Option<i64>, Query, description = "Maximum 200 items")
    ),
    responses(
        (status = 200, description = "User-owned assignments", body = [AssignmentResponse]),
        (status = 400, description = "Invalid time window", body = AcademicErrorResponse),
        (status = 401, description = "Authentication required", body = AcademicErrorResponse),
        (status = 503, description = "Academic store unavailable", body = AcademicErrorResponse)
    )
)]
pub async fn list_assignments(
    State(state): State<AcademicState>,
    Extension(session): Extension<AuthenticatedSession>,
    Query(query): Query<AcademicWindowQuery>,
) -> Response {
    let (from, until, limit) = match query.resolve() {
        Ok(window) => window,
        Err(_) => return error(StatusCode::BAD_REQUEST, "invalid_time_window"),
    };
    match state
        .repository
        .list_assignments(session.user_id(), from, until, limit)
        .await
    {
        Ok(assignments) => Json(
            assignments
                .into_iter()
                .map(|item| AssignmentResponse {
                    id: item.id.to_string(),
                    course_id: item.course_id.map(|id| id.to_string()),
                    title: item.title,
                    description: item.description,
                    due_at: item.due_at,
                    published_at: item.published_at,
                    status: item.status,
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(_) => unavailable(),
    }
}

/// Lists announcements in a bounded publication window.
#[utoipa::path(
    get,
    path = "/api/v1/academic/announcements",
    params(
        ("from" = Option<String>, Query, description = "Inclusive RFC3339 lower bound"),
        ("until" = Option<String>, Query, description = "Exclusive RFC3339 upper bound"),
        ("limit" = Option<i64>, Query, description = "Maximum 200 items")
    ),
    responses(
        (status = 200, description = "User-owned announcements", body = [AnnouncementResponse]),
        (status = 400, description = "Invalid time window", body = AcademicErrorResponse),
        (status = 401, description = "Authentication required", body = AcademicErrorResponse),
        (status = 503, description = "Academic store unavailable", body = AcademicErrorResponse)
    )
)]
pub async fn list_announcements(
    State(state): State<AcademicState>,
    Extension(session): Extension<AuthenticatedSession>,
    Query(query): Query<AcademicWindowQuery>,
) -> Response {
    let (from, until, limit) = match query.resolve() {
        Ok(window) => window,
        Err(_) => return error(StatusCode::BAD_REQUEST, "invalid_time_window"),
    };
    match state
        .repository
        .list_announcements(session.user_id(), from, until, limit)
        .await
    {
        Ok(announcements) => Json(
            announcements
                .into_iter()
                .map(|item| AnnouncementResponse {
                    id: item.id.to_string(),
                    course_id: item.course_id.map(|id| id.to_string()),
                    title: item.title,
                    body: item.body,
                    published_at: item.published_at,
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(_) => unavailable(),
    }
}

/// Returns the mixed dashboard feed for the authenticated user.
#[utoipa::path(
    get,
    path = "/api/v1/academic/feed",
    params(
        ("from" = Option<String>, Query, description = "Inclusive RFC3339 lower bound"),
        ("until" = Option<String>, Query, description = "Exclusive RFC3339 upper bound"),
        ("limit" = Option<i64>, Query, description = "Maximum 200 items")
    ),
    responses(
        (status = 200, description = "Chronological academic feed", body = [FeedItemResponse]),
        (status = 400, description = "Invalid time window", body = AcademicErrorResponse),
        (status = 401, description = "Authentication required", body = AcademicErrorResponse),
        (status = 503, description = "Academic store unavailable", body = AcademicErrorResponse)
    )
)]
pub async fn dashboard_feed(
    State(state): State<AcademicState>,
    Extension(session): Extension<AuthenticatedSession>,
    Query(query): Query<AcademicWindowQuery>,
) -> Response {
    let (from, until, limit) = match query.resolve() {
        Ok(window) => window,
        Err(_) => return error(StatusCode::BAD_REQUEST, "invalid_time_window"),
    };
    match state
        .repository
        .dashboard_feed(session.user_id(), from, until, limit)
        .await
    {
        Ok(items) => Json(
            items
                .into_iter()
                .map(|item| FeedItemResponse {
                    id: item.id.to_string(),
                    item_type: item.item_type,
                    title: item.title,
                    description: item.description,
                    occurs_at: item.occurs_at,
                    status: item.status,
                    course_id: item.course_id.map(|id| id.to_string()),
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(_) => unavailable(),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateManualTaskRequest {
    pub title: String,
    pub description: Option<String>,
    #[schema(value_type = Option<String>)]
    pub course_id: Option<Uuid>,
    #[schema(value_type = Option<String>)]
    pub due_at: Option<DateTime<Utc>>,
    pub priority: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedIdResponse {
    pub id: String,
}

/// Creates a manual task owned by the authenticated user.
#[utoipa::path(
    post,
    path = "/api/v1/academic/tasks",
    request_body = CreateManualTaskRequest,
    responses(
        (status = 201, description = "Manual task created", body = CreatedIdResponse),
        (status = 400, description = "Invalid task input", body = AcademicErrorResponse),
        (status = 401, description = "Authentication required", body = AcademicErrorResponse),
        (status = 404, description = "Course not found for this user", body = AcademicErrorResponse),
        (status = 503, description = "Academic store unavailable", body = AcademicErrorResponse)
    )
)]
pub async fn create_manual_task(
    State(state): State<AcademicState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    Json(request): Json<CreateManualTaskRequest>,
) -> Response {
    if !state.auth_state.origin_is_allowed(&headers) {
        return error(StatusCode::FORBIDDEN, "origin_rejected");
    }
    let priority = match parse_priority(request.priority.as_deref()) {
        Some(priority) => priority,
        None => return error(StatusCode::BAD_REQUEST, "invalid_priority"),
    };
    let draft = match ManualTaskDraft::new(
        request.title,
        request.description,
        request
            .course_id
            .map(uimate_application::academic::CourseId::from_uuid),
        request.due_at,
        priority,
    ) {
        Ok(draft) => draft,
        Err(_) => return error(StatusCode::BAD_REQUEST, "invalid_task"),
    };
    match state
        .repository
        .create_manual_task(session.user_id(), &draft)
        .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(CreatedIdResponse { id: id.to_string() }),
        )
            .into_response(),
        Err(sqlx::Error::Database(database_error))
            if database_error.code().as_deref() == Some("23503") =>
        {
            error(StatusCode::NOT_FOUND, "course_not_found")
        }
        Err(_) => unavailable(),
    }
}

/// Marks one of the authenticated user's manual tasks complete.
#[utoipa::path(
    post,
    path = "/api/v1/academic/tasks/{task_id}/complete",
    params(("task_id" = String, Path, description = "Manual task UUID")),
    responses(
        (status = 204, description = "Task completed"),
        (status = 400, description = "Malformed task identifier", body = AcademicErrorResponse),
        (status = 401, description = "Authentication required", body = AcademicErrorResponse),
        (status = 404, description = "Task not found or already completed", body = AcademicErrorResponse),
        (status = 503, description = "Academic store unavailable", body = AcademicErrorResponse)
    )
)]
pub async fn complete_manual_task(
    State(state): State<AcademicState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    Path(task_id): Path<Uuid>,
) -> Response {
    if !state.auth_state.origin_is_allowed(&headers) {
        return error(StatusCode::FORBIDDEN, "origin_rejected");
    }
    match state
        .repository
        .complete_manual_task(session.user_id(), task_id)
        .await
    {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "task_not_found"),
        Err(_) => unavailable(),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateManualEventRequest {
    pub title: String,
    pub description: Option<String>,
    #[schema(value_type = Option<String>)]
    pub course_id: Option<Uuid>,
    pub event_type: String,
    #[schema(value_type = String)]
    pub starts_at: DateTime<Utc>,
    #[schema(value_type = Option<String>)]
    pub ends_at: Option<DateTime<Utc>>,
    pub all_day: bool,
    pub location: Option<String>,
}

/// Creates a manual calendar event owned by the authenticated user.
#[utoipa::path(
    post,
    path = "/api/v1/academic/events",
    request_body = CreateManualEventRequest,
    responses(
        (status = 201, description = "Calendar event created", body = CreatedIdResponse),
        (status = 400, description = "Invalid event input", body = AcademicErrorResponse),
        (status = 401, description = "Authentication required", body = AcademicErrorResponse),
        (status = 404, description = "Course not found for this user", body = AcademicErrorResponse),
        (status = 503, description = "Academic store unavailable", body = AcademicErrorResponse)
    )
)]
pub async fn create_manual_event(
    State(state): State<AcademicState>,
    Extension(session): Extension<AuthenticatedSession>,
    headers: HeaderMap,
    Json(request): Json<CreateManualEventRequest>,
) -> Response {
    if !state.auth_state.origin_is_allowed(&headers) {
        return error(StatusCode::FORBIDDEN, "origin_rejected");
    }
    let event_type = match parse_event_type(&request.event_type) {
        Some(event_type) => event_type,
        None => return error(StatusCode::BAD_REQUEST, "invalid_event_type"),
    };
    let draft = match AcademicEventDraft::new(
        request.title,
        request.description,
        request
            .course_id
            .map(uimate_application::academic::CourseId::from_uuid),
        event_type,
        request.starts_at,
        request.ends_at,
        request.all_day,
        request.location,
    ) {
        Ok(draft) => draft,
        Err(_) => return error(StatusCode::BAD_REQUEST, "invalid_event"),
    };
    match state
        .repository
        .create_manual_event(session.user_id(), &draft)
        .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(CreatedIdResponse { id: id.to_string() }),
        )
            .into_response(),
        Err(sqlx::Error::Database(database_error))
            if database_error.code().as_deref() == Some("23503") =>
        {
            error(StatusCode::NOT_FOUND, "course_not_found")
        }
        Err(_) => unavailable(),
    }
}

fn parse_priority(value: Option<&str>) -> Option<TaskPriority> {
    match value.unwrap_or("normal") {
        "low" => Some(TaskPriority::Low),
        "normal" => Some(TaskPriority::Normal),
        "high" => Some(TaskPriority::High),
        _ => None,
    }
}

fn parse_event_type(value: &str) -> Option<AcademicEventType> {
    match value {
        "class" => Some(AcademicEventType::Class),
        "exam" => Some(AcademicEventType::Exam),
        "deadline" => Some(AcademicEventType::Deadline),
        "personal" => Some(AcademicEventType::Personal),
        "other" => Some(AcademicEventType::Other),
        _ => None,
    }
}

pub fn router(state: AcademicState) -> Router {
    Router::new()
        .route("/courses", get(list_courses))
        .route("/assignments", get(list_assignments))
        .route("/announcements", get(list_announcements))
        .route("/feed", get(dashboard_feed))
        .route("/tasks", post(create_manual_task))
        .route("/tasks/{task_id}/complete", post(complete_manual_task))
        .route("/events", post(create_manual_event))
        .route_layer(middleware::from_fn_with_state(
            state.auth_state.clone(),
            auth::require_session,
        ))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};

    use super::{AcademicWindowQuery, parse_event_type, parse_priority};

    #[test]
    fn task_priorities_and_event_types_are_allowlisted() {
        assert!(parse_priority(None).is_some());
        assert!(parse_priority(Some("high")).is_some());
        assert!(parse_priority(Some("urgent")).is_none());
        assert!(parse_event_type("exam").is_some());
        assert!(parse_event_type("unknown").is_none());
    }

    #[test]
    fn academic_windows_have_bounded_defaults_and_reject_invalid_ranges() {
        let (from, until, limit) = AcademicWindowQuery {
            from: None,
            until: None,
            limit: Some(999),
        }
        .resolve()
        .expect("valid default window");
        assert!(until > from);
        assert_eq!(limit, 200);

        let now = Utc::now();
        assert!(
            AcademicWindowQuery {
                from: Some(now),
                until: Some(now),
                limit: None,
            }
            .resolve()
            .is_err()
        );
        assert!(
            AcademicWindowQuery {
                from: Some(now),
                until: Some(now + Duration::days(400)),
                limit: None,
            }
            .resolve()
            .is_err()
        );
    }
}
