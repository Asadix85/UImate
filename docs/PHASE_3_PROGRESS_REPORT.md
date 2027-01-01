# Phase 3 progress report — Authentication and verified account linking

Date: 2027-01-01  
Implementation branch: `phase-3.1/durable-security-events`  
Decision PR: [#6](https://github.com/Asadix85/UImate/pull/6)

## Accepted direction

- Passkey-first WebAuthn.
- Institution-configured OIDC SSO; SAML only for a named institutional requirement.
- No password login in the initial release.
- No email-only account merge.
- Telegram remains an optional linked channel/Mini App context.
- Single-use hashed recovery codes and step-up authentication for sensitive security changes.
- Initial remembered-device defaults: 30-day absolute / 14-day idle, subject to pre-production review.

See ADR 0008.

## Implemented in this slice

- Transactional security-event outbox migration with deduplication key, bounded JSON metadata, attempt limits, lease ownership, retry state and dead-letter state.
- Unique audit source-outbox identifier plus an insert-only receipt table. Receipt and audit insertion commit atomically, so a crash before outbox acknowledgement cannot duplicate audit rows without granting the writer audit-history SELECT access.
- Standalone worker binary: `cargo run -p uimate-api --bin uimate-worker`.
- Separate worker and INSERT-only audit-writer pools via `OUTBOX_DATABASE_URL` and `AUDIT_DATABASE_URL`.
- PostgreSQL SKIP LOCKED leasing, expired-lease recovery, bounded exponential backoff and idempotent audit insertion.
- Privileged role grant/revoke continues to append its audit row directly in the same transaction as the role mutation. The outbox dispatcher is implemented and tested independently; session/passkey/OIDC/account-link event producers still need to be wired.
- Migration for passkey credential metadata, hashed recovery codes, WebAuthn challenge hashes, institution OIDC configuration and one-time OIDC transactions.
- OIDC client secrets are represented only by secret-manager references; PKCE verifier persistence is explicitly ciphertext.
- Integration test exercises outbox delivery with separate least-privilege worker and audit-writer roles, verifies INSERT-only receipt/audit access and proves a second pass does not duplicate audit rows.

## Not yet implemented

- WebAuthn cryptographic registration/assertion verifier and HTTP ceremonies.
- OIDC authorization-code/PKCE verifier, JWT/JWKS validation and callback routes.
- Recovery-code issue/consume use cases and rate limits.
- Session validation middleware and public identity/session API.
- Concrete Telegram initData verification.
- Account-link/session lifecycle event emission beyond privileged role mutations.
- Transactional outbox events for passkey, OIDC, recovery and session lifecycle.
- Staging role provisioning and end-to-end provider test fixtures.

## Safety boundary

No real university credentials, Telegram accounts, provider secrets, production identities or production database were used. The new schema is not an authorization to enable authentication routes. Do not claim Phase 3 complete until cryptographic adapters, middleware, recovery, negative tests and the full acceptance gate pass.


## Verification

- CI [53174252200](https://github.com/Asadix85/UImate/actions/runs/53174252200): formatting, Clippy, Rust workspace tests, PostgreSQL migrations/integration tests, frontend typecheck/build and pnpm audit passed.
- Security [53174252111](https://github.com/Asadix85/UImate/actions/runs/53174252111): Gitleaks and cargo-audit passed.
