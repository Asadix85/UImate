# Phase 7 — Dependency closure, hardening and launch readiness

Date: 2027-01-01
Status: **In progress — blocked by earlier implementation gaps**
Branch: `phase-7/launch-hardening`

## Purpose

Phase 7 is not a deployment sprint. It closes the implementation gaps that prevent the Phase 2–6 foundations from forming a safe, usable product, then establishes production-like staging and operational readiness. Browser, accessibility, responsive, and real Telegram experience testing is deliberately scheduled as the final acceptance workstream after the functional paths stabilize.

## Dependency audit

The current branch graph is intentionally stacked: PR #4 → #5 → #6 → #7 → #8 → #9. All are open Draft PRs. CI and Security workflows passed on Phase 6 head `5d2e1488a9c069e290d7f79d7e5b19b0a401e040`; that proves the configured automated checks passed for that commit, not that every phase is functionally complete.

| Dependency | Existing foundation | Required closure before launch |
|---|---|---|
| Phase 2 identity | User/session/account-link/RLS foundations | Confirm branch/PR chain; run complete PostgreSQL integration tests from clean checkout; close review findings |
| Phase 3 authentication | Passkey/OIDC/recovery schemas and security outbox foundations | WebAuthn ceremonies and cryptographic verification; OIDC PKCE/JWKS/callback verification; recovery lifecycle; session middleware; Telegram initData verification; audit event producers; abuse/rate-limit tests |
| Phase 4 connector/sync | Durable jobs, leases, checkpoints, provider-neutral contract | Identify an officially authorized University of Isfahan LMS integration contract; implement adapter only against approved API/terms; worker handler registry; secret-backed credential/session handling; sync replay and failure tests |
| Phase 5 academic core | PostgreSQL projections, manual tasks/events, feed and RLS | Snapshot-to-projection mapping; authenticated REST endpoints; OpenAPI; pagination/filtering; ownership checks; export/deletion/retention behavior |
| Phase 6 experience | Responsive React shell and navigation | API client, auth route guards, actual academic journeys, sync states, Telegram adapter and notification controls |
| Phase 7 operations | Kickoff plan only | Staging topology, managed secrets, telemetry, alerts, encrypted backups, restore drill, runbooks, security review and rollback rehearsal |

## Execution order

1. **Repository/branch integrity:** preserve the stacked PR chain; verify each base/head relationship and avoid merging a child before its parent. No force-push or destructive history rewrite.
2. **Identity closure:** complete the Phase 2 review and verify non-superuser RLS tests, session rotation/revocation, account-link replay denial and audit isolation from a clean database.
3. **Authentication closure:** implement and test WebAuthn registration/assertion, institutional OIDC PKCE and token/JWKS validation, recovery codes, session middleware, Telegram server verification and complete security-event emission. Keep all protected routes unavailable until these gates pass.
4. **Connector closure:** do not guess the LMS vendor or scrape undocumented endpoints. Obtain official integration permission/contract first; otherwise keep connector disabled and finish the provider-neutral worker infrastructure with synthetic fixtures.
5. **Academic API closure:** expose only authenticated, ownership-scoped APIs. Generate/validate OpenAPI, add contract tests and ensure all read/write/export paths respect RLS and service authorization.
6. **Frontend functional closure:** wire the shell to the typed API client, add route guards, loading/empty/error/stale/offline states, and complete the core academic workflows. Do not fabricate records.
7. **Operations closure:** create reproducible staging, least-privilege roles, managed secret injection, request/job tracing, metrics and actionable alerts. Implement retention/export/deletion, encrypted backup and a documented restore drill. Exercise deploy/rollback and incident runbooks.
8. **Final experience acceptance:** only after steps 1–7 are stable, run Playwright journeys on desktop/mobile and RTL/LTR; automated WCAG scans; keyboard/screen-reader/contrast/zoom review; and actual supported Telegram client verification. Fix defects and rerun all gates.

## Release blockers

- Any cross-user/tenant data access.
- Unverified authentication or Telegram identity.
- Plaintext or frontend-exposed credentials/tokens.
- An LMS adapter built against undocumented/private endpoints or without authorization.
- Non-idempotent or unbounded worker execution.
- Unauthenticated academic endpoints.
- Missing verified backup restore or unresolved critical/high security findings.
- Core journeys that fail keyboard operation or mobile reflow.

## Exit criteria

- All Phase 2–6 dependencies above are closed with linked implementation commits and passing tests.
- Clean-checkout CI, Security, migration, API contract and integration suites pass.
- Staging uses managed secrets and least-privilege database roles.
- Monitoring/alerts and operational runbooks are exercised.
- Backup restore is demonstrated with measured recovery point/time.
- Retention, export and deletion are tested.
- Final browser, accessibility, RTL/LTR, mobile and real Telegram acceptance tests pass.
- Product owner approves any institution-specific authorization and beta scope.

## Explicit non-claims

No provider integration, production deployment, real student data, live university credentials, beta invitation or usability-study result is claimed by this plan. A passing CI workflow is not a substitute for the final experience tests.
