# Phase 2 plan — Identity and tenant safety

## Goal

Build a secure UImate identity boundary before connecting any LMS account or storing academic data.

## Workstreams

### 2.1 Domain contract
- Review the identity glossary and ERD.
- Confirm user, external identity, session, account-link challenge, role, and audit invariants.
- Keep authentication provider details behind an application port.

### 2.2 PostgreSQL identity schema
- Add the identity tables and indexes from docs/domain/PHASE_2_SCHEMA.md.
- Add transaction-local current-user context and RLS policies.
- Separate migration-owner and runtime database privileges in local/test setup.
- Do not create a production role or change production infrastructure in this phase.

### 2.3 Domain and application layer
- Add typed IDs and domain invariants.
- [x] Define provider-neutral session creation, rotation, logout and revoke-all use cases.
- [x] Implement the PostgreSQL session repository and secure opaque token issuer.
- [ ] Define use cases for user creation, external identity linking/unlinking, role lookup, and audit recording.
- Keep HTTP, SQLx, and Telegram-specific logic in adapters.

### 2.4 Security tests
- Prove cross-user denial with a non-superuser database role.
- Prove replay/expiry/uniqueness behavior for account-link challenges.
- Prove session revocation and rotation behavior.
- Add authorization tests for privileged roles and audit writes.

### 2.5 API contract
- Add versioned identity endpoints only after the authentication mechanism and recovery flow are approved.
- Keep provider callback handlers separate from ordinary user endpoints.
- Update OpenAPI from the route contract; never accept unverified identity fields.

## Session lifecycle implementation slice

Branch: `phase-2.1/session-lifecycle`

- Session lifetime is injected as configuration; no product default is chosen.
- Rotation is one transaction: conditional predecessor revocation followed by successor insertion. A failed insert rolls back the revocation.
- Concurrent refreshes serialize on the predecessor row; only one request can rotate it.
- Every repository operation sets `app.user_id` transaction-locally. No tenant context is left on a pooled connection.
- PostgreSQL stores SHA-256 token digests only; raw bearer values are returned once to the transport boundary.
- Logout revokes one session; revoke-all revokes all non-revoked sessions for the user.
- CI and PostgreSQL runtime-role integration tests passed on PR #4 (CI run 53158076522; Security run 53158076537). Production role provisioning and API wiring remain outstanding.

## Decisions still required before production authentication

- Passkey/WebAuthn only vs passkey-first with fallback.
- Email identity or university SSO requirements.
- Account recovery and lost-authenticator process.
- Session lifetime, idle timeout, and refresh strategy.
- First institution and institutional account proof flow.
- Whether support access/impersonation is needed.
- Retention and account deletion policy.

## Exit criteria

- Domain invariants and schema are documented and implemented as migrations.
- RLS is active on user-owned tables and tests run as a non-superuser role.
- Cross-user reads/writes and missing-context access are denied.
- Session lifecycle tests pass.
- Account-link challenge expiry, one-time consumption, uniqueness, and replay tests pass.
- Privileged role assignment and audit mutation are protected.
- CI, OpenAPI, and security docs are updated.
- No real LMS credential, Telegram account, or legacy user data is used.
