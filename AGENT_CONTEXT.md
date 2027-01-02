# UImate — Agent Context & Project Execution Map

> **Read this file first before making any change to this repository.**
>
> Last updated: 2027-01-02  
> Status: Phase 3.6 discoverable Passkey sign-in and atomic session issuance in progress; institutional OIDC sign-in and production auth gates remain open  
> Product owner decisions in this file are authoritative unless superseded by a newer accepted ADR.

## Current repository status — 2027-01-02

- The dependency chain PRs #1–#9 and #11–#15 has been merged into `main` in dependency order. PR #10 remains a separate planning-only branch and is not part of the authentication dependency chain.
- Current `main` head after merging PR #15: `5d60b3a3233f33bd2120bc0c3dceadf827224945`.
- No production deployment, real institutional credentials, beta, or live LMS connection has been authorized.
- Phase 3.6 PR #15 is merged. Its final implementation head `2d26253d05ca0f5b23f6154e06ee2db8f1f0914f` passed CI run `53201048550` and Security run `53201048544`.
- Phase 3.6 provides public discoverable-passkey start/finish routes and atomically verifies the assertion, updates credential state, consumes the challenge, creates a session and appends both security events.
- Discoverable sign-in is opportunistic only: the current registration ceremony does not require resident/discoverable credentials. Keep institutional OIDC or a separately designed account-identifier fallback; do not claim every authenticator supports usernameless sign-in.
- The ordinary runtime DB-role script grants the credential columns required for counter/state persistence.
- Phase 3.6 is merged but not release-complete: full transaction-path PostgreSQL tests, API integration tests, public-auth rate limiting, institutional OIDC, account provisioning/recovery and non-discoverable credential fallback remain open.

## 1. Mission

UImate is a student-first university life platform. Its job is to help students understand what matters, decide what to do next, and keep academic life organized in one coherent experience.

The product must be reliable, secure, accessible, mobile-first, and genuinely pleasant to use. Persian/RTL and English/LTR are first-class requirements, not later polish.

## 2. Non-negotiable product and engineering rules

1. **Clean start:** the new UImate system starts with a completely fresh PostgreSQL database. Do not migrate/import legacy SQLite users, credentials, sessions, academic records, or history.
2. **Legacy is reference-only:** `Asadix85/lms-assistant` remains intact and is used to understand workflows, feature behavior, edge cases, and visual identity. Never modify it as part of work in this repository unless the product owner explicitly asks.
3. **No legacy data migration:** existing users reconnect their institutional LMS account and create/link a new UImate identity. Do not write a migration tool for old user data.
4. **Security first:** never commit secrets, credentials, real student data, session tokens, cookies, or production dumps. Never log passwords, tokens, raw Telegram initData, or sensitive LMS responses.
5. **UX is a core requirement:** every user-facing feature needs loading, empty, error, retry, success, stale/offline states where relevant; mobile, RTL/LTR, keyboard, and accessibility behavior must be considered from the start.
6. **Modular monolith:** do not introduce microservices without measured operational or organizational need.
7. **One source of truth:** PostgreSQL is the authoritative application database. Telegram adapters and clients must not maintain a parallel business database.
8. **Durable asynchronous work:** sync, reminders, and delivery jobs must survive process restarts, be retryable, and be idempotent.
9. **No speculative infrastructure:** do not add Redis, Kafka, Kubernetes, a separate search cluster, or other infrastructure until a concrete measured need exists.
10. **No fake completion:** never claim tests, security checks, accessibility checks, or deployment validation ran unless they actually did. State limitations clearly.
11. **Small coherent changes:** each phase should produce reviewable, tested increments. Do not scaffold empty directories or half-implemented features just to make the tree look complete.
12. **Document decisions:** significant architecture/product decisions belong in `docs/adr/`; update this file when project status or decisions change.
13. **Backend-first execution:** keep advancing backend implementation and verification until the backend exit gates are genuinely met; do not stop after a green subtask or pivot to frontend work while backend dependencies remain. After meaningful changes, update `AGENT_CONTEXT.md` and the active phase report. Never invent institution-specific LMS/SSO contracts, and never merge, deploy or start a beta without explicit product-owner approval.

## 3. Approved target architecture

| Area | Baseline |
|---|---|
| Backend | Rust stable, modular monolith |
| HTTP/runtime | Axum + Tokio |
| Persistence | PostgreSQL only, accessed through SQLx |
| Migrations | Versioned SQL migrations |
| Frontend | React + TypeScript + Vite |
| Workspace | pnpm |
| UI | Tailwind CSS + Radix/shadcn primitives + custom UImate design tokens |
| Server state | TanStack Query |
| Routing | TanStack Router |
| Forms | React Hook Form + Zod |
| API contract | REST + OpenAPI |
| Background work | PostgreSQL-backed durable jobs + transactional outbox; evaluate Apalis before commitment |
| Observability | tracing, structured logs, OpenTelemetry-compatible instrumentation |
| Testing | Rust unit/integration tests, frontend unit/component tests, Playwright journeys, accessibility checks |
| CI | GitHub Actions with formatting, lint, test, typecheck/build, dependency and secret checks |

Do not pin dependency versions by guessing. Select supported stable releases when adding the actual dependencies, commit lockfiles, and record material choices.

## 4. Repository map — intended destination

```text
/
├── AGENT_CONTEXT.md              # This file: canonical agent/project map
├── README.md
├── SECURITY.md
├── CONTRIBUTING.md
├── Cargo.toml                    # Rust workspace
├── Cargo.lock
├── rust-toolchain.toml
├── package.json                  # Root scripts / package manager metadata
├── pnpm-workspace.yaml
├── pnpm-lock.yaml
├── .env.example                  # Names and safe placeholders only
├── crates/
│   ├── domain/                   # Entities, value objects, domain rules
│   ├── application/              # Use cases and ports
│   ├── infrastructure/           # SQLx, external adapters, repositories
│   ├── api/                      # Axum HTTP boundary
│   └── worker/                   # Durable background processing
├── apps/
│   └── web/                      # Shared web + Telegram Mini App
├── migrations/                   # PostgreSQL schema migrations
├── infra/
│   └── local/                    # Local development dependencies only
├── docs/
│   ├── adr/                      # Accepted and proposed architecture decisions
│   ├── security/                 # Threat models, controls, verification
│   ├── ux/                       # Journeys, IA, design system, accessibility
│   ├── PRODUCT_ARCHITECTURE_AND_ROADMAP.md
│   ├── MASTER_IMPLEMENTATION_PROMPT.md
│   └── PHASE_0_DISCOVERY_REPORT.md
└── .github/workflows/            # CI and security automation
```

