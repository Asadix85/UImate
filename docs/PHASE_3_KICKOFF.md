# Phase 3 kickoff — Authentication and verified account linking

Branch: `phase-3/authentication-and-provider-proof` (cut from the code-complete Phase 2.2 tree; final documentation-only handoff updates were mirrored afterward).

## Entry state

Phase 2 establishes the identity and tenant-safety substrate:
- UUID-backed users and typed domain identifiers.
- Forced RLS and transaction-local user context.
- Revocable sessions with atomic rotation and hashed bearer tokens.
- One-time account-link challenges with atomic consumption and uniqueness enforcement.
- A provider-proof verification port, with no unverified subject accepted by the use case.
- Dedicated append-only audit writer and isolated security-operator role.
- Administrator role changes audited in the same transaction and protected against concurrent mutual revocation.
- Disposable PostgreSQL tests use synthetic identities only.

Phase 3 must not be declared implementation-ready until the Phase 2.2 PR's CI/Security checks pass and the product-owner decisions below are recorded.

## Decisions required before authentication endpoints

These are product/security decisions, not implementation details. Do not silently choose them.

1. **Primary sign-in:** passkey/WebAuthn, password, university SSO, or an explicitly approved combination.
2. **Recovery:** what happens when a user loses their authenticator, university access or all trusted devices; define recovery proof and support escalation.
3. **Session policy:** absolute lifetime, idle timeout, rotation cadence, concurrent-device policy and revocation behavior.
4. **First institution:** institution and first LMS provider to support; define how a user proves control of that account.
5. **Telegram's role:** optional linked channel, Mini App session bootstrap, or an approved sign-in provider. Telegram user IDs alone are never accepted as proof.
6. **Unlink policy:** whether external identities are sign-in factors or only linked destinations, and what alternate proof is required before removing one.
7. **Support/admin policy:** whether support access or impersonation exists; default is no impersonation and least privilege.
8. **Credential retention:** whether the first LMS connector needs stored credentials, which alternative exists, and the required encryption/key lifecycle and deletion policy.

## Phase 3 implementation sequence

1. Record approved authentication/recovery/session choices in ADRs and update the threat model.
2. Add a transactional audit outbox and dispatcher for session and account-link lifecycle events before exposing production authentication routes.
2. Implement the selected primary authenticator and account bootstrap flow.
3. Add versioned identity/session API routes and middleware; derive user identity only from verified server-side session state.
4. Implement concrete provider proof verifiers. For Telegram, validate the official signed initData server-side, freshness, challenge binding and replay behavior; never trust initDataUnsafe or a client-submitted Telegram ID.
5. Connect the provider verifier to the account-link use case; implement callback/return UX without exposing raw proof material in logs or URLs.
6. Implement institution-account proof and connector credential/session storage according to the approved policy.
7. Add rate limits, abuse controls, generic conflict responses, recovery tests and browser/Telegram client journeys.
8. Run a focused threat-model review and security test pass before connecting real LMS data.

## Explicitly deferred

- Real Telegram bot tokens, Telegram accounts, university credentials and production identities.
- Authentication routes before primary sign-in and recovery policy approval.
- Production database role provisioning and secret deployment until an operator reviews the scripts.
- LMS credential storage and the first live connector.
- Any migration of legacy SQLite identities or user data.

## Phase 3 acceptance gate

- Approved auth, recovery, session and institution decisions recorded as ADRs.
- Server-side primary authentication and session validation/revocation implemented.
- Real provider proof verification tested against official provider fixtures and negative cases.
- Link/unlink abuse, replay, expiry, cross-account and concurrency tests pass.
- Identity API OpenAPI contract and browser/Telegram flows verified.
- Production secrets/DB roles reviewed; no privileged pool is exposed to ordinary request input.
