# ADR 0010 — Canonical academic projections and user-owned manual work

- Status: Accepted implementation direction
- Date: 2027-01-01

## Context

The connector layer stores provider-neutral source snapshots. User-facing academic workflows need stable internal identities, efficient queries, and a common representation across institutions. Manual tasks and personal calendar events must remain useful even when a user has not connected an LMS account.

## Decision

1. Keep connector snapshots as the source-ingestion boundary and project normalized records into canonical academic tables.
2. Use UImate UUIDs for internal course, assignment, announcement and event identifiers. Store provider identifiers separately and scope uniqueness to the connector account.
3. Keep user-created manual tasks and personal events independent from LMS connector accounts.
4. Use composite user/entity foreign keys for user-owned relationships, and forced RLS with transaction-local user context for every academic table.
5. Append academic change-feed entries in the same transaction as manual user mutations.
6. Expose academic HTTP routes only after the Phase 3 authenticated session middleware and authorization boundary are complete.
7. Preserve UTC timestamps in persistence and localize only at the presentation boundary.

## Consequences

- Multiple institutions/connectors can map into the same academic domain contract without exposing provider IDs as public identifiers.
- Dashboard and calendar queries can use canonical indexed projections rather than repeatedly parsing raw connector payloads.
- Manual work remains available independently of the LMS connection lifecycle, subject to the API being online.
- Projection jobs must be idempotent and reconcile source updates/deletions explicitly.
- RLS and explicit ownership tests are required for every new academic operation.
- Phase 5 still requires authenticated API contracts, frontend journeys, import projection, browser tests and accessibility review before its exit gate.
