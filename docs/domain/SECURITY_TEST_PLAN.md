# Phase 2 identity and tenant-safety security test plan

## Verified in CI

- Session token digest-only storage, cross-user rotation denial, concurrent rotation with one winner, logout, revoke-all and suspended-user denial.
- Account-link challenge digest-only storage, cross-user denial, expiry, supersession, one-time consumption under concurrency, replay denial and provider-subject uniqueness conflict.
- External identity unlinking is user-scoped and refuses to remove the final external identity under the current conservative policy.
- User-scoped active role lookup is constrained by RLS.
- Ordinary runtime cannot write audit events or mutate privileged roles.
- Dedicated audit writer can append but cannot read, update or delete audit history.
- Security operator can perform role changes only after active-admin authorization; self-modification and inactive targets are denied.
- Successful role changes and audit rows commit in the same transaction.
- Concurrent mutual administrator revocation leaves one active administrator.
- PostgreSQL RLS tests run with non-superuser, non-BYPASSRLS logins; integration tests are serialized with transaction-scoped advisory locks.

## Required before Phase 3 production authentication

### Primary authentication and sessions
- Missing, malformed, expired, revoked or rotated-away sessions are rejected.
- A valid session resolves exactly one active UImate user.
- Session validation middleware derives user identity only from server-side verified session state.
- Session rotation, logout and revoke-all behavior is enforced at the HTTP boundary.
- Raw session tokens never appear in database rows, logs, traces or error responses.
- Approved absolute lifetime, idle timeout and refresh policy are implemented.

### External identity linking
- A concrete provider adapter validates signature, issuer, audience, freshness and exact challenge binding.
- Telegram initData is verified server-side; stale auth_date, invalid signatures, replay and mismatched challenge/provider fail closed.
- A Telegram ID supplied only in JSON/body/query parameters is never accepted as proof.
- Provider subject conflicts do not reveal the owner account.
- Unlink policy reflects the approved primary-auth and recovery model; current last-external-identity protection is only an interim guard.

### Authorization and audit
- Every privileged action records actor, action, target, outcome, request ID and sanitized metadata.
- Session and account-link lifecycle audit events are delivered through a transactional outbox/dispatcher before production rollout.
- Support access is denied unless a specific approved support policy exists.
- Rate limits and abuse controls cover sign-in, recovery, challenge issuance and provider callbacks.

## PostgreSQL and database-role checks

- With user A context, reads return only A's rows.
- With user A context, updates/deletes affect only A's rows.
- Inserts carrying user B's ID are rejected.
- With no app.user_id context, user-owned reads return no rows and writes are denied.
- Pooled connections do not inherit the prior transaction's user context.
- Runtime cannot alter session expiry/token hashes or challenge hashes/expiry.
- Audit writer has INSERT only; security operator has only documented role/audit grants and no session/profile/LMS access.
- Run the role-provisioning and first-admin scripts in disposable staging and verify actual grants before production use.

## Privacy and telemetry

- Audit metadata must be a JSON object, size-limited, and rejects common sensitive key names recursively.
- Audit event Debug output redacts target identifiers and metadata; provider subjects and challenge secrets are redacted from Debug output.
- Callers remain responsible for not placing secrets or personal data under innocuous metadata keys.
- Raw cookies, authorization values, Telegram initData, challenge values and session tokens must never be logged.
- Provider subjects are not metric labels.
- Account export/deletion behavior is tested once retention policy is approved.

## Test-data rules

Use synthetic UUIDs and fake provider subjects only. Never use real Telegram accounts, university credentials, student numbers, cookies, tokens or real LMS payloads in automated tests.
