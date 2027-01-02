//! User-scoped academic core repository.

#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool, Row, postgres::PgRow};
use uimate_application::academic::{AcademicEventDraft, CourseId, ManualTaskDraft};
use uimate_domain::UserId;
use uuid::Uuid;

/// One item in the unified academic dashboard/change feed.
#[derive(Debug, Clone)]
pub struct AcademicFeedItem {
    /// Internal entity identifier.
    pub id: Uuid,
    /// Stable kind: assignment, `manual_task`, event or announcement.
    pub item_type: String,
    /// User-visible title.
    pub title: String,
    /// Optional short description.
    pub description: Option<String>,
    /// Due, start or publication instant.
    pub occurs_at: Option<DateTime<Utc>>,
    /// Current lifecycle state, where applicable.
    pub status: Option<String>,
    /// Optional associated course.
    pub course_id: Option<Uuid>,
}

/// Course projection returned by the academic repository.
#[derive(Debug, Clone)]
pub struct CourseRecord {
    /// Internal course identifier.
    pub id: Uuid,
    /// Course code, if supplied by the institution.
    pub course_code: Option<String>,
    /// Display title.
    pub title: String,
    /// Academic term label.
    pub term_label: Option<String>,
    /// Instructor display name.
    pub instructor_name: Option<String>,
}

impl<'r> FromRow<'r, PgRow> for AcademicFeedItem {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            item_type: row.try_get("item_type")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            occurs_at: row.try_get("occurs_at")?,
            status: row.try_get("status")?,
            course_id: row.try_get("course_id")?,
        })
    }
}

impl<'r> FromRow<'r, PgRow> for CourseRecord {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            course_code: row.try_get("course_code")?,
            title: row.try_get("title")?,
            term_label: row.try_get("term_label")?,
            instructor_name: row.try_get("instructor_name")?,
        })
    }
}

/// Assignment projection returned to one authenticated user.
#[derive(Debug, Clone)]
pub struct AssignmentRecord {
    /// Internal assignment identifier.
    pub id: Uuid,
    /// Optional associated course.
    pub course_id: Option<Uuid>,
    /// Assignment title.
    pub title: String,
    /// Optional assignment description.
    pub description: Option<String>,
    /// Optional deadline.
    pub due_at: Option<DateTime<Utc>>,
    /// Optional publication instant.
    pub published_at: Option<DateTime<Utc>>,
    /// Current assignment status.
    pub status: String,
}

/// Announcement projection returned to one authenticated user.
#[derive(Debug, Clone)]
pub struct AnnouncementRecord {
    /// Internal announcement identifier.
    pub id: Uuid,
    /// Optional associated course.
    pub course_id: Option<Uuid>,
    /// Announcement title.
    pub title: String,
    /// Optional announcement body.
    pub body: Option<String>,
    /// Optional publication instant.
    pub published_at: Option<DateTime<Utc>>,
}

impl<'r> FromRow<'r, PgRow> for AssignmentRecord {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            course_id: row.try_get("course_id")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            due_at: row.try_get("due_at")?,
            published_at: row.try_get("published_at")?,
            status: row.try_get("status")?,
        })
    }
}

impl<'r> FromRow<'r, PgRow> for AnnouncementRecord {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            course_id: row.try_get("course_id")?,
            title: row.try_get("title")?,
            body: row.try_get("body")?,
            published_at: row.try_get("published_at")?,
        })
    }
}

/// PostgreSQL repository for courses, tasks, calendar and dashboard feed.
#[derive(Clone)]
pub struct PgAcademicRepository {
    pool: PgPool,
}

