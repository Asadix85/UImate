# Phase 2 plan — Identity and tenant safety

## Goal

Build a secure UImate identity boundary before connecting any LMS account or storing academic data.

## Workstreams

### 2.1 Domain contract
- [x] Review identity glossary, ERD and schema invariants.
- [x] Keep authentication provider details behind application ports.
- [x] Typed user, session, external-identity and challenge identifiers.

### 2.2 PostgreSQL identity schema
- [x] Add identity tables and constraints from docs/domain/PHASE_2_SCHEMA.md.
- [x] Add transaction-local current-user context and forced RLS policies.
- [x] Separate migration-owner and runtime privileges in the schema/test setup.
- [x] Restrict the RLS context helper from PUBLIC execution; explicitly grant it to approved runtime roles.
- Production role provisioning is documented but intentionally not executed in this phase.

### 2.3 Domain and application layer
- [x] Provider-neutral session creation, rotation, logout and revoke-all use cases.
- [x] PostgreSQL session repository and secure opaque token issuer.
- [x] Provider-neutral one-time account-link challenge issue/consume and external identity link/unlink use cases.
- [x] User-scoped active role lookup through the ordinary RLS runtime pool.
- [x] Privileged role grant/revoke use cases through a separate security-operator adapter.
- [x] Append-only audit event contract and dedicated INSERT-only audit-writer adapter.
- [ ] User registration/bootstrap flow; belongs with the approved primary-authentication design in Phase 3.
- Keep HTTP, SQLx and Telegram-specific logic in adapters.

### 2.4 Security tests
- [x] Prove cross-user denial with non-superuser database roles.
- [x] Prove account-link challenge digest-only storage, expiry, supersession, one-time consumption, replay denial and provider-subject uniqueness.
- [x] Prove concurrent account-link callbacks have one winner.
- [x] Prove session digest-only storage, rotation, logout, revoke-all and suspended-user denial.
- [x] Prove user-scoped role lookup is isolated by RLS.
- [x] Prove audit-writer INSERT-only access and ordinary-runtime audit-write denial.
- [x] Prove role grant/revoke authorization, self-modification denial, inactive-target denial, same-transaction audit and concurrent administrator-revocation safety.

### 2.5 API contract
- Identity/session HTTP endpoints are intentionally deferred until primary sign-in, recovery and session policy are approved.
- Provider callback handlers must remain separate from ordinary user endpoints.
- Existing OpenAPI remains limited to the implemented health/readiness surface; do not invent an identity API contract before the product decisions.

## Session lifecycle implementation slice

Branch: `phase-2.1/session-lifecycle`

- Session lifetime is injected as configuration; no product default is chosen.
- Rotation is one transaction: conditional predecessor revocation followed by successor insertion. A failed insert rolls back the revocation.
- Concurrent refreshes serialize on the predecessor row; only one request can rotate it.
- Every repository operation sets `app.user_id` transaction-locally.
- PostgreSQL stores SHA-256 token digests only; raw bearer values are returned once to the transport boundary.
- CI run [53158254757](https://github.com/Asadix85/UImate/actions/runs/53158254757) and Security run [53158254735](https://github.com/Asadix85/UImate/actions/runs/53158254735) passed.

## Account linking, audit and privileged roles implementation slice

Branch: `phase-2.2/account-linking-and-security`  
Draft PR: [#5](https://github.com/Asadix85/UImate/pull/5)

- Challenge values are CSPRNG-backed and only SHA-256 digests are stored.
- A new challenge supersedes pending challenges for the same user/provider.
- Provider proof verification is an application port; a concrete Telegram verifier is not included.
- Challenge consumption and external identity insertion are atomic; replay, expiry, cross-user and provider-subject uniqueness cases are tested.
- User-scoped link/unlink and role lookup use the ordinary RLS pool. Unlinking the final external identity is conservatively blocked until the sign-in model is approved.
- Audit metadata must be a JSON object, is size-limited, rejects common sensitive key names recursively, and is redacted from Debug output.
- The audit-writer login is INSERT-only. The security-operator login has BYPASSRLS but narrow table/column grants and is never used by ordinary request repositories.
- Role mutations recheck an active admin actor, reject self-modification, require an active target, audit in the same transaction and serialize administrator mutations.
- CI [53164973006](https://github.com/Asadix85/UImate/actions/runs/53164973006) and Security [53164973011](https://github.com/Asadix85/UImate/actions/runs/53164973011) passed after the role-query slice.
- Latest focused verification after additional authorization tests: CI [53164973006](https://github.com/Asadix85/UImate/actions/runs/53164973006) and Security [53164973011](https://github.com/Asadix85/UImate/actions/runs/53164973011). Re-run checks for the latest branch head before merge.

## Decisions still required before production authentication

- Primary sign-in: passkey/WebAuthn, password, university SSO or an approved combination.
- Account recovery and lost-authenticator process.
- Session lifetime, idle timeout and refresh strategy.
- First institution and institutional account proof flow.
- Telegram's role: linked channel, Mini App bootstrap or approved sign-in provider.
- Whether support access/impersonation is needed.
- Retention, account deletion and LMS credential policy.

## Exit criteria

- Domain invariants and schema are documented and implemented as migrations.
- RLS is active on user-owned tables and non-superuser tests prove cross-user and missing-context denial.
- Session lifecycle and account-link challenge tests pass.
- Link/unlink, role lookup, privileged role mutation and audit-writer boundaries are implemented and tested.
- CI, security checks and security documentation pass for the final branch head.
- Production role provisioning is documented, but requires a separate operator review/staging exercise.
- Identity HTTP endpoints remain deferred until the product-owner decisions above are approved.
- No real LMS credential, Telegram account or legacy user data is used.
