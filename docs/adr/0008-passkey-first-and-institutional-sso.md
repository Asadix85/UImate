# ADR 0008: Passkey-first authentication with institutional SSO

- Status: **Accepted**
- Date: 2027-01-01
- Decision owner: Product owner
- Scope: UImate account authentication and institutional identity federation

## Context

UImate needs a secure, low-friction sign-in model that works for students across institutions. It must not make access to a university account the only way to access UImate, and it must not confuse Telegram identity or LMS connector credentials with the user's UImate identity.

## Decision

1. **Passkeys are the default first-class authenticator.** Implement WebAuthn with discoverable credentials and user verification. Prefer platform authenticators and allow multiple passkeys per UImate account.
2. **Institutional SSO is an additional first-class sign-in option where supported.** Start with OpenID Connect (OIDC). Add SAML 2.0 only when a target institution requires it and after a dedicated review; do not build a generic SAML surface speculatively.
3. **No password-based primary sign-in in the initial release.** Do not add password storage, password reset flows or password-specific attack surface unless a later product decision demonstrates a concrete need.
4. **A UImate user is canonical and independent of any provider.** A verified passkey or verified institutional SSO assertion can authenticate an existing UImate account or participate in account bootstrap. Provider subjects are never treated as internal user IDs.
5. **SSO account matching must be explicit and safe.** Never silently merge accounts based only on email address. Use issuer + stable subject as the external identity key; require a verified, deliberate linking flow for an already existing account. Email is profile/contact data, not sufficient proof of account ownership.
6. **Institution SSO is configured per institution.** OIDC issuer, client configuration, redirect URIs, allowed claims and signing-key discovery are allowlisted and managed server-side. Do not accept arbitrary issuer URLs or user-supplied discovery endpoints.
7. **Recovery must not depend on support impersonation.** Provide one-time recovery codes generated at enrollment and store only their hashes. Require recent re-authentication to add/remove authenticators or change recovery settings. Where institutional SSO is configured, a fresh verified SSO login may be used as a recovery proof after explicit account binding. Support staff cannot bypass authentication or impersonate users by default.
8. **Telegram is not a primary authenticator in this design.** It is an optional linked identity/channel and a Mini App launch context. Telegram initData must still be verified server-side before trusting Telegram-specific context; it does not replace Passkey/SSO authentication.
9. **LMS connector credentials remain separate.** An institutional SSO login to UImate does not automatically authorize the LMS connector. The connector must obtain its own narrowly scoped authorization through an institution-approved flow.
10. **Session policy is conservative by default and configurable.** Start with a 30-day absolute lifetime and 14-day idle timeout for remembered browser/device sessions, rotate refresh/session secrets on use, revoke on logout and security-sensitive account changes, and support per-device revocation. Short-lived, non-persistent sessions may be used on shared-device contexts. These values must be validated against threat modelling and usability testing before production.
11. **Sensitive account changes require step-up authentication.** Adding/removing a passkey, linking/unlinking SSO, viewing recovery codes, changing security settings and revoking all other devices require a recent verified authenticator proof.
12. **Authentication and recovery events are auditable.** Do not place raw assertions, authorization codes, cookies, recovery codes, passkey challenge material or session secrets in logs or audit metadata.

## Consequences

- Implement WebAuthn registration/assertion ceremony validation server-side, including origin, RP ID, challenge, ceremony type, user presence/verification policy, signature counter handling where applicable, and credential uniqueness.
- Add an institution registry and OIDC relying-party configuration with strict issuer/audience/nonce/state/PKCE/redirect URI validation and key rotation handling.
- Keep identity-provider adapters behind application ports; provider-specific assertions must be verified before reaching identity/account-link use cases.
- Build recovery-code lifecycle and recovery abuse/rate-limit controls before enabling account recovery.
- Do not merge accounts by email. Account linking must require proof of control of both the existing UImate account and the external identity, or an approved recovery path.
- The first institution and its actual OIDC capabilities remain deployment/product configuration decisions; no specific institution is assumed by this ADR.
- The 30-day/14-day session values are initial policy defaults, not a substitute for security review. Revisit them with telemetry and threat-model evidence.
- Add a transactional audit outbox/dispatcher before exposing production authentication routes.

## Deferred

- Password authentication.
- Generic SAML support until a named institution requires it.
- Social login providers unrelated to the institution or student use case.
- Support impersonation.
- Automatic account linking by matching email.
- Treating Telegram or LMS credentials as UImate primary authentication.

## References

- ADR 0006 — Identity and Tenant Isolation Model.
- ADR 0007 — Account Linking, Audit and Privileged Role Boundaries.
- docs/PHASE_3_KICKOFF.md
