-- Phase 5: canonical academic projections and user-created work.
-- All imported source identifiers remain separate from UImate UUIDs.

CREATE TABLE app.academic_courses (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_account_id uuid NOT NULL REFERENCES app.user_connector_accounts(id) ON DELETE RESTRICT,
    source_external_id text NOT NULL CHECK (length(source_external_id) BETWEEN 1 AND 255),
    course_code text CHECK (course_code IS NULL OR length(course_code) <= 80),
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 240),
    term_label text CHECK (term_label IS NULL OR length(term_label) <= 120),
    instructor_name text CHECK (instructor_name IS NULL OR length(instructor_name) <= 200),
    starts_on date,
    ends_on date,
    source_revision text CHECK (source_revision IS NULL OR length(source_revision) <= 255),
    source_payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(source_payload) = 'object')
        CHECK (octet_length(source_payload::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (starts_on IS NULL OR ends_on IS NULL OR starts_on <= ends_on),
    UNIQUE (user_id, id),
    UNIQUE (connector_account_id, source_external_id),
    FOREIGN KEY (user_id, connector_account_id)
        REFERENCES app.user_connector_accounts(user_id, id)
);

CREATE INDEX academic_courses_by_user_idx
    ON app.academic_courses(user_id, title);

CREATE TABLE app.academic_assignments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_account_id uuid REFERENCES app.user_connector_accounts(id) ON DELETE RESTRICT,
    course_id uuid,
    source_external_id text,
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 240),
    description text CHECK (description IS NULL OR length(description) <= 12000),
    due_at timestamptz,
    published_at timestamptz,
    status text NOT NULL DEFAULT 'open'
        CHECK (status IN ('open', 'completed', 'cancelled')),
    is_manual boolean NOT NULL DEFAULT false,
    source_revision text CHECK (source_revision IS NULL OR length(source_revision) <= 255),
    source_payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(source_payload) = 'object')
        CHECK (octet_length(source_payload::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((is_manual AND connector_account_id IS NULL AND source_external_id IS NULL)
        OR (NOT is_manual AND connector_account_id IS NOT NULL AND source_external_id IS NOT NULL)),
    UNIQUE (user_id, id),
    FOREIGN KEY (user_id, connector_account_id)
        REFERENCES app.user_connector_accounts(user_id, id),
    FOREIGN KEY (user_id, course_id)
        REFERENCES app.academic_courses(user_id, id)
);
CREATE UNIQUE INDEX academic_assignments_source_unique
    ON app.academic_assignments(connector_account_id, source_external_id)
    WHERE source_external_id IS NOT NULL;
CREATE INDEX academic_assignments_due_idx
    ON app.academic_assignments(user_id, due_at)
    WHERE status = 'open';

CREATE TABLE app.manual_tasks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    course_id uuid,
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 240),
    description text CHECK (description IS NULL OR length(description) <= 12000),
    due_at timestamptz,
    priority smallint NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
    completed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, id),
    FOREIGN KEY (user_id, course_id)
        REFERENCES app.academic_courses(user_id, id)
);
CREATE INDEX manual_tasks_open_due_idx
    ON app.manual_tasks(user_id, due_at)
    WHERE completed_at IS NULL;

CREATE TABLE app.academic_announcements (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_account_id uuid NOT NULL REFERENCES app.user_connector_accounts(id) ON DELETE RESTRICT,
    course_id uuid,
    source_external_id text NOT NULL CHECK (length(source_external_id) BETWEEN 1 AND 255),
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 240),
    body text CHECK (body IS NULL OR length(body) <= 20000),
    published_at timestamptz,
    source_revision text CHECK (source_revision IS NULL OR length(source_revision) <= 255),
    source_payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(source_payload) = 'object')
        CHECK (octet_length(source_payload::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, id),
    UNIQUE (connector_account_id, source_external_id),
    FOREIGN KEY (user_id, connector_account_id)
        REFERENCES app.user_connector_accounts(user_id, id),
    FOREIGN KEY (user_id, course_id)
        REFERENCES app.academic_courses(user_id, id)
);
CREATE INDEX academic_announcements_recent_idx
    ON app.academic_announcements(user_id, published_at DESC NULLS LAST);

