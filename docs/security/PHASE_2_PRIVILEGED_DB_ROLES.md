# Phase 2 privileged PostgreSQL roles

## Separation

| Login | RLS behavior | Granted access | Must not be used for |
|---|---|---|---|
| `uimate_runtime` | Normal RLS; NOBYPASSRLS | User-scoped profile, session, identity and challenge operations | Audit writes, role mutation, migrations |
| `uimate_audit_writer` | RLS enforced; INSERT policy only | INSERT into `app.audit_events` | Reads, updates, deletes, user data, RLS bypass |
| `uimate_security_operator` | BYPASSRLS, tightly constrained grants | Read users/roles; insert role assignments/audit; revoke role rows | Sessions, profiles, external identities, LMS data, DDL |

The security-operator role is deliberately powerful because it bypasses RLS. Its narrow table/column grants are therefore essential. Never grant membership in this role to the ordinary runtime login, and never expose its credentials to end users or client code.

## Provisioning

1. Apply all migrations using the separate migration-owner connection.
2. Generate three distinct strong passwords in a secret manager.
3. Inject the three secrets from your secret manager as `UIMATE_RUNTIME_PASSWORD`, `UIMATE_AUDIT_WRITER_PASSWORD` and `UIMATE_SECURITY_OPERATOR_PASSWORD` environment variables, then run `infra/ops/provision-identity-roles.sql` as a database administrator. The script reads them with psql `\\getenv`, creates or resets role attributes/passwords, revokes previous table grants, and applies the explicit least-privilege grants.
4. Store separate connection URLs in the server secret manager:
   - `DATABASE_URL` for `uimate_runtime`
   - `DATABASE_URL_AUDIT_WRITER` for `uimate_audit_writer`
   - `DATABASE_URL_SECURITY_OPERATOR` for `uimate_security_operator`
5. Construct separate pools for each adapter. Do not pass the security-operator pool to ordinary repositories or handlers.
6. Bootstrap the first active administrator once using `infra/ops/bootstrap-first-admin.sql`. The script refuses to run if an active admin already exists or the target user is inactive, and inserts the bootstrap audit event in the same transaction.
7. Verify grants in the target environment before enabling any identity endpoint.

The current Axum bootstrap does not yet load the two privileged connection URLs or wire identity handlers. The adapters and provisioning scripts are ready for a later composition step; do not assume production deployment is configured.

## Important controls

- The audit writer has INSERT only and cannot read or alter audit history.
- Audit INSERT RLS policy is intentionally broad, but no ordinary role receives INSERT on the table. PostgreSQL grants are the actual role boundary.
- The security operator has BYPASSRLS but only the listed grants. The role-management adapter rechecks an active admin actor, rejects self-modification, requires an active target and writes audit in the same transaction.
- Admin rows are locked before checking the actor to serialize concurrent role mutations.
- Runtime user context is transaction-local. The helper function is not executable by PUBLIC; the provisioned runtime and synthetic test roles receive explicit EXECUTE grants.
- Role passwords in CI are synthetic and disposable. No production credentials or roles were created.

## Verification boundary

CI creates isolated test logins and verifies the adapter contracts against PostgreSQL 17. It does not execute the psql provisioning scripts against a production-like managed database, deploy secrets, or perform a production bootstrap. An operator must review and test those operational steps in a disposable staging database before deployment.
