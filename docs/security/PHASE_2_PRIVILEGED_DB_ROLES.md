# PostgreSQL runtime and worker roles

## Separation

| Login | RLS behavior | Granted access | Must not be used for |
|---|---|---|---|
| `uimate_runtime` | Normal RLS; NOBYPASSRLS | User-scoped identity, session, passkey, recovery and connector operations; reads server-managed institution configuration | Audit-history writes, role mutation, migrations |
| `uimate_audit_writer` | RLS enforced | INSERT on `app.audit_events` and `app.audit_delivery_receipts` only | Reads, updates, deletes, user data, RLS bypass |
| `uimate_security_operator` | BYPASSRLS, tightly constrained grants | Role-management reads/writes and direct same-transaction role audit inserts | Sessions, profiles, external identities, LMS data, DDL |
| `uimate_outbox_worker` | NOBYPASSRLS | SELECT outbox/jobs; UPDATE only delivery/lease state columns | Inserting event payloads, audit history, user academic data |
| `uimate_job_scheduler` | NOBYPASSRLS | INSERT durable jobs; read id/dedupe key; update dedupe key for idempotent enqueue | Claiming jobs, reading payloads, user data, audit history |

The security-operator role is deliberately powerful because it bypasses RLS. Its narrow table/column grants are essential. Never grant membership in this role to the ordinary runtime login, and never expose its credentials to end users or client code.

## Provisioning

1. Apply all migrations using the separate migration-owner connection.
2. Generate five distinct strong passwords in a secret manager.
3. Inject the secrets as environment variables:
   - `UIMATE_RUNTIME_PASSWORD`
   - `UIMATE_AUDIT_WRITER_PASSWORD`
   - `UIMATE_SECURITY_OPERATOR_PASSWORD`
   - `UIMATE_OUTBOX_WORKER_PASSWORD`
   - `UIMATE_JOB_SCHEDULER_PASSWORD`
4. Run `infra/ops/provision-identity-roles.sql` as a database administrator. The script reads secrets with psql `\\getenv`, creates or resets role attributes/passwords, revokes previous table grants and applies explicit least-privilege grants.
5. Store separate connection URLs in the server secret manager:
   - `DATABASE_URL` for `uimate_runtime`
   - `DATABASE_URL_SECURITY_OPERATOR` for `uimate_security_operator`
   - `OUTBOX_DATABASE_URL` for `uimate_outbox_worker`
   - `AUDIT_DATABASE_URL` for `uimate_audit_writer`
   - `JOB_SCHEDULER_DATABASE_URL` for `uimate_job_scheduler`
6. Construct separate pools for each adapter. The outbox worker must never receive the security-operator pool. The job scheduler must not receive the worker lease pool.
7. Bootstrap the first active administrator once using `infra/ops/bootstrap-first-admin.sql`. The script refuses to run if an active admin already exists or the target user is inactive, and inserts the bootstrap audit event in the same transaction.
8. Verify grants in the target environment before enabling any identity or connector endpoint.

## Important controls

- The audit writer can append audit rows and idempotency receipts, but cannot read audit history or mutate outbox state.
- Receipt insertion and audit insertion happen in one audit-database transaction. The receipt table has no RLS and grants INSERT only; the audit writer does not need SELECT or RLS bypass.
- Privileged role mutations retain a direct append-only audit insert in the same transaction as the role mutation.
- The security operator has BYPASSRLS but only the listed grants. The role-management adapter rechecks an active admin actor, rejects self-modification, requires an active target and writes audit in the same transaction.
- Admin rows are locked before checking the actor to serialize concurrent role mutations.
- Runtime user context is transaction-local. The helper function is not executable by PUBLIC; approved runtime and synthetic test roles receive explicit EXECUTE grants.
- Outbox worker can update only available_at, attempts, locked_at, lease_token, delivered_at, dead_lettered_at and last_error_code on the outbox. It cannot change event content.
- Job scheduler can enqueue jobs but cannot claim or complete them. Worker can claim/complete jobs but does not have the scheduler's INSERT privilege.
- Role passwords in CI are synthetic and disposable. No production credentials or roles were created.

## Verification boundary

CI creates isolated test logins and verifies the adapter contracts against PostgreSQL 17. It does not execute the psql provisioning scripts against a production-like managed database, deploy secrets, or perform a production bootstrap. An operator must review and test those operational steps in a disposable staging database before deployment.

The current Axum bootstrap does not yet load all five database URLs or wire the authentication and connector handlers. Do not assume production deployment is configured.


## Session lookup boundary (Phase 3.3)

- The runtime cannot identify a user from an opaque session token while RLS is still default-deny. It must call `app.resolve_session(text)` before setting `app.user_id`.
- The resolver is SECURITY DEFINER, has a fixed `search_path`, returns only session ID, user ID and expiry, and rejects revoked/expired sessions and inactive users.
- Its owner `uimate_auth_lookup` is a NOLOGIN, non-superuser, BYPASSRLS role with SELECT on only `app.users` and `app.user_sessions`. The ordinary runtime role gets EXECUTE on the function only and is never granted membership in the owner role.
- The CI PostgreSQL integration test proves direct pre-context reads return no rows while the narrowly scoped resolver returns only valid principals.
