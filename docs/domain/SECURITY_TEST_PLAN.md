# Phase 2 identity and tenant-safety test plan

## Authentication and session tests

- A missing, malformed, expired, revoked, or rotated-away session is rejected.
- A valid session resolves exactly one active UImate user.
- Session rotation revokes the predecessor and creates a successor atomically.
- Logout revokes the current session; revoke-all invalidates every active session for that user.
- Raw session tokens never appear in database rows, logs, traces, or error responses.

## External identity linking

- A valid, fresh server-verified provider proof consumes a matching unexpired challenge exactly once.
- Invalid signatures, stale Telegram auth_date, expired challenges, consumed challenges, and mismatched providers fail closed.
- A Telegram ID supplied only in JSON/body/query parameters is never accepted as proof.
- A provider subject already linked to another user cannot be transferred through the ordinary link flow.
- Concurrent attempts to link the same provider subject produce one winner and a safe conflict for the other.
- Unlinking the only sign-in method is blocked unless another approved method/recovery path remains.

## Authorization and roles

- An ordinary user cannot grant themselves support/admin roles.
- Role grant/revoke requires an authorized actor and records a corresponding audit event.
- Support access is denied unless a specific approved support policy exists.
- Every privileged action records actor, action, target, outcome, request ID, and sanitized metadata.

## PostgreSQL RLS tests

Run tests using a non-superuser, non-BYPASSRLS runtime role.

- With user A context, reads return only A's rows.
- With user A context, updates/deletes affect only A's rows.
- Inserts carrying user B's ID are rejected.
- User B's UUID cannot be used to bypass ownership in single-row or bulk queries.
- With no app.user_id context, user-owned reads return no rows and writes are denied.
- A new transaction on a pooled connection does not inherit the prior transaction's user context.
- Role assignment writes and audit mutation remain denied to the ordinary runtime role.
- RLS is tested alongside service-layer authorization; neither is treated as a substitute for the other.

## Privacy tests

- Logs redact cookie, authorization, Telegram initData, challenge, and session values.
- Audit metadata rejects or redacts secret-like fields and is size-limited.
- Provider subjects are not used as metric labels.
- Account export/deletion behavior is tested once retention policy is approved.

## Test-data rules

Use synthetic UUIDs and fake provider subjects only. Never use real Telegram accounts, university credentials, student numbers, cookies, tokens, or real LMS payloads in automated tests.