CREATE TABLE app.academic_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    connector_account_id uuid REFERENCES app.user_connector_accounts(id) ON DELETE RESTRICT,
    course_id uuid,
    source_external_id text,
    event_type text NOT NULL
        CHECK (event_type IN ('class', 'exam', 'deadline', 'personal', 'other')),
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 240),
    description text CHECK (description IS NULL OR length(description) <= 12000),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz,
    all_day boolean NOT NULL DEFAULT false,
    location text CHECK (location IS NULL OR length(location) <= 240),
    is_manual boolean NOT NULL DEFAULT false,
    source_revision text CHECK (source_revision IS NULL OR length(source_revision) <= 255),
    source_payload jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(source_payload) = 'object')
        CHECK (octet_length(source_payload::text) <= 65536),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK (ends_at IS NULL OR ends_at >= starts_at),
    CHECK ((is_manual AND connector_account_id IS NULL AND source_external_id IS NULL)
        OR (NOT is_manual AND connector_account_id IS NOT NULL AND source_external_id IS NOT NULL)),
    UNIQUE (user_id, id),
    FOREIGN KEY (user_id, connector_account_id)
        REFERENCES app.user_connector_accounts(user_id, id),
    FOREIGN KEY (user_id, course_id)
        REFERENCES app.academic_courses(user_id, id)
);
CREATE UNIQUE INDEX academic_events_source_unique
    ON app.academic_events(connector_account_id, source_external_id)
    WHERE source_external_id IS NOT NULL;
CREATE INDEX academic_events_calendar_idx
    ON app.academic_events(user_id, starts_at);

CREATE TABLE app.academic_change_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
    entity_type text NOT NULL
        CHECK (entity_type IN ('course', 'assignment', 'announcement', 'event', 'manual_task')),
    entity_id uuid NOT NULL,
    action text NOT NULL
        CHECK (action IN ('created', 'updated', 'completed', 'cancelled', 'deleted')),
    occurred_at timestamptz NOT NULL DEFAULT now(),
    summary text CHECK (summary IS NULL OR length(summary) <= 240),
    metadata jsonb NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(metadata) = 'object')
        CHECK (octet_length(metadata::text) <= 4096)
);
CREATE INDEX academic_change_feed_idx
    ON app.academic_change_events(user_id, occurred_at DESC, id DESC);

-- Every academic table is user-owned and default-deny without transaction-local context.
ALTER TABLE app.academic_courses ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.academic_courses FORCE ROW LEVEL SECURITY;
CREATE POLICY academic_courses_owner_all ON app.academic_courses
    USING (user_id = app.current_user_id()) WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.academic_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.academic_assignments FORCE ROW LEVEL SECURITY;
CREATE POLICY academic_assignments_owner_all ON app.academic_assignments
    USING (user_id = app.current_user_id()) WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.manual_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.manual_tasks FORCE ROW LEVEL SECURITY;
CREATE POLICY manual_tasks_owner_all ON app.manual_tasks
    USING (user_id = app.current_user_id()) WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.academic_announcements ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.academic_announcements FORCE ROW LEVEL SECURITY;
CREATE POLICY academic_announcements_owner_all ON app.academic_announcements
    USING (user_id = app.current_user_id()) WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.academic_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.academic_events FORCE ROW LEVEL SECURITY;
CREATE POLICY academic_events_owner_all ON app.academic_events
    USING (user_id = app.current_user_id()) WITH CHECK (user_id = app.current_user_id());

ALTER TABLE app.academic_change_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.academic_change_events FORCE ROW LEVEL SECURITY;
CREATE POLICY academic_change_events_owner_all ON app.academic_change_events
    USING (user_id = app.current_user_id()) WITH CHECK (user_id = app.current_user_id());

REVOKE ALL ON app.academic_courses, app.academic_assignments, app.manual_tasks,
    app.academic_announcements, app.academic_events, app.academic_change_events FROM PUBLIC;
