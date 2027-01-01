# Phase 2 progress report — Identity and tenant safety

Date: 2027-01-01  
Implementation branch: `phase-2.2/account-linking-and-security`  
Base Phase 2 PR: [#3](https://github.com/Asadix85/UImate/pull/3)  
Session lifecycle Draft PR: [#4](https://github.com/Asadix85/UImate/pull/4)  
Account linking/security Draft PR: [#5](https://github.com/Asadix85/UImate/pull/5)

## Implemented

- Provider-neutral UImate user, profile, external identity, session, account-link challenge, role assignment and audit event schema.
- Database constraints for provider uniqueness, one identity per provider per user, session token hash size, expiry, rotation lineage, challenge hash size, and audit metadata shape/size.
- Transaction-local `app.user_id` helper; PUBLIC execution revoked and explicit grants required.
- Forced PostgreSQL RLS policies on user-owned tables.
- Typed Rust IDs, provider-key validation and user authentication lifecycle invariant.
- Provider-neutral session use cases for create, atomic rotation, current-session logout and revoke-all.
- PostgreSQL session adapter with active-user checks, transaction-local context, atomic predecessor/successor rotation and SHA-256 token digests.
- CSPRNG-backed opaque session tokens built from four OS-random UUIDv4 values; token Debug output is redacted.
- Provider-neutral account-link challenge issue/consume, verified-provider proof port, external identity link and unlink use cases.
- PostgreSQL account-link adapter stores only SHA-256 challenge digests, supersedes old pending challenges, consumes a challenge atomically with identity insertion, and serializes same-user link/unlink operations with transaction-scoped advisory locks.
- User-scoped active role lookup through the normal RLS runtime pool.
- Privileged role grant/revoke service using a separate security-operator pool; actor authorization, self-modification denial, active-target checks, append-only audit in the same transaction, and serialized administrator revocation.
- Audit event contract and dedicated PostgreSQL INSERT-only audit writer. Metadata must be a JSON object, is bounded, rejects common sensitive key names recursively, and is redacted from Debug output.
- Operational scripts for least-privilege runtime/audit/security roles and one-time first-admin bootstrap.
- ADR 0007, privileged database-role guide and Phase 3 kickoff plan.

## Verified

Latest CI [53164973006](https://github.com/Asadix85/UImate/actions/runs/53164973006):
- Rust formatting and Clippy with warnings denied — passed.
- Rust workspace tests — passed.
- PostgreSQL migrations and RLS/session/account-link/audit/role integration tests — passed.
- Frontend typecheck and Vite production build — passed.
- pnpm production dependency audit — passed.

Latest Security [53164973011](https://github.com/Asadix85/UImate/actions/runs/53164973011):
- Gitleaks — passed.
- cargo-audit — passed.

The test suite serializes shared PostgreSQL integration tests with a transaction-scoped advisory lock. Dedicated synthetic logins exercise ordinary RLS runtime, audit-only and BYPASSRLS security-operator boundaries.

## Still outstanding / Phase 3 handoff

- Primary sign-in, account registration/bootstrap and account recovery.
- Session validation middleware and versioned identity/session HTTP endpoints.
- Real Telegram initData signature/freshness/challenge verifier. Current tests use a synthetic verifier only.
- Account-link and session lifecycle event delivery into the append-only audit trail. The audit writer and role-change audit are implemented; add a transactional audit outbox/dispatcher before production authentication rollout.
- Runtime/audit/security database roles must be reviewed and provisioned in a disposable staging environment. The psql scripts have not been executed against managed staging or production.
- Separate privileged database URLs are documented but are not yet loaded by the current Axum bootstrap.
- Final OpenAPI contract, browser/Telegram journeys, accessibility review and real provider fixtures.
- Product-owner decisions on primary auth, recovery, session policy, first institution, Telegram's role, support access and credential retention.

## Current implementation limits

- Session lifetime remains injected; no default TTL or refresh cadence has been selected.
- Account-link tests prove the challenge and database contract only; they do not prove Telegram cryptographic verification.
- The unlink service blocks removal of the last external identity as a conservative interim guard. It does not assert that external identities are the chosen sign-in method.
- Audit metadata key checks are defense in depth; callers must still avoid sensitive values under innocuous keys.
- The security-operator login has BYPASSRLS. Its grants are narrowly scoped, but its credentials must remain isolated from ordinary handlers and user input.
- The psql provisioning/bootstrap scripts are documented but not yet tested against a managed staging database.
- No identity endpoints are exposed before product authentication decisions.

## Safety boundary

No real Telegram account, university credential, legacy data or production database was used. No production roles or infrastructure were changed. CI uses synthetic users and a disposable PostgreSQL 17 service database.
