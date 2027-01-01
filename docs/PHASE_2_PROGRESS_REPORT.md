# Phase 2 progress report — Identity and tenant safety

Date: 2027-01-01
Branch: `phase-2.1/session-lifecycle` (built on Phase 2)
Base Phase 2 PR: [#3](https://github.com/Asadix85/UImate/pull/3)
Session lifecycle Draft PR: [#4](https://github.com/Asadix85/UImate/pull/4)

## Implemented

- Provider-neutral UImate user, profile, external identity, session, account-link challenge, role assignment, and audit event schema.
- Database constraints for provider uniqueness, one identity per provider per user, session token hash size, expiry, rotation lineage, challenge hash size, and audit metadata shape/size.
- Transaction-local `app.user_id` helper.
- Forced PostgreSQL RLS policies on user-owned tables.
- Read-only role assignment and audit policies for ordinary user-scoped access; role grants and audit writes are reserved for privileged paths.
- Column-level session update grants in the non-superuser test role: users can update revocation/last-seen fields but cannot extend session expiry or alter token hashes.
- Rust domain primitives for typed IDs, provider-key validation and user authentication lifecycle.
- Provider-neutral session application use cases for creation, atomic rotation, current-session logout and revoke-all.
- PostgreSQL session adapter with transaction-local tenant context, active-user checks, atomic conditional predecessor revocation, successor lineage, and SHA-256 digests computed inside PostgreSQL.
- Cryptographically unpredictable opaque tokens built from four OS-random UUIDv4 values; token values are redacted from Debug output.
- Unit tests for lifecycle transitions, concurrent refresh winner semantics, invalid inputs and secret redaction.
- PostgreSQL integration coverage through a direct non-superuser login: digest-only token storage, cross-user rotation denial, concurrent refresh with exactly one winner, logout, revoke-all, and suspended-user denial.

## Verified

Session lifecycle PR #4 checks (latest head):
- CI [53158254757](https://github.com/Asadix85/UImate/actions/runs/53158254757): passed Rust formatting, Clippy, unit tests, PostgreSQL migrations/RLS and real session-adapter integration tests; frontend typecheck/build and pnpm audit passed.
- Security [53158254735](https://github.com/Asadix85/UImate/actions/runs/53158254735): passed Gitleaks and cargo-audit.

Latest Phase 2 base PR checks:
- Rust formatting — passed.
- Clippy with warnings denied — passed.
- Rust workspace tests — passed.
- Fresh PostgreSQL migration and RLS integration tests — passed.
- Non-superuser RLS test proves owner-only reads, cross-user update filtering, cross-user insert denial, missing-context default deny, no self-admin grant, no forged audit insert, and session-expiry column restriction.
- Frozen pnpm install, TypeScript check and Vite production build — passed.
- pnpm production dependency audit — passed.
- Gitleaks and Rust cargo-audit — passed.

## Still outstanding

- Session lookup/authentication middleware and versioned identity API endpoints (deferred until sign-in/recovery policy is approved).
- Account-link challenge creation/consumption service and replay/concurrency tests.
- External identity link/unlink use cases and verified Telegram callback adapter.
- Privileged role grant/revoke workflow and dedicated audit-writer adapter.
- Runtime database role provisioning and least-privilege grants for deployment environments.
- Identity API endpoints and final OpenAPI contract.
- Product-owner decisions on passkey/password/SSO, account recovery, session TTL, support access, retention and first institution.

## Current implementation limits

- The session lifetime is injected through configuration; no default TTL or refresh cadence has been selected.
- Session creation assumes an already authenticated UImate user. Password/passkey/SSO and recovery are not implemented.
- The adapter expects a non-superuser runtime pool with the documented least-privilege grants. Production role provisioning is not included.
- PostgreSQL computes SHA-256 over the raw token inside the insert/update query; only the 32-byte digest is stored.
- Application unit tests use an in-memory repository; separate PostgreSQL integration tests exercise the adapter through a non-superuser runtime login and verify RLS, digest storage and concurrent rotation. Production database-role provisioning is still outstanding.

## Safety boundary

No real Telegram account, university credentials, legacy data, or production database was used. No production roles or infrastructure were changed. The migration and RLS test use synthetic users and a disposable PostgreSQL service database.
