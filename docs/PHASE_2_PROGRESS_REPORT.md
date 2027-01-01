# Phase 2 progress report — Identity and tenant safety

Date: 2027-01-01
Branch: `phase-2/identity-and-tenant-safety`
Draft PR: [#3](https://github.com/Asadix85/UImate/pull/3)

## Implemented

- Provider-neutral UImate user, profile, external identity, session, account-link challenge, role assignment, and audit event schema.
- Database constraints for provider uniqueness, one identity per provider per user, session token hash size, expiry, rotation lineage, challenge hash size, and audit metadata shape/size.
- Transaction-local `app.user_id` helper.
- Forced PostgreSQL RLS policies on user-owned tables.
- Read-only role assignment and audit policies for ordinary user-scoped access; role grants and audit writes are reserved for privileged paths.
- Column-level session update grants in the non-superuser test role: users can update revocation/last-seen fields but cannot extend session expiry or alter token hashes.
- Rust domain primitives for typed IDs, provider-key validation and user authentication lifecycle.

## Verified

Latest Phase 2 PR checks:
- Rust formatting — passed.
- Clippy with warnings denied — passed.
- Rust workspace tests — passed.
- Fresh PostgreSQL migration and RLS integration tests — passed.
- Non-superuser RLS test proves owner-only reads, cross-user update filtering, cross-user insert denial, missing-context default deny, no self-admin grant, no forged audit insert, and session-expiry column restriction.
- Frozen pnpm install, TypeScript check and Vite production build — passed.
- pnpm production dependency audit — passed.
- Gitleaks and Rust cargo-audit — passed.

## Still outstanding

- Full session creation, rotation, logout and revoke-all application use cases.
- Account-link challenge creation/consumption service and replay/concurrency tests.
- External identity link/unlink use cases and verified Telegram callback adapter.
- Privileged role grant/revoke workflow and dedicated audit-writer adapter.
- Runtime database role provisioning and least-privilege grants for deployment environments.
- Identity API endpoints and final OpenAPI contract.
- Product-owner decisions on passkey/password/SSO, account recovery, session TTL, support access, retention and first institution.

## Safety boundary

No real Telegram account, university credentials, legacy data, or production database was used. No production roles or infrastructure were changed. The migration and RLS test use synthetic users and a disposable PostgreSQL service database.
