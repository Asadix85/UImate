# Phase 5 progress report — Academic core

Date: 2027-01-01  
Implementation branch: `phase-4.1/worker-and-academic-core`

## Implemented foundations

- Canonical per-user course projections with source identity separated from UImate UUIDs.
- Imported assignment projections with due time, publication time and lifecycle status.
- Announcement projections with publication time and source revision.
- Calendar event projections for classes, exams, deadlines, personal events and other events.
- Manual tasks with optional course link, due time, priority and completion state.
- Manual calendar event creation with optional course, date range, all-day flag and location.
- Unified chronological dashboard feed across assignments, manual tasks, calendar events and announcements.
- Manual task creation/completion and calendar event creation append change-feed entries in the same transaction.
- Forced RLS on all academic tables and composite ownership foreign keys for course/account links.
- Application-level validation trims titles and optional text, enforces text limits and rejects invalid event time ranges.
- Synthetic PostgreSQL integration coverage exercises course listing, task creation/completion idempotency, event creation, mixed feed retrieval and cross-user read/write denial.

## Important design boundaries

- Imported source IDs are not UImate primary keys.
- Manual tasks/events do not require an LMS connector account.
- Imported assignments and announcements remain linked to their source connector account.
- All tenant-owned access uses the ordinary runtime pool and transaction-local user context; the academic repository does not bypass RLS.
- Change-feed entries are appended atomically with the user action.
- API routes are not exposed yet. Authentication/session middleware is still incomplete in Phase 3; exposing academic endpoints before that would create an unsafe unauthenticated surface.

## Not yet implemented

- Projection/upsert from generic connector snapshots into the canonical academic tables.
- Authenticated HTTP routes, OpenAPI schemas, pagination, filters and mutation endpoints.
- Frontend course, assignment, task, calendar, announcement and change-feed journeys.
- Browser tests, responsive review, RTL/LTR visual review and accessibility audit.
- Data-retention, deletion and export workflows.
- Live University of Isfahan LMS integration; the vendor/API/authentication contract remains unverified.

## Verification boundary

The Phase 5 schema and application/persistence foundations are implemented. The PostgreSQL integration suite passed on the current PR head. CI [53177654426](https://github.com/Asadix85/UImate/actions/runs/53177654426) passed Rust formatting, Clippy, Rust tests, PostgreSQL migration/RLS integration tests, frontend typecheck/build and pnpm audit. Security [53177654387](https://github.com/Asadix85/UImate/actions/runs/53177654387) passed Gitleaks and cargo-audit. No real student data, LMS credentials or production database were used.
