# ADR 0005: Authentication Separation and LMS Credential Safety

- Status: **Accepted — security constraints; detailed auth mechanism remains open**
- Date: 2027-01-01
- Decision owner: Product owner

## Context

UImate has three distinct identity concerns: signing into UImate, proving control of an institutional account, and authorizing future background synchronization. Treating them as one credential creates unnecessary risk.

## Decision

Keep these concerns separate:

1. **UImate authentication** establishes the user's application identity and session.
2. **Institutional account proof** verifies that the user controls the LMS account being linked.
3. **Connector authorization** stores only the minimum revocable material required for background sync.

Security constraints:

- Never import credentials or sessions from the legacy product.
- Never log passwords, cookies, access tokens, raw Telegram initData or sensitive LMS payloads.
- Prefer revocable LMS sessions/tokens over retaining the institutional password.
- If password retention is unavoidable, it requires a separately reviewed design, explicit user disclosure/consent, envelope encryption and managed key rotation.
- Web sessions must be revocable, server-controlled, HttpOnly and Secure in production, with CSRF protection for cookie-authenticated mutations.
- Telegram identity must be verified server-side from signed initData with freshness validation before exchanging it for a scoped UImate session.
- Client-supplied Telegram user IDs are never proof of identity.
- Sensitive account-linking and administrative actions require rate limits, audit events and appropriate re-authentication/step-up.

## Still open

- Passkeys/WebAuthn as the preferred sign-in method and fallback/recovery strategy.
- Whether password fallback is needed.
- Exact institutional proof and connector session renewal flow for the first LMS.
- Whether background sync may retain LMS credentials when no token/session alternative exists.

These open questions must be resolved before implementing the identity and connector flows (Phases 3–4). Do not invent a credential policy in code.
