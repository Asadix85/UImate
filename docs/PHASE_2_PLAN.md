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
- Define use cases for user creation, session lifecycle, external identity linking/unlinking, role lookup, and audit recording.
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