impl PgAcademicRepository {
    /// Creates the repository with the ordinary non-BYPASSRLS runtime pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Lists courses visible to one authenticated user.
    ///
    /// # Errors
    /// Returns a database error when the query fails.
    pub async fn list_courses(&self, user_id: UserId) -> Result<Vec<CourseRecord>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let rows = sqlx::query_as::<_, CourseRecord>(
            "SELECT id, course_code, title, term_label, instructor_name \
             FROM app.academic_courses WHERE user_id = $1 ORDER BY title, id",
        )
        .bind(user_id.as_uuid())
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows)
    }

    /// Lists assignments within a bounded time window for one user.
    ///
    /// # Errors
    /// Returns a database error when the query fails.
    pub async fn list_assignments(
        &self,
        user_id: UserId,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<AssignmentRecord>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let rows = sqlx::query_as::<_, AssignmentRecord>(
            "SELECT id, course_id, title, description, due_at, published_at, status
             FROM app.academic_assignments
             WHERE user_id = $1
               AND COALESCE(due_at, published_at, created_at) >= $2
               AND COALESCE(due_at, published_at, created_at) < $3
             ORDER BY COALESCE(due_at, published_at, created_at), id
             LIMIT $4",
        )
        .bind(user_id.as_uuid())
        .bind(from)
        .bind(until)
        .bind(limit.clamp(1, 200))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows)
    }

    /// Lists announcements published within a bounded time window for one user.
    ///
    /// # Errors
    /// Returns a database error when the query fails.
    pub async fn list_announcements(
        &self,
        user_id: UserId,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<AnnouncementRecord>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let rows = sqlx::query_as::<_, AnnouncementRecord>(
            "SELECT id, course_id, title, body, published_at
             FROM app.academic_announcements
             WHERE user_id = $1 AND published_at >= $2 AND published_at < $3
             ORDER BY published_at DESC, id
             LIMIT $4",
        )
        .bind(user_id.as_uuid())
        .bind(from)
        .bind(until)
        .bind(limit.clamp(1, 200))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows)
    }

    /// Creates a manual task and appends its change-feed event atomically.
    ///
    /// # Errors
    /// Returns a database error when the course is not owned by the user or persistence fails.
    pub async fn create_manual_task(
        &self,
        user_id: UserId,
        draft: &ManualTaskDraft,
    ) -> Result<Uuid, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.manual_tasks \
             (user_id, course_id, title, description, due_at, priority) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(draft.course_id().map(CourseId::as_uuid))
        .bind(draft.title())
        .bind(draft.description())
        .bind(draft.due_at())
        .bind(draft.priority().as_i16())
        .fetch_one(&mut *tx)
        .await?;
        append_change(
            &mut tx,
            user_id,
            "manual_task",
            id,
            "created",
            Some(draft.title()),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Marks a user's manual task complete exactly once and appends a change event.
    ///
    /// # Errors
    /// Returns a database error when persistence fails.
    pub async fn complete_manual_task(
        &self,
        user_id: UserId,
        task_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let result = sqlx::query(
            "UPDATE app.manual_tasks SET completed_at = now(), updated_at = now() \
             WHERE id = $1 AND user_id = $2 AND completed_at IS NULL",
        )
        .bind(task_id)
        .bind(user_id.as_uuid())
        .execute(&mut *tx)
        .await?;
        if result.rows_affected() == 1 {
            append_change(&mut tx, user_id, "manual_task", task_id, "completed", None).await?;
        }
        tx.commit().await?;
        Ok(result.rows_affected() == 1)
    }

    /// Creates a manual calendar event and its feed entry atomically.
    ///
    /// # Errors
    /// Returns a database error when the course is not owned by the user or persistence fails.
    pub async fn create_manual_event(
        &self,
        user_id: UserId,
        draft: &AcademicEventDraft,
    ) -> Result<Uuid, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO app.academic_events \
             (user_id, course_id, event_type, title, description, starts_at, ends_at, all_day, location, is_manual) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, true) RETURNING id",
        )
        .bind(user_id.as_uuid())
        .bind(draft.course_id().map(CourseId::as_uuid))
        .bind(draft.event_type().as_str())
        .bind(draft.title())
        .bind(draft.description())
        .bind(draft.starts_at())
        .bind(draft.ends_at())
        .bind(draft.all_day())
        .bind(draft.location())
        .fetch_one(&mut *tx)
        .await?;
        append_change(
            &mut tx,
            user_id,
            "event",
            id,
            "created",
            Some(draft.title()),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Lists a bounded, chronological mixed feed for the requested time window.
    ///
    /// # Errors
    /// Returns a database error when the query fails.
    pub async fn dashboard_feed(
        &self,
        user_id: UserId,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<AcademicFeedItem>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        set_user_context(&mut tx, user_id).await?;
        let rows = sqlx::query_as::<_, AcademicFeedItem>(
            "SELECT id, item_type, title, description, occurs_at, status, course_id FROM ( \
               SELECT id, 'assignment'::text AS item_type, title, description, due_at AS occurs_at, status, course_id \
                 FROM app.academic_assignments WHERE user_id = $1 AND due_at >= $2 AND due_at < $3 \
               UNION ALL \
               SELECT id, 'manual_task', title, description, COALESCE(due_at, created_at), \
                 CASE WHEN completed_at IS NULL THEN 'open' ELSE 'completed' END, course_id \
                 FROM app.manual_tasks WHERE user_id = $1 \
                   AND COALESCE(due_at, created_at) >= $2 AND COALESCE(due_at, created_at) < $3 \
               UNION ALL \
               SELECT id, 'event', title, description, starts_at, event_type, course_id \
                 FROM app.academic_events WHERE user_id = $1 AND starts_at >= $2 AND starts_at < $3 \
               UNION ALL \
               SELECT id, 'announcement', title, body, published_at, NULL::text, course_id \
                 FROM app.academic_announcements WHERE user_id = $1 AND published_at >= $2 AND published_at < $3 \
             ) feed ORDER BY occurs_at, id LIMIT $4",
        )
        .bind(user_id.as_uuid())
        .bind(from)
        .bind(until)
        .bind(limit.clamp(1, 200))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows)
    }
}

async fn set_user_context(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: UserId,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.user_id', $1, true)")
        .bind(user_id.as_uuid().to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn append_change(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: UserId,
    entity_type: &str,
    entity_id: Uuid,
    action: &str,
    summary: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO app.academic_change_events (user_id, entity_type, entity_id, action, summary) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id.as_uuid())
    .bind(entity_type)
    .bind(entity_id)
    .bind(action)
    .bind(summary)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
