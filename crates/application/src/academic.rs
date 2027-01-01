//! Validated academic-core inputs and stable domain-facing identifiers.

#![forbid(unsafe_code)]

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Stable internal identifier for an academic course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CourseId(Uuid);

impl CourseId {
    /// Wraps a persisted course UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }
    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

/// Stable internal identifier for a manual task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ManualTaskId(Uuid);

impl ManualTaskId {
    /// Wraps a persisted task UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }
    /// Returns the underlying UUID.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

/// Priority of a manually created task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPriority {
    /// Optional or low-urgency work.
    Low,
    /// Normal academic work.
    Normal,
    /// High-priority work.
    High,
}

impl TaskPriority {
    /// Stable database representation.
    #[must_use]
    pub const fn as_i16(self) -> i16 {
        match self {
            Self::Low => 1,
            Self::Normal => 2,
            Self::High => 3,
        }
    }
}

/// Validated input for creating a user-owned manual task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualTaskDraft {
    title: String,
    description: Option<String>,
    course_id: Option<CourseId>,
    due_at: Option<DateTime<Utc>>,
    priority: TaskPriority,
}

impl ManualTaskDraft {
    /// Validates a task before it reaches persistence.
    ///
    /// # Errors
    /// Returns an error when title or description exceeds product limits.
    pub fn new(
        title: impl Into<String>,
        description: Option<String>,
        course_id: Option<CourseId>,
        due_at: Option<DateTime<Utc>>,
        priority: TaskPriority,
    ) -> Result<Self, AcademicInputError> {
        let title = title.into().trim().to_owned();
        if title.is_empty() || title.chars().count() > 240 {
            return Err(AcademicInputError::InvalidTitle);
        }
        let description = description
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if description
            .as_ref()
            .is_some_and(|value| value.chars().count() > 12_000)
        {
            return Err(AcademicInputError::DescriptionTooLong);
        }
        Ok(Self {
            title,
            description,
            course_id,
            due_at,
            priority,
        })
    }

    /// Task title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }
    /// Optional description.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
    /// Optional linked course.
    #[must_use]
    pub const fn course_id(&self) -> Option<CourseId> {
        self.course_id
    }
    /// Optional due date/time.
    #[must_use]
    pub const fn due_at(&self) -> Option<DateTime<Utc>> {
        self.due_at
    }
    /// Task priority.
    #[must_use]
    pub const fn priority(&self) -> TaskPriority {
        self.priority
    }
}

/// Calendar event categories supported by the academic core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcademicEventType {
    /// A recurring or one-off class meeting.
    Class,
    /// An exam or assessment session.
    Exam,
    /// An academic deadline.
    Deadline,
    /// A user-created personal event.
    Personal,
    /// Other institution-provided event.
    Other,
}

impl AcademicEventType {
    /// Stable database representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Exam => "exam",
            Self::Deadline => "deadline",
            Self::Personal => "personal",
            Self::Other => "other",
        }
    }
}

/// Validated user-created calendar event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcademicEventDraft {
    title: String,
    description: Option<String>,
    course_id: Option<CourseId>,
    event_type: AcademicEventType,
    starts_at: DateTime<Utc>,
    ends_at: Option<DateTime<Utc>>,
    all_day: bool,
    location: Option<String>,
}

impl AcademicEventDraft {
    /// Validates a manual calendar event.
    ///
    /// # Errors
    /// Returns an error for invalid text or an end before the start.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        title: impl Into<String>,
        description: Option<String>,
        course_id: Option<CourseId>,
        event_type: AcademicEventType,
        starts_at: DateTime<Utc>,
        ends_at: Option<DateTime<Utc>>,
        all_day: bool,
        location: Option<String>,
    ) -> Result<Self, AcademicInputError> {
        let title = title.into().trim().to_owned();
        if title.is_empty() || title.chars().count() > 240 {
            return Err(AcademicInputError::InvalidTitle);
        }
        if ends_at.is_some_and(|end| end < starts_at) {
            return Err(AcademicInputError::InvalidEventRange);
        }
        let description = clean_optional(description, 12_000)?;
        let location = clean_optional(location, 240)?;
        Ok(Self {
            title,
            description,
            course_id,
            event_type,
            starts_at,
            ends_at,
            all_day,
            location,
        })
    }

    /// Event title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }
    /// Optional description.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }
    /// Optional linked course.
    #[must_use]
    pub const fn course_id(&self) -> Option<CourseId> {
        self.course_id
    }
    /// Event category.
    #[must_use]
    pub const fn event_type(&self) -> AcademicEventType {
        self.event_type
    }
    /// Start instant.
    #[must_use]
    pub const fn starts_at(&self) -> DateTime<Utc> {
        self.starts_at
    }
    /// Optional end instant.
    #[must_use]
    pub const fn ends_at(&self) -> Option<DateTime<Utc>> {
        self.ends_at
    }
    /// Whether the event is all-day.
    #[must_use]
    pub const fn all_day(&self) -> bool {
        self.all_day
    }
    /// Optional location.
    #[must_use]
    pub fn location(&self) -> Option<&str> {
        self.location.as_deref()
    }
}

/// Validation failures for academic user input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcademicInputError {
    /// Title is empty or too long.
    InvalidTitle,
    /// Description or location exceeds its limit.
    DescriptionTooLong,
    /// Event end precedes its start.
    InvalidEventRange,
}

impl std::fmt::Display for AcademicInputError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidTitle => "title must contain 1 to 240 characters",
            Self::DescriptionTooLong => "optional text exceeds its allowed length",
            Self::InvalidEventRange => "event end must not precede its start",
        })
    }
}

impl std::error::Error for AcademicInputError {}

fn clean_optional(
    value: Option<String>,
    maximum: usize,
) -> Result<Option<String>, AcademicInputError> {
    let value = value
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty());
    if value
        .as_ref()
        .is_some_and(|item| item.chars().count() > maximum)
    {
        return Err(AcademicInputError::DescriptionTooLong);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::{
        AcademicEventDraft, AcademicEventType, AcademicInputError, CourseId, ManualTaskDraft,
        TaskPriority,
    };
    use chrono::{Duration, Utc};

    #[test]
    fn manual_task_input_is_trimmed_and_validated() {
        let task = ManualTaskDraft::new(
            "  Review lecture  ",
            Some("  chapter 2 ".into()),
            None,
            None,
            TaskPriority::High,
        )
        .expect("valid task");
        assert_eq!(task.title(), "Review lecture");
        assert_eq!(task.description(), Some("chapter 2"));
        assert_eq!(task.priority().as_i16(), 3);
        assert_eq!(
            ManualTaskDraft::new("   ", None, None, None, TaskPriority::Normal).unwrap_err(),
            AcademicInputError::InvalidTitle
        );
    }

    #[test]
    fn calendar_event_rejects_end_before_start_and_keeps_course_link() {
        let start = Utc::now();
        let course = CourseId::from_uuid(uuid::Uuid::new_v4());
        let event = AcademicEventDraft::new(
            "Exam",
            None,
            Some(course),
            AcademicEventType::Exam,
            start,
            Some(start + Duration::hours(2)),
            false,
            None,
        )
        .expect("valid event");
        assert_eq!(event.course_id(), Some(course));
        assert_eq!(event.event_type().as_str(), "exam");
        assert_eq!(
            AcademicEventDraft::new(
                "Exam",
                None,
                None,
                AcademicEventType::Exam,
                start,
                Some(start - Duration::seconds(1)),
                false,
                None
            )
            .unwrap_err(),
            AcademicInputError::InvalidEventRange
        );
    }
}
