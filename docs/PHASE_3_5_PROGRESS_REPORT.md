# Phase 3.5 — Authenticated session HTTP boundary

**Status:** session lifecycle outbox slice implemented and CI/security verified; HTTP auth flow remains incomplete  
**Branch:** `phase-3.5/auth-api-session-boundary`  
**Parent:** Phase 3.4 passkey/OIDC foundations

## Objective

Expose the existing server-side session lifecycle through a narrow Axum boundary without inventing an authentication provider, creating unverified users, or allowing request bodies to choose a user identity.

## Implemented in this slice

- Added `crates/api/src/auth.rs` with a protected, versioned `/api/v1/auth` router.
- Added session-cookie authentication middleware. It accepts exactly one `__Host-uimate_session` cookie, rejects malformed/duplicate cookie values, resolves the token through the existing SECURITY DEFINER session resolver, and attaches only a redacted in-memory authenticated-session object to the request.
- Added `GET /api/v1/auth/session` to return the current session ID and expiry without exposing the bearer token.
- Added `POST /api/v1/auth/session/rotate` to atomically revoke the predecessor and issue a successor through the existing application SessionService.
- Added `POST /api/v1/auth/logout` and `POST /api/v1/auth/logout-all`.
- Cookies are host-only `__Host-` cookies with `Secure; HttpOnly; SameSite=Lax; Path=/`, a 30-day Max-Age, and no Domain attribute.
- State-changing endpoints require an exact Origin match against normalized `APP_ORIGIN`. Missing APP_ORIGIN disables mutations; malformed configured origins fail API startup. No wildcard or suffix matching is used.
- Auth responses are marked `Cache-Control: no-store`; generic error codes avoid exposing persistence details.
- Added OpenAPI entries and tests for cookie parsing, duplicate/malformed cookie rejection, exact Origin checks, and allowed-origin configuration.
- Documented `APP_ORIGIN` in `.env.example` and updated the README project status.

## Deliberately not implemented

- No public endpoint creates a session from unverified input. Session issuance must be wired only to a completed Passkey or verified institutional OIDC identity.
- No OIDC sign-in route is enabled yet: there is no approved institutional issuer/client configuration or secret-manager adapter in the current deployment environment.
- No account auto-provisioning, email-based identity linking, or Telegram-only primary authentication.
- No authenticated Passkey enrollment endpoints in this slice; they require a complete profile/credential authorization policy and audit-event emission.
- [x] Added a 14-day idle timeout alongside the 30-day absolute expiry. Session resolution and rotation reject idle-expired sessions; authenticated requests refresh `last_seen_at` no more than once every five minutes.
- [x] Added PostgreSQL integration coverage for activity refresh, idle-expiry rejection and prevention of reviving/rotating idle-expired sessions.
- Device-management UI, short-lived shared-device sessions and operational policy tuning remain outstanding.
- [x] Passkey registration, successful authentication and credential revocation now append sanitized security outbox events in the same transaction as credential/challenge updates.
- [x] Account-link challenge creation, successful linking, duplicate-identity rejection, successful unlink and last-identity unlink denial now append sanitized outbox events transactionally; provider subjects and challenge proofs are excluded from metadata.
- [x] OIDC transaction creation, single-use consumption and protocol-secret rejection now append outbox events atomically with transaction state changes; state, nonce and PKCE verifier remain absent from event metadata.
- [x] PostgreSQL coverage verifies OIDC encrypted-at-rest protocol secrets, single-use consumption, replay rejection and corresponding audit events.
- [x] PostgreSQL integration coverage verifies passkey revocation through the non-superuser RLS role and checks the corresponding outbox event.
- [x] Session creation, rotation, single-session revocation and revoke-all now append sanitized lifecycle events to `app.security_event_outbox` in the same PostgreSQL transaction as the session mutation; a failed event insert rolls back the session change.
- [x] Event metadata contains only session identifiers and a device-label-presence flag; raw session tokens and device-label contents are never copied into the outbox.
- [x] Runtime role provisioning grants INSERT-only access to `app.security_event_outbox`; the application role receives no SELECT/UPDATE/DELETE privileges on that table.
- [x] PostgreSQL integration coverage asserts created/rotated/revoked event counts and verifies the issued session token is absent from outbox metadata.
- [x] Existing non-superuser PostgreSQL session integration coverage still proves SHA-256-only token storage, cross-user rotation denial, exactly-one-winner concurrent rotation, predecessor invalidation, logout and revoke-all.
- [x] Latest head `1b91d2e5304b9cbba8989b145e4fe79ec35a3ff4` passed [CI 53195795924](https://github.com/Asadix85/UImate/actions/runs/53195795924) and [Security 53195795887](https://github.com/Asadix85/UImate/actions/runs/53195795887). CI includes formatting, Clippy with warnings denied, workspace tests, PostgreSQL integration tests, frontend typecheck/build and production dependency audit.
- Dedicated PostgreSQL integration tests for Passkey repository transactions and OIDC transaction consume/encryption are still outstanding from Phase 3.4.

## Verification

- Unit tests are included in the API crate for cookie and Origin boundary helpers, duplicate/malformed cookie rejection, and host-only Secure/HttpOnly cookie attributes.
- Final CI [53190763475](https://github.com/Asadix85/UImate/actions/runs/53190763475) passed on head `489b30e88d81e862117e73080ef3f2859bb051ea`: `cargo fmt --check`, Clippy with warnings denied, workspace tests, existing PostgreSQL migration/session-boundary integration tests, frontend typecheck/build and pnpm production audit.
- Final Security [53190763447](https://github.com/Asadix85/UImate/actions/runs/53190763447) passed Gitleaks and cargo-audit.
- CI surfaced and fixed strict compiler/lint issues before passing. No local test execution is claimed; GitHub Actions is the verification authority for this environment.

## Exit criteria

1. All CI and security workflows pass on the final Phase 3.5 head.
2. Unit tests prove cookie parsing and exact-Origin checks; dedicated PostgreSQL-backed HTTP middleware/route tests are still required for unauthenticated denial and route-level revocation behavior.
3. PostgreSQL tests prove current-session resolution and atomic rotation/revocation under the ordinary non-BYPASSRLS runtime role.
4. Session lifecycle events are emitted durably to the security outbox without logging token material.
5. Verified OIDC sign-in or Passkey authentication is connected to session issuance without account enumeration or implicit identity merging.
6. A security review covers CSRF, cookie scope, session expiry, replay, concurrency and failure behavior.

No PR merge, production deployment, beta, or use of real institutional credentials is authorized by this phase.
