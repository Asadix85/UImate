# Phase 4 progress report — Connector and sync foundations

Date: 2027-01-01  
Implementation branch: `phase-4/worker-runtime-main`  
Current worker PR: [#18](https://github.com/Asadix85/UImate/pull/18)  
Original durable queue foundation: [#7](https://github.com/Asadix85/UImate/pull/7)

## Implemented

- Durable PostgreSQL job queue schema with unique idempotency keys, bounded JSON payloads, attempt limits, run scheduling, lease tokens, lease expiry, completion and dead-letter states.
- Separate enqueue-only job scheduler adapter and worker lease adapter for SKIP LOCKED claim, complete and retry; database roles enforce the separation.
- Expired worker leases can be reclaimed; stale lease tokens cannot complete or retry a job after ownership changes.
- Institution and server-managed connector configuration tables.
- User-owned connector accounts, sync runs, per-resource checkpoints and connector-record snapshots with composite user/account ownership constraints.
- Forced RLS and composite ownership foreign keys across connector accounts, sync runs, checkpoints and records.
- Provider-neutral connector contract for courses, enrollments, assignments, announcements and schedules.
- Opaque bounded cursors, normalized record envelopes, payload size limits and redacted Debug output.
- PostgreSQL sync repository creates/starts runs and commits record upserts, checkpoint advancement and counters atomically.
- Per-account/resource advisory transaction lock serializes concurrent page commits.
- Stable upstream identity uniqueness makes replayed records idempotent.
- Integration test covers first import, replay as unchanged, checkpoint completion, successful run state and cross-user read/write denial.
- Integration test covers job deduplication, claim ownership, completion and dead-lettering.
- Academic core foundations now project courses, assignments, announcements and calendar events into user-owned tables; manual tasks and manual events use validated inputs and append a change-feed entry atomically.
- Phase 5 RLS integration checks verify that academic course reads and manual-task writes cannot cross user boundaries.
- Executable `uimate-worker` host with separate least-privilege job/outbox/audit database pools, structured JSON logs, periodic security outbox dispatch, durable system queue claiming and graceful Ctrl+C shutdown.
- Bounded outbox dispatch job payload parsing with unit tests; unknown job types are retried with a stable error code and eventually dead-lettered rather than silently acknowledged.

## First institution target

University of Isfahan is the initial target. Public university communications identify the LMS entry point as https://lms.ui.ac.ir. The underlying product, API availability, supported authentication and integration terms have not been verified. Do not assume Moodle or build a scraper around undocumented/private endpoints.

The public LMS page could not be inspected through the available web retrieval path. No login or credential was attempted.

## Not yet implemented

- Concrete University of Isfahan LMS adapter.
- Official/authorized API or vendor integration discovery and fixtures.
- [ ] Academic connector job handler registry and actual connector job processor.
- Connector credential/session storage backed by a managed secret store.
- Live sync execution and end-to-end browser journeys.
- Academic domain projections beyond the generic connector-record envelope.
- Production worker deployment, monitoring and dead-letter operations runbook.

## Safety boundary

No real university credentials, student identifiers, production LMS payloads or production database were used. Phase 4 is not complete; this branch contains the durable synchronization foundation and testable contracts only.


## Worker runtime follow-up

- Runtime guide: `docs/PHASE_4_WORKER_RUNTIME.md`.
- No academic sync handler is registered yet, so the worker is not claimed to execute LMS synchronization.

## Verification

- Earlier foundation verification: CI [53174252200](https://github.com/Asadix85/UImate/actions/runs/53174252200) and Security [53174252111](https://github.com/Asadix85/UImate/actions/runs/53174252111) passed.
- Worker runtime verification at code SHA `89dfa5401060cf53815c8bd04950c8918cf9b09b`: CI [53318753075](https://github.com/Asadix85/UImate/actions/runs/53318753075) passed (format, Clippy, workspace tests, PostgreSQL integration and frontend build); Security [53318753172](https://github.com/Asadix85/UImate/actions/runs/53318753172) passed.