The map is a target structure, not a claim that every path exists today. Keep the repository tree truthful.

## 5. Architecture boundaries

### Backend dependency direction

`domain ← application ← infrastructure/api/worker` is not the intended dependency direction; rather, outer layers depend inward:

- `domain` depends on no application/infrastructure framework.
- `application` depends on `domain` and defines ports.
- `infrastructure` implements application ports and owns SQLx/external I/O.
- `api` maps HTTP requests to application use cases.
- `worker` invokes application use cases for durable jobs.
- Domain rules must not be embedded in Axum handlers, SQL queries, Telegram adapters, or React components.

### Frontend boundaries

- `app/`: application bootstrap, providers, route tree and layouts.
- `features/`: domain-oriented user-facing features.
- `components/ui/`: reusable accessible primitives.
- `components/domain/`: reusable academic/product components.
- `lib/api/`: typed API client and query keys.
- `lib/telegram/`: Telegram WebApp integration only; no business logic.
- `lib/i18n/`: locale, direction, date/number formatting.
- `styles/`: design tokens, themes, typography, motion and responsive foundations.

### Data and tenant isolation

- Internal identifiers should use UUIDs.
- Institutional source IDs must be stored separately from internal IDs.
- User-owned records must have explicit ownership and database constraints.
- Evaluate PostgreSQL Row-Level Security as defense in depth; never treat RLS as a substitute for correct authorization tests.
- Store timestamps in UTC using `timestamptz`; localize at presentation boundaries.
- Use transactions for state transitions and sync batches.
- Keep audit events append-only and redact personal/sensitive data.
- Never store plaintext LMS passwords. Prefer revocable session/token material; if credential retention is unavoidable, require an explicit security design and managed key lifecycle.

## 6. Product scope and release sequencing

### MVP — academic core

1. Identity, secure sessions, account linking, session/device revocation and privacy controls.
2. Institution configuration and one complete initial LMS connector.
3. Terms, courses, enrollments and schedules.
4. Durable sync runs, checkpoints, retries and freshness indicators.
5. Imported assignments and manual tasks.
6. Calendar and events.
7. Dashboard / daily brief.
8. Announcements, course content and change history.
9. Shared responsive web and Telegram Mini App.
10. User-controlled Telegram notifications and delivery history.
11. Minimum safe administration/support tools.
12. Data export and account deletion.

### Post-MVP

- Quera connector unless explicitly promoted into MVP.
- Resource library, reviews, comments and moderation.
- Campus map and campus services.
- Study groups and collaboration.
- AI summarization, semantic search and planning; opt-in, source-grounded and never silently mutating academic records.

## 7. Phase plan and exit gates

| Phase | Goal | Main work | Exit gate |
|---|---|---|---|
| 0 — Discovery | Understand legacy and product constraints | Repository inventory, capability map, static security review, UX journeys, risks | Discovery report reviewed; no claim of runtime/security certification |
| 1 — Foundations | Establish safe, reproducible engineering base | ADRs, workspace, toolchain, local PostgreSQL, config, health/readiness, tracing, OpenAPI, CI, frontend shell, RTL/i18n and design tokens | Clean local bootstrap; CI green; migration bootstrap works; health/readiness and OpenAPI verified; baseline UI works in RTL/LTR |
| 2 — Domain & data | Define the canonical academic model | Domain glossary, ERD, schema, SQLx repositories, tenant/ownership rules, migration tests, seed fixtures | Schema constraints and isolation tests pass; no legacy user-data migration exists |
| 3 — Identity & linking | Secure new-account lifecycle | Sign-in, sessions, recovery, institutional account proof, Telegram linking, credential/session storage policy | Threat model reviewed; auth/linking abuse tests pass; session revocation works |
| 4 — Connector & sync | Reliable LMS ingestion | Connector contract, first institution adapter, fixtures, durable job queue, outbox, checkpoints, retries, idempotency | Worker restart/retry tests pass; no duplicate imports; sync state survives restart |
| 5 — Academic core | Deliver useful student workflows | Courses, schedules, assignments, manual tasks, calendar, announcements, change feed | Critical API and browser journeys pass; ownership and freshness behavior verified |
| 6 — Experience | Complete web and Telegram surfaces | Dashboard, navigation, responsive layouts, Telegram adapter, notification preferences, accessibility | RTL/LTR and mobile journeys pass; WCAG-oriented audit and real Telegram-client test completed |
| 7 — Operations & beta | Prepare controlled real-world use | Admin/support, export/deletion, observability, backup/restore, rate limits, security review, load tests | Restore drill, operational runbooks, security gates and beta acceptance complete |
| 8 — Launch & evolution | Controlled release and measured iteration | Gradual rollout, monitoring, incident response, feedback, performance and roadmap refinement | SLOs and rollback/recovery processes demonstrated |

Phases can overlap only when their dependencies and exit criteria remain explicit. Do not skip a gate to move faster.

## 8. Phase 1 execution checklist

Phase 1 is the current phase. Execute in this order:

1. Record approved decisions as ADRs.
2. Add this agent context map and link it from the README.
3. Establish the Rust workspace and minimal compiling crate boundaries.
4. Establish the pnpm workspace and minimal React/Vite application shell.
5. Add local PostgreSQL development configuration with health checks and safe local-only credentials.
6. Add validated configuration loading; fail fast on missing/invalid required configuration.
7. Add API health and readiness endpoints. Readiness must check required dependencies without leaking internals.
8. Add structured tracing, request IDs and secret/PII redaction conventions.
9. Add the OpenAPI generation/serving path and a minimal contract test.
10. Add SQL migration bootstrap and a migration smoke test.
11. Add CI for Rust format/lint/test, frontend lint/typecheck/test/build, migration checks and security/dependency scanning.
12. Add frontend foundations: RTL/LTR locale switch, accessible app shell, theme tokens, typography, focus states, reduced motion and responsive navigation.
13. Verify commands from a clean checkout and document exact local setup.

Do not implement login, LMS scraping, assignments, dashboard data or notifications in Phase 1. Those belong to later phases after the contracts and domain model are defined.

## 9. Product decisions

### Confirmed

- [x] New system starts with an empty PostgreSQL database.
- [x] No legacy users or data are imported.
- [x] Existing users reconnect their LMS account and establish a new UImate account.
- [x] Legacy repository remains an untouched reference.
- [x] Rust + Axum + Tokio + SQLx.
- [x] PostgreSQL as the only authoritative application database.
- [x] React + TypeScript + Vite shared web/Telegram frontend.
- [x] Modular monolith.
- [x] Security and UX are foundational requirements.

### Still open — do not silently decide

- Initial institution and exact first LMS connector.
- Whether the PySide6 desktop client is retired (working assumption: web/PWA + Telegram are the supported surfaces).
- Whether background sync may retain LMS credentials when no token/session alternative exists.
- Whether Quera is MVP.
- Telegram Serverless adapter vs direct Bot API delivery from workers.
- Hosting provider, region, budget, expected launch population and availability target.
- Account recovery policy.
- Data retention periods and deletion exceptions.
- Default notification categories, quiet hours and schedule.
- Whether PostgreSQL RLS is enabled in the first production schema; regardless, explicit authorization and isolation tests are mandatory.

When a decision is needed, document options, trade-offs and a recommendation in an ADR, then request product-owner approval if it changes scope, security, cost or user experience materially.

## 10. Legacy reference policy

Use the legacy repository only to answer questions such as:
- What features and user journeys already exist?
- What edge cases do LMS parsers encounter?
- Which visual patterns and interactions are worth preserving?
- What user-visible behavior must be retained or deliberately improved?

Do not:
- Copy legacy database records or credentials.
- Treat legacy architecture as the target design.
- assume undocumented behavior is correct.
- make changes in the legacy repository from this project branch.
- reuse secrets, real user fixtures, production cookies or raw private LMS payloads.

Any parser compatibility fixture must be synthetic or sanitized and must not contain personal information or active session material.

## 11. Required workflow for every agent

Before coding:
1. Read this file and the relevant ADRs.
2. Inspect the current branch and actual repository state; do not assume the roadmap's target tree exists.
3. Identify the phase, acceptance criteria, affected boundaries and security/privacy implications.
4. Prefer the smallest complete vertical slice.

While coding:
1. Keep domain logic independent of frameworks.
2. Add tests with the behavior.
3. Avoid unrelated refactors and speculative dependencies.
4. Never weaken checks to make CI green.
5. Do not introduce secrets or real user data.

Before reporting completion:
1. Run the relevant checks and report exact commands/results.
2. State what was not tested.
3. Update the phase checklist and this file.
4. Link the relevant ADRs, commits and PR.
5. Do not merge to `main` unless the product owner explicitly asks.

## 12. Current execution log

### Phase 0 — completed (2027-01-01)

- Static repository/product discovery completed against legacy commit `b54fcc3e7b29df3eed263f3c4311a86507193492`.
- Report: `docs/PHASE_0_DISCOVERY_REPORT.md`.
- Identified architecture, persistence, sync reliability, security, frontend maintainability and UX risks.
- No runtime tests, penetration tests, load tests or usability studies were performed.
- No legacy production/database/deployment changes were made.

### Phase 1 — completed (2027-01-01)

- [x] Product owner confirmed clean start; no legacy data migration.
- [x] Dedicated branch created: `phase-1/foundation`.
- [x] Central agent context map added.
- [x] Initial ADR set drafted and indexed (product-owner review of open items remains pending).
- [x] Rust workspace and crate boundaries compile; Clippy passes with warnings denied.
- [x] pnpm workspace, React/Vite RTL-first shell, frozen install, TypeScript check and production build pass.
- [x] PostgreSQL Compose service and setup notes added; fresh PostgreSQL 17 service database migration test passes in CI (local workstation Compose startup remains unverified).
- [x] Axum liveness/readiness, generated OpenAPI route, and JSON structured tracing compile; OpenAPI schema and DB migration tests pass.
- [x] Cargo.lock and pnpm-lock.yaml generated, committed, and checked with locked/frozen installs.
- [x] Fresh PostgreSQL migration execution verified in CI.
- [x] Health/readiness and OpenAPI schema tests pass; structured tracing is wired.
- [x] CI: Rust fmt, Clippy, Rust tests, frontend build, pnpm audit, Gitleaks and cargo-audit all pass on Phase 1 head.
- [x] Rust cargo-audit and Gitleaks Security workflow passed on Phase 1 head `bd8c6d2165f91903a2ae4b8dc16eeb7a1989c543`.
- [ ] Local Compose startup and browser-based visual/WCAG review remain deferred; no conformance claim is made.

### Phase 2 — implementation complete; review pending

Implementation branch: `phase-2.2/account-linking-and-security`

