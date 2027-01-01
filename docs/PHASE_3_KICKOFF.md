# Phase 3 kickoff — Authentication and verified account linking

Branch: `phase-3/authentication-and-provider-proof` (cut from the code-complete Phase 2.2 tree; final documentation-only handoff updates were mirrored afterward).

## Approved product direction

ADR 0008 is accepted. The authentication strategy is **Passkey-first + institution-configured SSO**:

- Passkeys (WebAuthn) are the default first-class authenticator.
- Institutional SSO is an additional sign-in method where available; OIDC is the first supported federation protocol.
- Do not add password login in the initial release.
- Do not auto-merge accounts based on email.
- Telegram remains an optional linked channel/Mini App context, not a primary authenticator.
- LMS connector authorization remains separate from UImate sign-in.
- Recovery uses one-time recovery codes plus a fresh verified institutional SSO proof when the account has an explicitly bound SSO identity. No default support impersonation.
- Initial remembered-device session defaults: 30-day absolute lifetime, 14-day idle timeout, rotation on use, and per-device revocation. Shared-device sessions must be non-persistent/short-lived. Validate these defaults before production.
- Sensitive authenticator, recovery and identity-link changes require recent step-up authentication.

See `docs/adr/0008-passkey-first-and-institutional-sso.md` for the complete decision and security consequences.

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

## Phase 3 implementation sequence

1. [x] Add a transactional audit outbox and dispatcher foundation. Privileged role-change events are wired; session, passkey, SSO and account-link event emission remains to be added before production authentication routes.
2. Extend the identity model for passkey credentials, institution SSO configuration/identities and hashed recovery codes. Record data retention and revocation invariants in migrations and ADRs.
3. Implement WebAuthn registration and assertion ceremonies behind application ports; validate challenge, origin, RP ID, ceremony type, user verification and credential ownership server-side.
4. Implement institution-configured OIDC with allowlisted issuers, authorization-code flow, PKCE, state, nonce, audience/issuer/signature validation and strict redirect URI handling. Do not accept arbitrary discovery URLs or silently link by email.
5. Implement account bootstrap and explicit account linking. Require proof of existing-account control before attaching a new authenticator/provider; use generic conflict responses to prevent account enumeration.
6. Implement recovery-code enrollment/rotation/consumption, rate limits, single-use semantics and recovery audit events.
7. Add versioned identity/session API routes and middleware. Derive user identity only from verified server-side session state; add per-device session listing/revocation and step-up requirements.
8. Add verified Telegram initData as a linked-channel/Mini App context only; it must not silently bypass the selected primary authentication policy.
9. Add browser and Telegram journeys, abuse controls, accessibility checks and focused threat-model review.

## Implementation defaults selected by the engineering agent

These are defaults, not blockers for starting the architecture:
- OIDC before SAML; implement SAML only when a named first institution requires it.
- No password login in the first release.
- Never merge accounts on email equality alone.
- No support impersonation.
- Multiple passkeys per user; require recent re-authentication for authenticator/security changes.
- Recovery codes are generated once, displayed once, stored only as hashes, and each code is single-use.
- Session defaults are 30 days absolute / 14 days idle for remembered devices, with rotation and device-level revocation. Use short-lived non-persistent sessions on shared devices.
- Keep institution SSO configuration server-managed and allowlisted.
- Keep LMS authorization separate from UImate identity.

## Explicitly deferred

- Real Telegram bot tokens, Telegram accounts, university credentials and production identities.
- Production database role provisioning and secret deployment until an operator reviews the scripts.
- LMS credential storage and the first live connector.
- Any migration of legacy SQLite identities or user data.
- SAML support before a concrete institutional requirement.
- Password login unless a later evidence-based product decision changes this ADR.

## Phase 3 acceptance gate

- Passkey, OIDC SSO, recovery and session policies implemented as specified and reviewed.
- Transactional audit outbox/dispatcher delivers security lifecycle events reliably.
- Server-side authentication and session validation/revocation are implemented.
- Provider proofs are verified against official provider fixtures and negative cases.
- Link/unlink abuse, replay, expiry, cross-account and concurrency tests pass.
- Identity API OpenAPI contract and browser/Telegram flows verified.
- Production secrets/DB roles reviewed; no privileged pool is exposed to ordinary request input.
