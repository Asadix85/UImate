# Phase 3.6 — Discoverable Passkey sign-in and atomic session issuance

**Status:** merged into `main`; not production-ready  
**Branch:** `phase-3.6/passkey-sign-in-session-issuance`  
**Merged commit:** `5d60b3a3233f33bd2120bc0c3dceadf827224945`  
**PR:** [#15](https://github.com/Asadix85/UImate/pull/15)

## Objective

Connect a verified WebAuthn assertion to initial session issuance without trusting a user ID from the browser, exposing account existence, persisting bearer tokens, or splitting security-sensitive state changes across transactions.

## Implemented

- Enabled `webauthn-rs` discoverable/conditional UI support.
- Added provider operations to create a discoverable authentication ceremony, extract the candidate user handle and credential ID, and verify the assertion against the stored credential.
- Added `POST /api/v1/passkey/authentication/start` and `POST /api/v1/passkey/authentication/finish`.
- Both routes require exact Origin equality with normalized `APP_ORIGIN`; request bodies are capped at 32 KiB and responses are non-cacheable.
- WebAuthn relying-party configuration is read from `WEBAUTHN_RP_ID`, `WEBAUTHN_ORIGIN`, and `WEBAUTHN_RP_NAME`. All must be set together. If all are absent, passkey login is disabled; partial/invalid configuration fails startup.
- Configured WebAuthn origin must match `APP_ORIGIN`.
- Discoverable challenge rows are initially unbound to a user. The user handle and credential ID in the assertion are treated as untrusted lookup hints; RLS-scoped credential lookup and WebAuthn signature/challenge/origin/user-verification checks establish the identity.
- Successful assertion verification updates the credential counter and serialized state, consumes the challenge, creates the session and writes both security-outbox events in one PostgreSQL transaction.
- Session token digest is computed inside PostgreSQL; only a Secure, HttpOnly, SameSite=Lax, host-only `__Host-uimate_session` cookie is returned.
- Updated the least-privilege runtime role provisioning script to permit updates to the complete WebAuthn credential state.

## Important compatibility limitation

The existing standard `start_passkey_registration` flow does not require resident/discoverable credentials. The upstream library intentionally discourages requiring resident keys for all authenticators because of limited authenticator storage and compatibility concerns. Therefore, usernameless discoverable sign-in is opportunistic and will not work for every credential registered by the current flow.

Do not change registration to require resident keys globally. Keep a supported fallback through institutional OIDC and/or a separately designed account-identifier-first passkey flow. Do not silently treat email as a verified identity or merge accounts by email.

## Verification

- Final PR head `2d26253d05ca0f5b23f6154e06ee2db8f1f0914f` passed CI run `53201048550` and Security run `53201048544`.
- CI passed formatting, strict Clippy, workspace tests including PostgreSQL migrations/integration tests, frontend typecheck/build and pnpm audit.
- Security passed Gitleaks and cargo-audit.
- Added a PostgreSQL integration test for unbound challenge persistence, server-only state and malformed assertion rejection without session issuance. Full successful assertion/counter/session/outbox transaction coverage remains outstanding.
- No local Rust test execution is claimed.

## Remaining work

1. Add PostgreSQL integration tests for unbound challenge persistence, RLS-scoped credential selection, successful counter/state update, one-time challenge consumption, session creation, transactional outbox writes and rollback behavior.
2. Add API integration tests for Origin rejection, disabled/invalid configuration, oversized bodies, generic authentication failure, cookie attributes and replay rejection.
3. Add durable rate limiting/abuse controls for the public authentication endpoints before production.
4. Design and implement institutional OIDC sign-in with server-managed provider configuration and a secret-manager adapter. No institution issuer/client settings or secret references are currently supplied.
5. Define safe account provisioning and recovery policy. Do not auto-provision from Telegram identity or email alone.
6. Support credentials that are not discoverable through a separately designed identifier-first flow or verified institutional OIDC.
7. Complete HTTP registration/enrollment and credential revocation routes, protected by an existing authenticated session and step-up policy where appropriate.
8. Conduct a security review of WebAuthn origin/RP configuration, replay, concurrency, rate limits, cookie policy and failure behavior.

## Release boundary

This merged implementation is not a production login release. No real university credentials, production secrets, production deployment or beta cohort are configured or authorized.