- [x] Identity/tenancy glossary, schema, ERD and security test plan.
- [x] ADR 0006 records identity separation, session hashing, Telegram verification constraints and RLS defense-in-depth.
- [x] Identity schema migration, forced RLS policies and transaction-local user context.
- [x] Non-superuser isolation tests prove owner-only reads, cross-user write denial, missing-context default deny, no self-admin grant and no ordinary audit write.
- [x] Typed IDs, provider-key validation and user authentication lifecycle invariant.
- [x] Session create, atomic rotation, logout and revoke-all use cases; PostgreSQL adapter stores token digests only.
- [x] Account-link challenge issue/consume, expiry, supersession, replay denial, cross-user denial and provider-subject uniqueness handling.
- [x] External identity link/unlink use cases; last external identity removal is conservatively blocked pending the approved sign-in model.
- [x] User-scoped active role lookup through the ordinary RLS runtime pool.
- [x] Privileged role grant/revoke use cases through a dedicated security-operator pool; active-admin authorization, self-modification denial, inactive-target denial, same-transaction audit and concurrent admin-revocation protection.
- [x] Dedicated INSERT-only audit writer; metadata JSON validation, sensitive-key rejection and Debug redaction.
- [x] Least-privilege DB role provisioning and first-admin bootstrap scripts documented.
- [x] ADR 0007, privileged DB-role guide, updated security test plan and Phase 3 kickoff plan.
- Latest focused CI [53164973006](https://github.com/Asadix85/UImate/actions/runs/53164973006) passed formatting, Clippy, Rust tests, PostgreSQL migration/RLS/account-link/audit/role integration, frontend build and pnpm audit.
- Latest Security [53164973011](https://github.com/Asadix85/UImate/actions/runs/53164973011) passed Gitleaks and cargo-audit.
- Draft PR [#5](https://github.com/Asadix85/UImate/pull/5) contains the Phase 2.2 account-linking and security slice; parent session PR [#4](https://github.com/Asadix85/UImate/pull/4) is still Draft. No PR has been merged.
- Production DB roles/secrets and psql scripts have not been deployed or run against managed staging/production.
- Concrete Telegram signature/initData verification is not implemented; tests use a synthetic provider verifier.
- Session/account-link audit event delivery is not yet wired. A transactional audit outbox/dispatcher is a Phase 3 prerequisite before production auth rollout.
- Identity HTTP endpoints remain deferred until primary sign-in, recovery, session policy, first institution and Telegram's role are approved.

### Phase 3 — authentication implementation in progress

- Accepted direction: `docs/adr/0008-passkey-first-and-institutional-sso.md`.
- Passkey-first WebAuthn; institution-configured OIDC SSO; no password login in initial release; no email-only account merge.
- Telegram is an optional linked channel/Mini App context, not primary authentication.
- Recovery codes are single-use and stored as hashes; sensitive security changes require step-up authentication.
- Initial remembered-device session policy: 30-day absolute / 14-day idle, subject to pre-production review.
- Transactional security-event outbox schema and worker are implemented on `phase-3.1/durable-security-events`.
- Privileged role grant/revoke retains direct same-transaction append-only audit writes. The outbox dispatcher is implemented and independently tested; session/passkey/OIDC/account-link event producers remain to be wired.
- Outbox worker uses separate OUTBOX_DATABASE_URL and AUDIT_DATABASE_URL pools, SKIP LOCKED leases, idempotent audit insertion, bounded retry and dead-lettering.
- Passkey, recovery-code, WebAuthn challenge and OIDC transaction/config persistence schema is added.
- **Still incomplete:** WebAuthn cryptographic verifier/ceremonies, OIDC callback/JWT/JWKS verification, recovery use cases/rate limits, session middleware, public identity API, Telegram initData verification and audit outbox emission for all identity lifecycle events.
- Do not expose production authentication routes until those controls and negative tests pass.

### Phase 4 — connector and sync foundations in progress

- Durable PostgreSQL jobs with separate enqueue scheduler and worker lease adapters.
- Institution and connector configuration schema; secrets remain in a managed secret store.
- User-owned connector accounts, sync runs, checkpoints and connector-record snapshots use forced RLS and composite ownership keys.
- Provider-neutral LMS connector contract covers courses, enrollments, assignments, announcements and schedules.
- Sync repository atomically upserts records, advances checkpoints and updates run counters; per-resource advisory locks and uniqueness protect replay.
- First institution target: University of Isfahan LMS at `https://lms.ui.ac.ir`. The platform/vendor, official API and authentication contract are not verified; do not assume Moodle or use undocumented/private endpoints.
- **Still incomplete:** concrete authorized LMS adapter, worker handler registry/job processor, live end-to-end sync and operational runbooks. No vendor or API is assumed without official confirmation.
- Phase 3/4 implementation branch: `phase-3.1/durable-security-events`; stacked Draft PR [#7](https://github.com/Asadix85/UImate/pull/7).
- Durable job queue, connector contracts and atomic sync persistence have PostgreSQL integration coverage. The concrete connector worker remains gated on an authorized provider adapter and secure credential source.
- Future implementation choices should optimize security, usability, accessibility, maintainability and operating cost; ask the product owner only for genuine business/institution-specific constraints.

### Phase 5 — academic core foundations in progress

- Added canonical user-owned projections for courses, imported assignments, announcements and calendar events.
- Added manual tasks and user-created calendar events with validated application inputs.
- Added a unified chronological dashboard feed across assignments, manual tasks, events and announcements.
- Manual task/event creation and completion append change-feed events in the same transaction.
- All academic tables use forced RLS, transaction-local user context and composite ownership foreign keys for linked courses/accounts.
- Added synthetic PostgreSQL integration coverage for course listing, manual task creation/completion, calendar creation, feed composition and cross-user read/write denial.
- **Still incomplete:** imported-record projection from connector snapshots, authenticated HTTP endpoints, pagination/filter APIs, frontend academic journeys and browser accessibility tests. Those remain gated on completion of Phase 3 authentication/session middleware.
- Phase 4/5 implementation branch: `phase-4.1/worker-and-academic-core`; stacked Draft PR to follow.
- Do not claim a live university sync: no authorized vendor/API contract or real LMS account has been verified.

## 13. Authoritative project documents

- Product architecture and roadmap: `docs/PRODUCT_ARCHITECTURE_AND_ROADMAP.md`
- Master implementation prompt: `docs/MASTER_IMPLEMENTATION_PROMPT.md`
- Phase 0 discovery report: `docs/PHASE_0_DISCOVERY_REPORT.md`
- Architecture decisions: `docs/adr/`
- Security plans and threat models: `docs/security/`
- Domain glossary, ERD, identity and tenancy model: `docs/domain/`
- Phase 1 verification: `docs/PHASE_1_FOUNDATION_REPORT.md`
- Phase 2 plan and progress: `docs/PHASE_2_PLAN.md`, `docs/PHASE_2_PROGRESS_REPORT.md`
- Phase 3 kickoff/progress: `docs/PHASE_3_KICKOFF.md`, `docs/PHASE_3_PROGRESS_REPORT.md`
- Phase 4 kickoff/progress: `docs/PHASE_4_KICKOFF.md`, `docs/PHASE_4_PROGRESS_REPORT.md`
- Phase 5 progress: `docs/PHASE_5_PROGRESS_REPORT.md`
- Durable outbox/connector foundations: `docs/adr/0009-durable-outbox-and-connector-sync-foundations.md`
- Canonical academic projections: `docs/adr/0010-academic-core-projections.md`
- Accepted authentication decision: `docs/adr/0008-passkey-first-and-institutional-sso.md`
- Privileged DB roles: `docs/security/PHASE_2_PRIVILEGED_DB_ROLES.md`
- UX journeys and design system: `docs/ux/`

If this file conflicts with an accepted ADR, the ADR controls the specific decision and this file must be updated in the same change.


### Phase 6 — experience foundations kicked off (2027-01-01)

- [x] Created dedicated branch `phase-6/experience-foundations`, based on the current Phase 4/5 implementation branch.
- [x] Added `docs/PHASE_6_KICKOFF.md` with scope, dependency gates, workstreams, recommended order and exit criteria.
- [x] Added `docs/ux/PHASE_6_EXPERIENCE_BLUEPRINT.md` covering information architecture, desktop/mobile/Telegram behavior, design-system principles, reusable component inventory, data rules, accessibility checks and browser journeys.
- [ ] Existing frontend tree and dependencies have not yet been audited in this phase; no duplicate frontend scaffold should be created.
- [ ] No application UI code, authenticated routes, Telegram SDK integration or notification delivery was implemented in this kickoff slice.
- [ ] Phase 3 auth/session/provider verification, Phase 4 authorized connector/worker execution and Phase 5 authenticated academic APIs remain dependencies. Phase 6 must not bypass these gates.
- [ ] RTL/LTR browser tests, real Telegram-client tests, manual accessibility review and production journeys remain outstanding.
- This kickoff is documentation and sequencing only; it does not claim Phase 5 or Phase 6 completion and does not authorize production deployment.


### Phase 6 — experience implementation in progress (2027-01-01)

- [x] Audited the actual frontend tree: the previous app was a single landing/teaser screen with React and CSS only; no existing academic UI framework or API client was present.
- [x] Replaced the teaser with a responsive application shell and navigation for overview, courses, assignments, calendar, announcements and settings.
- [x] Added Persian/RTL default and English/LTR switching with document-level language/direction updates.
- [x] Added semantic light/dark theme tokens and a user-operated theme toggle.
- [x] Added responsive mobile navigation, explicit empty states, development-state messaging, visible focus and reduced-motion CSS.
- [x] Added `docs/PHASE_6_PROGRESS_REPORT.md` with implementation boundaries and unverified checks.
- [ ] Authenticated API client, route guards and real academic journeys remain unimplemented.
- [ ] Telegram SDK adapter, notification preference/delivery APIs and Playwright journeys remain unimplemented.
- [ ] Accessibility scans and manual browser/Telegram review remain unverified.
- No GitHub Actions run was returned for the latest commit at report time; do not claim CI/build/typecheck success.
- Phase 6 remains in progress; earlier Phase 3–5 dependencies remain open.

### Phase 7 — operations and controlled beta kickoff documented (2027-01-01)

- [x] Added `docs/PHASE_7_KICKOFF.md` defining deployment, observability, data protection/recovery, security, beta workstreams, required runbooks and exit criteria.
- [ ] No hosting provider/region, production secrets, database roles, monitoring, backup/restore drill or beta cohort has been provisioned.
- [ ] Phase 7 is planning-only and cannot waive Phase 3–6 dependencies.
- No production deployment, live university connection or beta release is authorized.


### Phase 3.4 — passkey and institutional OIDC foundations (2027-01-01)

Implementation branch: `phase-3.4/passkey-and-institutional-oidc`; Draft PR [#13](https://github.com/Asadix85/UImate/pull/13), stacked on Phase 3.3 / PR #12.

- [x] Added `webauthn-rs 0.6.3` server-side passkey ceremony provider with RP/origin validation; production requires HTTPS and no RP/domain is hard-coded.
- [x] Registration/authentication ceremony state is serialized only for server-side PostgreSQL persistence; browser receives only the public challenge response.
- [x] Added PostgreSQL passkey repository for challenge persistence, one-time/expiry checks, credential persistence, authentication counter/state updates and credential revocation.
- [x] Complete serialized WebAuthn credential is the verification source of truth; redundant COSE projection was removed rather than assuming a non-canonical serialization.
- [x] Added bounded JSONB storage for ceremony state and credential data.
- [x] Added institutional OIDC provider using authorization-code flow, PKCE, state, nonce and ID-token validation; stable identity is issuer + subject, never email.
- [x] OIDC discovery/JWKS/token HTTP requests use HTTPS and an exact-host allowlist, no redirects, bounded response bodies and a 10-second timeout.
- [x] Added XChaCha20-Poly1305 encryption for server-side PKCE verifier + nonce, with configuration/redirect-bound AAD; transaction state is hashed and consumed atomically.
- [x] Renamed the OIDC encrypted column to `protocol_secrets_ciphertext` to reflect that it contains both PKCE verifier and nonce.
- [x] CI dependency resolution completed successfully on head `7a7b693c5352976c6cfa3acb41814b5739904582`; 156 packages were resolved and the generated `Cargo.lock` was committed in `211d7b960270a4608c1a2a467e8c4c57069968b1`.
- [x] Applied the exact rustfmt changes reported by that CI run to the affected Rust modules.
- [x] Tightened passkey authentication challenge expiry to the same maximum five-minute window already enforced for registration; both ceremony types now share the bounded-expiry validator.
- [x] Restored CI to locked dependency checks; temporary diagnostic steps were removed and `--locked` restored for Clippy/tests.
- [x] First restored-workflow CI rerun passed `cargo fmt --check`; `cargo check` had passed in the earlier diagnostic run. Clippy then exposed nine lint issues (similar binding names, unused import, documentation formatting/missing docs, excessive function length and implicit Vec clones); Rust tests were skipped because Clippy failed.
- [x] Fixed the reported Clippy issues: renamed the parsed redirect URL, removed the unused trait import, documented the provider type, added a narrowly scoped rationale-backed line-count allowance, corrected doc backticks and used explicit `Vec::clone()`.
- [x] A second Clippy pass narrowed the remaining failure to one additional credential-ID `Vec::to_vec()` call; both credential-ID copies now use `.clone()`.
- [x] Final PR CI run [53188661033](https://github.com/Asadix85/UImate/actions/runs/53188661033) passed on head `7b14989f9c852a288a339f6e81d6d6ba585dd740`: Rust formatting, Clippy with warnings denied, workspace Rust tests (including the configured PostgreSQL migration/session-boundary integration suite), frontend typecheck/build and production dependency audit.
- [x] Final Security run [53188661038](https://github.com/Asadix85/UImate/actions/runs/53188661038) passed secret scanning and Rust dependency advisory audit.
- [ ] Dedicated PostgreSQL integration coverage for passkey repository challenge/credential transactions and OIDC transaction consume/encryption remains to be added; current green suite does not prove those new repository paths end-to-end.
- [ ] Add integration coverage for passkey repository transaction behavior and OIDC transaction persistence against disposable PostgreSQL where practical.
- [ ] Wire public Axum auth routes, authenticated session middleware/cookie lifecycle, CSRF protections, OIDC callback state consumption and verified identity linking; these are not yet implemented.
- [ ] Account-enumeration-safe passkey authentication endpoints, session issuance/rotation/revocation, recovery flows and identity lifecycle audit-outbox events remain outstanding.
- No institution issuer, client ID/secret, redirect domain, RP ID or real student account is configured. No authentication endpoint is production-ready.
- No merge, deployment or beta is authorized. Keep PR #13 Draft until its CI, integration/security coverage and dependent PR chain are reviewed.


### Phase 3.5 — authenticated session HTTP boundary (2027-01-01)

Implementation branch: `phase-3.5/auth-api-session-boundary`, stacked on Phase 3.4 / Draft PR #13.
Draft PR [#14](https://github.com/Asadix85/UImate/pull/14) contains this slice and targets `phase-3.4/passkey-and-institutional-oidc`; it must remain stacked behind PR #13.

- [x] Added cookie-backed session guard using the existing database SECURITY DEFINER resolver; only one well-formed host-only session cookie is accepted.
- [x] Added `GET /api/v1/auth/session`, `POST /api/v1/auth/session/rotate`, `POST /api/v1/auth/logout`, and `POST /api/v1/auth/logout-all`.
- [x] Rotation delegates to the existing application SessionService and atomically invalidates the predecessor.
- [x] Cookies are `__Host-uimate_session`, Secure, HttpOnly, SameSite=Lax, Path=/, host-only, 30-day absolute Max-Age.
- [x] Mutating routes require exact normalized Origin equality with `APP_ORIGIN`; missing origin configuration rejects mutations, malformed configured origins fail startup.
- [x] Added no-store responses, generic error codes, OpenAPI path/schema entries and API unit tests for cookie and Origin validation.
- [x] Added `APP_ORIGIN` to `.env.example`, updated README status and added `docs/PHASE_3_5_PROGRESS_REPORT.md`.
- [x] First CI run verified frontend typecheck/build and production dependency audit; Security passed Gitleaks and cargo-audit. Rust formatting initially failed on style-only diffs; the exact rustfmt changes were applied to `auth.rs` and `main.rs`.
- [x] Fixed compile/lint findings from CI: typed malformed-cookie errors, OpenAPI-safe string session IDs, explicit API application dependency/lockfile, correct Axum router-state composition, Markdown docs and single-match lints.
- [x] Final CI [53190763475](https://github.com/Asadix85/UImate/actions/runs/53190763475) passed on head `489b30e88d81e862117e73080ef3f2859bb051ea`: formatting, Clippy with warnings denied, all workspace tests, PostgreSQL migration/session integration suite, frontend typecheck/build and pnpm audit.
- [x] Final Security [53190763447](https://github.com/Asadix85/UImate/actions/runs/53190763447) passed Gitleaks and cargo-audit.
- [x] Existing non-superuser PostgreSQL tests cover token-digest-only storage, cross-user rotation denial, exactly-one-winner concurrent rotation, predecessor invalidation, logout and revoke-all.
- [x] Added PostgreSQL assertions for transactional session outbox events and absence of raw tokens in event metadata.
- [ ] Dedicated PostgreSQL-backed HTTP middleware/route integration tests remain outstanding.
- [x] Session creation, rotation, logout and revoke-all append sanitized lifecycle events to the security outbox in the same transaction as session mutations; failed event writes roll back the mutation.
- [x] Runtime role provisioning grants INSERT-only access to the security outbox; integration tests verify event counts and absence of raw session tokens in metadata.
- [x] Latest verified head `1b91d2e5304b9cbba8989b145e4fe79ec35a3ff4` passed [CI 53195795924](https://github.com/Asadix85/UImate/actions/runs/53195795924) and [Security 53195795887](https://github.com/Asadix85/UImate/actions/runs/53195795887), including Rust fmt/Clippy/workspace tests, PostgreSQL integration, frontend typecheck/build and dependency audit.
- [ ] Connect a verified Passkey/OIDC authentication result to initial session issuance; there is intentionally no route that creates a session from unverified input.
- [x] Enforced the accepted 14-day idle timeout in session resolution and rotation, retaining the 30-day absolute lifetime; middleware refreshes last-seen at most once per five minutes.
- [x] PostgreSQL integration tests cover idle activity refresh, idle-expiry rejection and refusal to revive or rotate an idle-expired session.
- [x] Passkey registration, successful authentication and credential revocation append sanitized outbox events transactionally; PostgreSQL integration tests verify revocation event production under the non-superuser RLS role.
- [x] Account-link challenge creation/completion, identity-link/unlink outcomes and OIDC transaction creation/consumption/rejection append sanitized security outbox events transactionally. Provider subjects, state, nonce, PKCE verifier and challenge proofs are excluded from event metadata.
- [x] PostgreSQL tests verify account-link lifecycle event counts/redaction and OIDC encrypted-at-rest secrets, single-use consumption, replay rejection and audit events.
- [ ] Institution SSO config/secret-manager loading, account provisioning policy, recovery and device-management UI remain unresolved.
- This slice does not enable a production login flow, create users, merge identities, or authorize deployment. No merge/deploy/beta is authorized.


### Phase 3.6 — discoverable Passkey sign-in and atomic session issuance (2027-01-02)

Implementation branch: `phase-3.6/passkey-sign-in-session-issuance`.

- [x] Enabled the `webauthn-rs` `conditional-ui` feature and added server-side discoverable authentication state creation, user-handle/credential identification and assertion verification.
- [x] Added a public API start/finish route pair under `/api/v1/passkey/authentication`; both require exact configured Origin equality, use no-store responses and cap request bodies at 32 KiB.
- [x] WebAuthn RP ID/origin/name are loaded from environment variables. Partial configuration fails startup; all three absent disables the feature safely. Configured WebAuthn origin must equal normalized `APP_ORIGIN`.
- [x] The start challenge is stored with no user association; the user and credential identifiers returned by the authenticator are treated as untrusted until cryptographic verification succeeds.
- [x] On successful verification, credential counter/state update, one-time challenge consumption, session creation and `passkey.authenticated` + `session.created` outbox events share one PostgreSQL transaction.
- [x] Session bearer tokens are hashed inside PostgreSQL and only returned in a host-only Secure/HttpOnly/SameSite=Lax cookie.
- [x] Updated `infra/ops/provision-identity-roles.sql` to grant the runtime role the credential columns required for full WebAuthn credential-state persistence.
- [ ] Final CI/Security on the latest branch SHA must pass; earlier CI attempt failed only on rustfmt, and the reported formatting changes have been applied. Do not infer the latest run's result.
- [ ] Dedicated PostgreSQL integration tests for discoverable challenge persistence and the complete credential-update/session/outbox transaction remain required.
- [ ] API integration tests for Origin rejection, disabled configuration, body-size handling, unauthenticated sign-in, cookie issuance and replay rejection remain required.
- [ ] Rate limiting and abuse controls for public authentication start/finish routes remain required before production.
- [ ] The current registration flow does not require resident/discoverable credentials. Discoverable sign-in is therefore opportunistic and must not be the only supported authentication path.
- [ ] Institutional OIDC sign-in, institution configuration/secret resolution, account provisioning/recovery policy and account-identifier fallback remain outstanding.
- [ ] No real institution config, RP domain, secret manager or production database role provisioning has been supplied or configured.
- No production authentication flow is declared ready; no deployment or beta is authorized.




### Phase 3.7 active implementation — 2027-01-02

- Active branch: `phase-3.7/institutional-oidc-sign-in`.
- Progress report: `docs/PHASE_3_7_PROGRESS_REPORT.md`.
- This branch implements institution-configured OIDC sign-in for pre-linked identities and authenticated OIDC account linking; it deliberately does not auto-provision accounts or link by email.
- OIDC client secrets are resolved only through server-side `env://VARIABLE_NAME` references. Runtime config requires `UIMATE_OIDC_CALLBACK_URL`, `UIMATE_OIDC_PROTOCOL_KEY_HEX`, and valid `APP_ORIGIN`. No University of Isfahan issuer/client credentials have been supplied; do not guess or enable a provider.
- Discovery metadata is pinned to the exact authorization, token and JWKS endpoint URLs stored in the enabled institution SSO config. Current audience policy accepts exactly the registered client ID.
- Account linking requires exact Origin, a valid current session, recent authentication (10 minutes), and the same session/user on callback. The transaction is one-time via `identity_linked_at`.
- Migration `20270101000010_oidc_session_issuance.sql` adds atomic OIDC session issuance, status-transition serialization and one-enabled-SSO-config-per-institution constraint.
- Migration `20270101000011_session_authentication_time.sql` adds `authenticated_at`, backfilled from `created_at`; session resolver returns it.
- Migration `20270101000012_atomic_session_rotation.sql` adds restricted atomic rotation that preserves `authenticated_at`. The runtime role cannot set this timestamp directly.
- `app.issue_oidc_session` and `app.rotate_session` are owned by `uimate_auth_lookup`; runtime access is EXECUTE-only. The auth lookup role has only the specific SELECT/INSERT/UPDATE privileges required by these definer functions.
- The PostgreSQL session integration test now covers OIDC session issuance, RLS non-enumeration, inactive/unlinked rejection, and rotation preserving the original authentication timestamp.
- Phase 3.7 remains in progress until final-SHA CI/Security, account-link repository integration tests, mocked-provider HTTP integration tests, public OIDC rate limits and operational configuration/recovery requirements are satisfied.
- No real institutional config, production deployment, beta or merge has been authorized or performed for this branch.


### Phase 3.6 verification and merge update — 2027-01-02

- PR #15 `Phase 3.6: Discoverable passkey sign-in and atomic session issuance` was merged into `main` as merge commit `5d60b3a3233f33bd2120bc0c3dceadf827224945`.
- Final PR head: `2d26253d05ca0f5b23f6154e06ee2db8f1f0914f`.
- CI run `53201048550`: passed (Rust format, Clippy, workspace tests including PostgreSQL migrations/integration, frontend typecheck/build and pnpm audit).
- Security run `53201048544`: passed (Gitleaks and cargo-audit).
- Added PostgreSQL integration coverage for an unbound discoverable challenge, server-only ceremony state, and rejection of a malformed assertion without session issuance. This is not yet full end-to-end credential verification coverage.
- Continue with institutional OIDC configuration/secret resolution and sign-in callback; do not invent University of Isfahan issuer/client values. Keep production login disabled until real config, policy and operational gates are supplied and verified.



### Phase 3.7 — callback replay integration follow-up (2027-01-02)

- [x] Re-read the current GitHub branch, PR #16, recent commit history, CI jobs and the exact failing Rust formatting log before continuing.
- [x] Corrected the three rustfmt differences in `crates/infrastructure/src/account_links.rs`; commit: `6e6b25f60926d78f8eacab52ccbd36bc7ab41761`.
- [x] Added PostgreSQL-backed API callback coverage proving an OIDC provider error consumes the state once, writes one consume audit event and rejects replay; commit: `375992af00af1526d68f8b5299015ebd5fb39ca7`.
- [x] Updated `docs/PHASE_3_7_PROGRESS_REPORT.md` with the new test and remaining callback/rate-limit work.
- [ ] Verify CI and Security on the latest documentation-inclusive SHA before any merge.
- [ ] Full successful mock-provider callback coverage, rate limiting, provisioning/recovery policy, operational SSO runbook and official University of Isfahan OIDC values remain open.


### Phase 3.7 — CI formatting repair and OIDC operations runbook (2027-01-02)

- [x] Re-read the exact GitHub Actions formatting failure for commit `59a287d7ab06a96e74d94fcd6cba3b7b180e82fd`; corrected all four rustfmt differences in `crates/api/src/oidc_auth.rs`.
- [x] Formatting correction commit: `dc4e1860f2781db5120090cd5e08c3b743324c06`. Security passed on this exact SHA; CI was running when the follow-up documentation commits were added.
- [x] Added `docs/runbooks/institutional-oidc.md` with preconditions, exact runtime configuration requirements, official-provider validation, secret-manager handling, client-secret/protocol-key rotation and incident response.
- [x] Updated `docs/PHASE_3_7_PROGRESS_REPORT.md`.
- [ ] Verify CI and Security on the latest documentation-inclusive SHA before merge.
- [ ] Public OIDC rate limiting, successful/rejected mocked-provider HTTP integration tests, and explicit account recovery/provisioning policy remain incomplete.
- [ ] Official University of Isfahan OIDC metadata/credentials and an authorized sandbox remain external prerequisites. Do not invent these values or enable an unverified provider.


### Phase 3.7 — follow-up Clippy correction (2027-01-02)

- [x] Latest CI after the rustfmt repair reached Clippy; the only reported issues were two `uninlined_format_args` warnings in the new PostgreSQL account-link test.
- [x] Corrected both format strings in `crates/infrastructure/src/account_links.rs`; commit `305e1f85674f7f8ec64d1a8eb91d689f0ec9e252`.
- [x] Updated the Phase 3.7 progress report.
- [ ] Re-run and verify all CI jobs, including PostgreSQL integration tests, and Security on the latest documentation-inclusive SHA before merging PR #16.


### Phase 3.7 — PostgreSQL regression closure (2027-01-02)

- [x] Restored 14-day idle expiry in the final session resolver after the authentication-time migration.
- [x] Corrected the synthetic rotation token fixtures to match the strict alphanumeric bearer-token contract.
- [x] Changed rotated-session creation time to `GREATEST(clock_timestamp(), v_authenticated_at)` so the authentication-before-creation constraint remains true even in long-running transactions.
- [x] Updated the session-resolution integration test to read security outbox assertions under the test-owner role, then return to the ordinary runtime role. The runtime role deliberately has no outbox SELECT permission.
- [x] Corrected all OIDC test fixture tokens to the production alphanumeric format.
- [x] Final code SHA `226ce22546df5efaccf1e361223182efc7d1b8d8`: CI `53317887914` passed; Security `53317887946` passed.
- [ ] Final documentation-inclusive SHA still needs CI/Security verification before merge.
- [ ] Public OIDC rate limiting, successful mocked-provider HTTP integration, provisioning/recovery policy, official university OIDC values and operational review remain release blockers.


### Phase 4 follow-up — executable worker host (2027-01-02)

- [x] Added `crates/worker` to the Rust workspace with executable `uimate-worker`.
- [x] Worker uses separate `JOB_DATABASE_URL`, `OUTBOX_DATABASE_URL` and `AUDIT_DATABASE_URL` pools with least-privilege roles.
- [x] Added graceful Ctrl+C shutdown, structured logs, periodic security outbox dispatch, durable system queue claims and bounded outbox dispatch jobs.
- [x] Fixed the worker shutdown branch to match the successful Ctrl+C signal result.
- [x] Updated `.env.example`, README and Phase 4 progress report; added `docs/PHASE_4_WORKER_RUNTIME.md`.
- [ ] Verify workspace fmt/Clippy/tests and PostgreSQL integration on the latest branch SHA.
- [ ] Academic connector handlers, sync job execution, connector credential lifecycle and authorized institution adapter remain outstanding.


### Phase 4 worker runtime — CI repair and verification (2027-01-02)

- [x] CI caught `clippy::single_match_else` in the durable job dispatcher; converted the outer match to a direct job-type condition.
- [x] CI caught an extra closing brace and formatting drift introduced during that refactor; rewrote the dispatch block with the correct structure.
- [x] Latest worker code SHA `89dfa5401060cf53815c8bd04950c8918cf9b09b`: CI `53318753075` passed (Rust fmt, Clippy, all workspace tests, PostgreSQL integration, frontend typecheck/build); Security `53318753172` passed.
- [x] Corrected `docs/PHASE_4_PROGRESS_REPORT.md` to distinguish the implemented worker host from the still-missing academic connector handler.
- [ ] Verify CI/Security on the final documentation-inclusive PR #18 head before merge.
- [ ] Do not call Phase 4 complete: no academic sync handler, credential vault, official LMS adapter, live sync journey, worker deployment or dead-letter operator drill exists yet.
