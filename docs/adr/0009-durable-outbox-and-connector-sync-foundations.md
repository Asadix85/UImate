# ADR 0009: Durable security outbox and connector synchronization foundations

- Status: Accepted
- Date: 2027-01-01
- Scope: Security event delivery and academic connector synchronization

## Context

Security lifecycle events must not be lost when an API process exits, and academic synchronization must survive worker restarts, retries and duplicate scheduling. Both workflows need durable PostgreSQL state without introducing Redis or another infrastructure dependency.

## Decisions

1. Asynchronous security-event fan-out uses a transactional PostgreSQL outbox written in the same transaction as the business mutation. Existing privileged role mutations retain their direct append-only audit row in the same transaction; they are not routed through the asynchronous dispatcher.
2. A dedicated worker claims outbox rows with short leases and PostgreSQL SKIP LOCKED. Expired leases can be reclaimed.
3. Audit delivery is idempotent using a unique source-outbox identifier and a separate INSERT-only receipt table. Receipt insertion and audit insertion commit in one transaction; a crash after commit but before outbox acknowledgement cannot create duplicate audit events.
4. Retries use bounded exponential backoff and dead-letter exhausted events. Only stable error codes are persisted; raw database/provider errors are not stored in the outbox.
5. Outbox worker and audit-writer connections are separate. The worker may read/update delivery-state columns only; the audit writer may INSERT audit rows and delivery receipts but cannot read audit history. A separate enqueue-only job scheduler cannot claim jobs.
6. Durable connector jobs use idempotency keys, bounded JSON payloads, leases, attempt limits and dead-letter states in PostgreSQL.
7. Connector adapters implement a provider-neutral contract and return normalized records with opaque cursors. Connector credentials and raw provider payloads must never appear in Debug output or logs.
8. User connector accounts, sync runs and checkpoints are user-owned and protected by forced RLS. Institution and connector configuration is server-managed.
9. No Redis/Kafka is introduced until measured workload demonstrates that PostgreSQL-backed jobs are insufficient.
10. The first connector target is the University of Isfahan LMS, publicly identified at https://lms.ui.ac.ir. Its underlying platform, supported API and authentication contract have not been verified; do not assume Moodle or scrape around access controls. Build the adapter only after authorized technical discovery and synthetic fixtures.

## Consequences

- A separate worker process is provided for security outbox delivery; producer wiring for session, passkey, OIDC and account-link events remains a Phase 3 task.
- Audit rows contain a unique nullable source outbox ID for idempotent delivery.
- The durable job queue and sync schema are shared foundations for Phase 4.
- The first-institution adapter remains blocked on official/authorized interface discovery; no real student credentials are used.
- At-least-once job execution is assumed. Connector writes must be idempotent and checkpoint advancement must commit atomically with imported records.

## Security and operational constraints

- Outbox/job payloads are bounded JSON objects and must not contain credentials, cookies, authorization headers or raw assertions.
- Worker leases are ownership tokens; stale workers cannot complete jobs after a lease has been replaced.
- Database roles are least-privilege and provisioned out-of-band.
- No production database role or secret is provisioned by this ADR.
