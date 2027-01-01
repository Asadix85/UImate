# Phase 4 kickoff — Connector and synchronization

Branch: `phase-4/connector-and-sync-foundation` (to be cut from the reviewed Phase 3 implementation branch).

## Goal

Deliver a reliable, restart-safe academic data ingestion pipeline. The first release must support one institution end-to-end without coupling the core domain to one LMS vendor.

## First institution target

University of Isfahan is the initial product target. Its public student communications identify the LMS entry point as https://lms.ui.ac.ir. The underlying LMS product, official API availability, authentication flow, rate limits and permission model have not yet been technically verified. Do not assume Moodle, scrape private endpoints, bypass access controls or use real student credentials during development.

## Implemented foundations

- PostgreSQL durable jobs table with idempotency keys, bounded JSON payloads, leases, attempts, retry scheduling and dead-letter states.
- PostgreSQL job queue adapter with SKIP LOCKED claiming, lease-token ownership, stale-lease recovery and retry/dead-letter transitions.
- Institution and connector configuration tables; client secrets must remain in a managed secret store.
- User-owned connector account, sync run and checkpoint tables with forced RLS and composite ownership foreign keys.
- Provider-neutral connector contract for courses, enrollments, assignments, announcements and schedules.
- Bounded JSON cursors and record payloads; sensitive cursor, upstream account reference and record payload are redacted from Debug output.

## Remaining implementation sequence

1. Verify the university LMS product and official/authorized integration surface using a synthetic institution account or vendor-provided sandbox.
2. Implement one concrete adapter behind the connector contract. Keep authentication material in a secret manager; never store plaintext passwords or raw cookies.
3. Implement transactional sync persistence: normalized record upsert, run counters and checkpoint advancement must commit atomically.
4. Implement the worker handler registry and connector job processor. Handle rate limits, authentication expiry, transient errors and permanent failures separately.
5. Add idempotency constraints for imported records and stable upstream identifiers.
6. Add synthetic fixtures for courses, enrollments, assignments, announcements and schedule changes.
7. Prove worker restart, expired-lease recovery, duplicate job scheduling, partial sync, retry and checkpoint-resume behavior.
8. Add user-visible freshness, re-authentication and sync-failure states in the shared frontend.

## Security constraints

- Every connector operation is scoped to a user-owned connector account.
- Institution configuration is server-managed and allowlisted; users cannot submit arbitrary base URLs or callback URLs.
- Never log credentials, cookies, authorization headers, provider payloads or student identifiers.
- Never use upstream IDs as UImate primary keys.
- Cursor contents are opaque and sensitive; persist only bounded JSON and never log them.
- RLS is defense in depth; explicit ownership checks and cross-user tests remain mandatory.
- Sync writes and checkpoint updates are atomic and idempotent.

## Phase 4 exit criteria

- One authorized institution connector works end-to-end with synthetic or explicitly authorized fixtures.
- Courses, enrollments, assignments, announcements and schedule resources are represented through the normalized contract.
- Durable jobs survive worker restart and reclaim expired leases.
- Duplicate scheduling and replay do not create duplicate academic records.
- Checkpoint and record persistence are atomic.
- RLS and cross-user tests pass for connector accounts, sync runs and checkpoints.
- CI/security checks pass and operational runbooks explain retry, re-authentication and dead-letter recovery.

## Explicitly not claimed

The schema and contract are implemented foundations, not a complete live LMS connector. No live LMS account has been connected, and no production synchronization has run.
