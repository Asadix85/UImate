# UImate dependency closure register

Date: 2027-01-01
Branch: `phase-7/launch-hardening`

This register is the current source of truth for dependencies that must close before Phase 7 can pass. It deliberately distinguishes foundations from verified product behavior.

## PR dependency chain

| PR | Branch | Base | Current state |
|---|---|---|---|
| #4 | `phase-2.1/session-lifecycle` | `phase-2/identity-and-tenant-safety` | Open, Draft |
| #5 | `phase-2.2/account-linking-and-security` | `phase-2.1/session-lifecycle` | Open, Draft |
| #6 | `phase-3/authentication-and-provider-proof` | `phase-2.2/account-linking-and-security` | Open, Draft |
| #7 | `phase-3.1/durable-security-events` | `phase-3/authentication-and-provider-proof` | Open, Draft |
| #8 | `phase-4.1/worker-and-academic-core` | `phase-3.1/durable-security-events` | Open, Draft |
| #9 | `phase-6/experience-foundations` | `phase-4.1/worker-and-academic-core` | Open, Draft |
| #10 | `phase-7/launch-hardening` | `phase-6/experience-foundations` | New execution plan |

Do not merge or retarget a child PR until its parent has been reviewed and merged or the stack has been deliberately reconstructed. Mergeability alone is not approval.

## Verified evidence

- Phase 6 head: `5d2e1488a9c069e290d7f79d7e5b19b0a401e040`.
- GitHub Actions CI run 451 (push) and 452 (pull_request): completed successfully.
- GitHub Actions Security run 448 (push) and 449 (pull_request): completed successfully.
- These runs validate the configured automated jobs at that commit. They do not validate live authentication, an authorized LMS connector, real academic API journeys, actual Telegram behavior, or user experience.

## Open blockers

### Identity and authentication
- WebAuthn registration/assertion ceremony and cryptographic verification.
- OIDC PKCE callback and JWT/JWKS verification.
- Recovery-code lifecycle and abuse/rate limits.
- Session validation middleware and revocation enforcement.
- Telegram initData server verification, freshness and replay denial.
- Complete outbox event producers for session, passkey, OIDC, recovery and account-link lifecycle.

### Connector and academic APIs
- Officially authorized LMS API/contract for the first institution.
- Concrete connector adapter and secure credential/session handling.
- Worker handler registry and end-to-end job execution.
- Connector snapshot projection into canonical academic tables.
- Authenticated REST routes, OpenAPI contract, pagination and filters.
- Data retention, export and account deletion.

### Experience and operations
- API-backed frontend routes and authenticated route guards.
- Telegram Mini App adapter and user-controlled notification flows.
- Staging, managed secrets, metrics/traces/alerts, encrypted backups and restore drill.
- Browser, accessibility, RTL/LTR, responsive and actual Telegram tests at the final acceptance gate.

## Definition of dependency closure

A checkbox is not closed by documentation alone. Each item requires an implementation commit, automated evidence, and a reviewable acceptance record. Provider-dependent items also require a documented authorization basis. If the official LMS contract is unavailable, the connector stays disabled; no undocumented scraping is an acceptable substitute.
