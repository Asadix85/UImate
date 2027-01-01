# UImate — Phase 0 Discovery Report

> Status: **Discovery completed — static repository audit; implementation not started**
>
> Date: 2027-01-01
> Legacy reference: Asadix85/lms-assistant @ b54fcc3e7b29df3eed263f3c4311a86507193492
> Destination: Asadix85/UImate
> Scope: read-only source, repository, workflow, architecture, security-surface and UX review

## 1. Executive summary

UImate is a substantial product migration, not a greenfield CRUD application. The legacy repository contains a working multi-user academic assistant with a desktop client, FastAPI web API, SQLite persistence, a large vanilla-JavaScript SPA, LMS and Quera integrations, background synchronization, a Telegram Mini App, a Telegram bot bridge, PWA behavior, exports, support, administration, a resource library and campus-map functionality.

The correct strategy is to preserve domain behavior and user value while replacing the architecture incrementally. Do not port the old file structure or reproduce every legacy implementation detail. Build a clean Rust modular monolith and a component-based React frontend, then migrate verified vertical slices against sanitized fixtures and explicit acceptance tests.

The most important architectural change is moving from process-local state and a local SQLite file to durable PostgreSQL-backed state and jobs. The most important security change is moving from one application secret and process-local protections to managed key lifecycle, strong authentication, consistent authorization, distributed abuse controls, signed service-to-service requests and auditable operations. The most important UX change is converting the current feature-rich but monolithic interface into a coherent design system with predictable student journeys, clear sync freshness, accessibility and first-class Persian/RTL and English/LTR.

**No application code was changed, no production system was accessed, no deployment was performed, and no live LMS credentials or user data were used.**

## 2. Repositories and inspected revisions

### Legacy repository

- Repository: https://github.com/Asadix85/lms-assistant
- Default branch: master
- Inspected commit: b54fcc3e7b29df3eed263f3c4311a86507193492
- Repository tree at inspected revision: 4,364 entries.
- The inspected revision is dated 2026-12-22.
- Main implementation languages: Python and JavaScript.
- The default branch includes desktop, web, Telegram and operational tooling.

Relevant branches observed include master, feature/postgresql-migration, feature/telegram-mini-app, feature/telegram-mini-app-v2, feat/telegram-first-login, fix/telegram-api-base, fix/telegram-admin-role-refresh and chore/track-tgcloud-runtime.

The branch named feature/postgresql-migration is not a usable migration baseline. GitHub comparison reports it as diverged, two commits ahead and 43 commits behind master; the ahead-only file comparison reports only a .gitignore change. Its tree still contains the SQLite/Python storage implementation, not a completed Rust/PostgreSQL implementation. Do not merge it into the new architecture or assume it contains a ready PostgreSQL migration.

### Destination repository

- Repository: https://github.com/Asadix85/UImate
- Default branch: main
- Architecture documentation branch: docs/uimate-architecture-roadmap
- Architecture review PR: https://github.com/Asadix85/UImate/pull/1
- PR #1 is open and draft; it is not merged.
- The destination main branch remains a minimal shell. The architecture branch contains the product architecture, roadmap and master engineering prompt.
- No application runtime, frontend, backend, database schema or CI pipeline has been introduced into UImate yet.

### Review method and limits

The review inspected repository metadata, recursive file trees, selected source modules, database schema/migrations, API routers, Telegram integration, CI workflows, project documentation, tests and the relevant branch comparison.

This was a static source review. It did not include running the application, executing pytest, testing the production LMS, inspecting a live Render dashboard or database, reviewing hosting secrets, running a dependency audit, performing a penetration test, or conducting usability sessions. Findings below distinguish confirmed source facts from risks that still require runtime verification.

## 3. Current-state architecture

### 3.1 Components

1. **Desktop application:** Python/PySide6 client with local credential storage through keyring where available.
2. **Core domain and collectors:** Python models, LMS HTTP clients, authentication, HTML parsers, collectors and synchronization services.
3. **Web backend:** FastAPI routers, session manager, repositories and SQLite persistence.
4. **Web frontend:** one large HTML/CSS/JavaScript SPA with hash routing, a custom Liquid Lens visual system, a PWA shell and a shared Telegram runtime adapter.
5. **Telegram:** Telegram Serverless hosts the static frontend and bot handlers. The bot bridge calls the FastAPI API using a shared secret.
6. **External systems:** University LMS hosts lms3/lms4/lms5 and Quera.
7. **Operations:** GitHub Actions, local database backup scheduler, environment configuration and deployment notes.

### 3.2 Simplified current flow

    Browser / Telegram Mini App
              |
       Vanilla JS SPA
              |
        FastAPI REST API
          /          \
   SQLite database   SessionManager
                         |
                  in-memory assistants
                         |
                  sync threads / SSE
                         |
                  LMS / Quera

Telegram Serverless is currently a static hosting and bot-adapter layer. Its checked-in database schema is only a scaffold and does not define a second academic-data store. The Telegram bot bridge forwards actions to FastAPI; it does not own the canonical student data.

### 3.3 Current stack inventory

| Area | Current implementation | Migration implication |
|---|---|---|
| Backend | Python 3.11+, FastAPI, httpx, Pydantic | Rebuild core services in Rust; preserve connector behavior through contracts and fixtures |
| Storage | SQLite, custom sequential migrations, repositories | Design a fresh PostgreSQL schema; do not mechanically translate SQLite |
| Web UI | Vanilla JS, HTML, large CSS stylesheet | Rebuild as React/TypeScript components while preserving useful workflows and visual identity |
| Desktop | PySide6 | Not part of the currently agreed web + Telegram target; product-owner decision required on retirement |
| Telegram Mini App | Shared static SPA plus Telegram runtime adapter | Keep one shared frontend; isolate Telegram-specific APIs in an adapter |
| Telegram bot | Serverless JavaScript handlers calling FastAPI | Keep thin; strengthen service authentication and delivery reliability |
| Background sync | SessionManager, threads, in-memory progress and state | Replace with durable jobs, persisted run state, leases and retries |
| Tests | pytest, limited Telegram syntax checks | Add API, database, frontend, browser, accessibility and security coverage |
| CI | GitHub Actions | Establish deterministic, required quality and security gates |
| Deployment | Environment-based configuration and hosting notes | Create explicit dev/staging/prod topology and deployment-as-code after budget/hosting decisions |

## 4. Feature inventory and migration priority

The following capabilities are present in the legacy source tree, documented product behavior, or both. Their exact production readiness was not re-tested in this static audit.

| Capability | Legacy evidence | Proposed treatment |
|---|---|---|
| LMS login and account identity | Auth routes, LMS client, user repository | Preserve the initial account-proof flow; introduce stronger UImate-native sessions |
| Multiple LMS hosts | lms3/lms4/lms5 connector logic | Move into institution-specific connector configuration |
| Courses and terms | Course models, collector, repository, API | Core MVP |
| Schedules and class locations | Schedule parser, course schedule repository | Core MVP |
| Assignments and manual tasks | Assignment model/repository/routes and UI | Core MVP |
| Calendar and events | Event model/routes, ICS export | Core MVP |
| Dashboard and daily brief | Dashboard builder and SPA | Core MVP; redesign around next actions and freshness |
| LMS content and announcements | Content and wall collectors/parsers/routes | Core MVP or immediately following slice |
| Change history | Change model/repository and UI | Core MVP |
| Quera | Quera client, cookie/session handling, sync and routes | Preserve behind a separate connector; decide whether it is MVP or v1.1 |
| Telegram Mini App | Verified initData, account linking, shared UI runtime | Core access channel |
| Telegram bot actions | Assignments, posts, events, courses, manual-task handoff, sync, settings, logout | Preserve useful actions; harden bridge and authorization |
| Notifications and summaries | Existing scripts and workflow files | Rebuild as durable, user-configurable delivery jobs |
| Resource library | Items, ratings, comments, reports, moderation | Phase after academic core |
| Campus map | Place catalog, map UI and places router | Later slice; router registration gap exists in current API wiring |
| Support tickets | User and admin support routes | Later slice or minimal operational MVP |
| Admin | User roles, active status, session revocation, support and library moderation | Minimum secure operations console; stronger admin authentication |
| Export and account deletion | Account export, delete and session revocation | Core privacy requirements |
| PWA/offline shell | Manifest and service worker | Keep installability; define offline behavior carefully |
| Desktop GUI | PySide6 pages and widgets | Do not migrate by default; decide whether web/PWA replaces it |

### 4.1 Important legacy functional gap

A places router exists at src/web/routers/places.py and defines /map/places endpoints, but the inspected FastAPI application does not import or include that router. The frontend/demo references map data, but the production API wiring shown in app.py does not register this router. Treat the map as a feature requiring functional verification and migration, not as confirmed end-to-end behavior.

### 4.2 Domain concepts to preserve

- User identity and linked Telegram identity.
- Institution, LMS host, academic term, course and enrollment.
- Source account and connector configuration.
- Assignment, manual task, event, schedule, announcement, content and change.
- Sync run, stage, checkpoint, source provenance and sync freshness.
- Notification preference and delivery record.
- Learning resource, rating, comment, report and moderation state.
- Support ticket/message, role, session and audit event.

The normalized domain model must not depend on LMS HTML structure, CSS selectors, source-specific identifiers or Quera response formats.

## 5. Data and persistence findings

### 5.1 Existing storage

The current application uses SQLite and a custom migration sequence through version 13. The baseline schema contains user/session/secret records, courses, members, content, events, changes, settings, posts, assignments, Quera records, schedules, support and library data. Later migrations add Telegram identity/linking and proxy-navigation tables.

Many academic records are scoped by user_id and use composite keys. Repositories generally accept a user ID, which is a useful isolation pattern. However, SQLite does not provide PostgreSQL Row-Level Security, and the current isolation guarantee depends on every query and mutation applying the correct user scope.

### 5.2 Target data principles

- PostgreSQL is the single authoritative application database.
- Use explicit user and institution ownership columns and foreign-key constraints.
- Enforce ownership in domain services and repository interfaces; evaluate RLS as an additional barrier with connection-pool-safe tenant context.
- Use relational tables for core entities and JSONB only for source snapshots or genuinely flexible metadata.
- Store timestamps as timestamptz in UTC; localize Jalali/Gregorian display at the boundary.
- Make source identity/provenance explicit so LMS records can be deduplicated and reconciled.
- Use transactions for sync state transitions and data ingestion.
- Use a transactional outbox for notifications and other side effects.
- Define retention, export, deletion, encrypted backups and restore drills before public launch.

### 5.3 Data migration

No assumption should be made that the old SQLite file can be copied directly into the new schema. First create a field mapping and sanitized fixtures. Decide whether real legacy user records must be migrated. If data migration is required, build a repeatable, idempotent import tool with validation and a rollback/backup plan. Never copy real passwords, LMS cookies or Telegram tokens into fixtures.

## 6. Synchronization and reliability findings

The current SessionManager maintains LMS assistant objects, active sync state, progress, results and subscriber queues in process memory. Sync work runs in threads and progress is streamed or polled. This is a practical implementation for a small single-instance deployment, but it is not a durable distributed job system.

Consequences:
- A process restart can lose active sync progress and in-memory connector sessions.
- A multi-instance deployment cannot coordinate work through process-local locks or sets.
- A request accepted just before a process restart may not have durable execution state.
- Telegram Serverless tasks are not an appropriate sole job system for critical synchronization: the project guidance says tasks run at most once and do not receive automatic retries.
- A backup scheduler inside the API process is not a substitute for managed database backups and tested point-in-time recovery.

Target design:
1. Persist a sync run before acknowledging the request.
2. Persist stage, cursor/checkpoint, counters, attempt count, timestamps and a safe error code.
3. Acquire per-account leases/locks and use idempotent stages.
4. Use bounded concurrency, source-specific rate limits, timeouts and retry classification.
5. Commit normalized data and outbox events transactionally.
6. Deliver notifications from durable jobs with deduplication/idempotency keys.
7. Expose queued/running/partial/failed/succeeded state and last-success timestamp to the UI.
8. Recover expired leases and retry eligible jobs after worker restart.

Start with PostgreSQL-backed jobs and an outbox. Evaluate Apalis against a small, explicit PostgreSQL queue design during Phase 1. Do not introduce Redis merely to implement the first durable queue.

## 7. Security discovery and threat model

### 7.1 Existing positive controls

- LMS and Quera secrets are encrypted in the SQLite layer using Fernet.
- Production configuration requires an application secret to be present.
- Session tokens are random opaque values; the database stores token hashes rather than raw session tokens.
- Web session cookies are HttpOnly and SameSite=Lax.
- Telegram Mini App initData is HMAC-verified on the backend, rejects duplicate fields and checks auth_date freshness.
- Telegram linking uses short-lived, hashed, one-time codes and uniqueness constraints between Telegram identity and UImate user.
- Telegram access tokens are kept in memory by the frontend runtime rather than localStorage.
- The LMS proxy has an explicit host allowlist, rejects URL userinfo and nonstandard ports, and uses short-lived hashed navigation tickets.
- Most academic repositories and routes use explicit user IDs.
- Account export excludes secrets; account deletion and session revocation routes exist.
- Admin actions include role checks and some audit events.
- The repository ignores .env, database files, backups, admin_credentials.txt and the local Telegram project secret file.

These are useful foundations, not proof that the application is secure.

### 7.2 Findings requiring remediation or verification

Severity is a planning priority based on source review, not a CVSS score or proof of exploitability.

| ID | Priority | Finding | Required target control |
|---|---|---|---|
| SEC-01 | High | LMS passwords and session cookies are retained in the application database, encrypted using a key derived from one environment secret. No key versioning/rotation or managed KMS lifecycle was identified. | Minimize retained credentials; prefer revocable LMS session material where possible; envelope encryption, managed key storage, key versioning/rotation, restricted decrypt permissions and audited access |
| SEC-02 | High | Telegram bot bridge authenticates requests with a shared static secret while the request body supplies telegram_user_id. Compromise of that secret could allow impersonation of linked Telegram identities at the bridge boundary. | Signed requests with timestamp, nonce/replay protection, key rotation and narrow scopes; preferably use a verifiable per-user Telegram identity/session boundary |
| SEC-03 | High | Production cookie security defaults to false unless LMS_COOKIE_SECURE is explicitly set. The startup check logs an error when it is false rather than refusing production startup. | Secure cookies must be mandatory in production; fail startup if secure transport/cookie policy is misconfigured |
| SEC-04 | High | Admin sessions use the same broad session model as ordinary users; no MFA/step-up authentication was identified for privileged actions. | Passkeys/WebAuthn or MFA for admins, step-up for destructive actions, privileged session policy and auditable recovery |
| SEC-05 | Medium | Login rate limiting is process-local. It will not coordinate across workers/instances and can reset on restart. | Shared rate-limit store or gateway enforcement, account/IP/device dimensions, abuse telemetry and bounded cleanup |
| SEC-06 | Medium | Client IP extraction trusts the first X-Forwarded-For value directly. This is safe only when the reverse-proxy trust boundary is configured and untrusted clients cannot control the accepted value. | Configure trusted proxy hops; derive client IP only from trusted ingress; test spoofed forwarded headers |
| SEC-07 | Medium | No dedicated CSRF token mechanism or universal Origin validation was identified for all cookie-authenticated state-changing endpoints. SameSite=Lax is present and one linking endpoint checks Origin, but this should not be the only defense. | CSRF tokens or a rigorously enforced origin strategy for cookie-authenticated mutations; keep Telegram Bearer flows separate |
| SEC-08 | Medium | A global browser security-header/CSP policy was not identified in the FastAPI app. The proxy-generated HTML has its own CSP, but this does not establish a policy for the main SPA. | Define and test CSP, HSTS, X-Content-Type-Options, Referrer-Policy, Permissions-Policy and framing policy per deployment surface |
| SEC-09 | Medium | The Telegram bridge uses a static shared secret and does not show request timestamp/nonce replay controls or a dedicated rate limiter at that endpoint. | Signed, expiring, replay-resistant service requests and endpoint rate limits |
| SEC-10 | Medium | The LMS proxy allowlist is a good starting control, but DNS resolution, redirect revalidation, egress restrictions and hostile-response limits require explicit tests. | Revalidate every redirect and resolved destination; restrict IP ranges/ports; cap response size/time; prevent credential forwarding to untrusted destinations |
| SEC-11 | Medium | Sensitive bootstrap admin credentials are written to a plaintext local file. The file is ignored by Git, but filesystem permissions, one-time display, secure rotation and deletion are not enforced by that fact alone. | One-time bootstrap secret delivery, restrictive file permissions, mandatory rotation, no log fallback and documented recovery |
| SEC-12 | Medium | Frontend assets load some third-party scripts/styles from CDNs without visible Subresource Integrity attributes in the inspected HTML. | Pin and review dependencies; bundle where practical or use SRI and strict CSP for unavoidable external assets |
| SEC-13 | Medium | Existing tests cover selected auth/Telegram cases, but no broad cross-user authorization matrix, IDOR suite, admin abuse suite or fuzz suite was identified. | Negative authorization tests for every resource family, fuzzing of parsers/URL validation and API security regression suite |
| SEC-14 | Medium | The existing CI secret scan only checks whether a root .env file is tracked; it is not a general secret scanner or dependency/SCA policy. | Secret scanning, dependency and license review, static analysis, SBOM and vulnerability update workflow |
| SEC-15 | Medium | Test suite includes tests that log into real LMS services, while the primary CI workflow supplies placeholder LMS credentials and runs the full test directory. This makes CI dependent on external services and non-test credentials. In addition, tests/test_sync.py calls SyncService with two arguments while the inspected constructor requires user_id, so that test appears out of sync with the current implementation. The workflow was not executed during this static review. | Separate deterministic mocked tests from explicitly gated integration tests; never require a real student account in pull-request CI |
| SEC-16 | Medium | Telegram token lifetime is 24 hours and the browser keeps it only in memory. A WebView reload or process eviction loses that token; re-auth then depends on fresh Telegram initData. The observed user experience needs lifecycle testing. | Define access/refresh rotation, revocation and WebView lifecycle behavior; recover transparently when a Mini App is reopened without silently weakening initData freshness |
| SEC-17 | Medium | The app has user-scoped repositories, but no database-level tenant policy exists in SQLite and broad isolation tests are limited. | Central authorization policy, scoped repository types, PostgreSQL RLS as defense in depth, and systematic cross-user negative tests |

### 7.3 Threat model summary

| Asset | Trust boundary / abuse case | Impact | Required defense |
|---|---|---|---|
| LMS credentials and cookies | Database, backups, logs, worker memory or key compromise | Account compromise and exposure of academic records | Minimize, encrypt, rotate keys, restrict access, redact logs and encrypt backups |
| UImate sessions | Browser, Telegram WebView, shared devices, stolen token | Account takeover | Opaque short-lived sessions, HttpOnly cookies, rotation/revocation, CSRF protection, device/session management |
| Telegram identity | initData replay, account-linking race, forged bridge request | Account linking to wrong user or cross-user access | Server HMAC verification, freshness, one-time link codes, signed bridge requests, replay defense |
| User academic records | IDOR, guessed IDs, missing user scope, bulk/export endpoints | Cross-user data disclosure or modification | Domain authorization, scoped repositories, foreign keys, RLS defense-in-depth, negative tests |
| LMS proxy | Malicious URL, redirect, DNS manipulation, oversized response | SSRF, credential leakage, resource exhaustion | Allowlist, redirect/IP revalidation, egress policy, timeouts and response caps |
| Admin controls | Session theft, weak recovery, role escalation | System-wide compromise | MFA/passkeys, step-up, least privilege, audit events and protected recovery |
| Background jobs | Duplicate, lost, delayed or forged job | Duplicate sync, stale data, notification spam | Durable queue, leases, idempotency, retries, outbox and delivery deduplication |
| Build and dependencies | Compromised package/CDN/action | Supply-chain compromise | Lockfiles, pinned actions, SCA, secret scan, SBOM and controlled releases |
| Backups and exports | Public storage, overbroad permissions, accidental logs | Bulk personal-data exposure | Encryption, private storage, scoped access, retention and restore drills |

### 7.4 Data classification

| Class | Examples | Handling |
|---|---|---|
| Restricted secrets | LMS passwords/cookies, Telegram bot tokens, encryption keys, session tokens | Never expose to frontend/logs; encrypt at rest; least-privilege access; rotation and deletion policy |
| Confidential personal/academic | Student identity, course enrollment, grades/progress if later collected, assignments, private announcements, support tickets | Per-user authorization, tenant isolation, purpose limitation, retention and export/deletion controls |
| Internal operational | Sync diagnostics, job metadata, audit events, service metrics | Redaction, restricted operator access, bounded retention |
| Public | Published campus locations and public learning resources | Validate content, moderate user submissions, preserve provenance and licensing |

Do not collect grades, identity attributes or other academic data merely because an LMS exposes them. Collect only what a defined user workflow requires.

### 7.5 Roles and permission baseline

| Role | Allowed scope |
|---|---|
| Student/user | Own profile, linked accounts, academic records, tasks, preferences, sessions, exports and deletion |
| Moderator | Explicitly assigned community/resource moderation; no access to LMS credentials or unrelated academic records |
| Support operator | Support tickets and minimum account diagnostics; no secret decryption by default |
| Administrator | User/role management, moderation and system configuration; sensitive actions require step-up and audit |
| Worker/service identity | Narrow machine permissions for assigned jobs only; no interactive admin privileges |

Support and moderation must not implicitly grant full administrator access. A support operator should not be able to read LMS credentials.

## 8. User experience discovery

### 8.1 What should remain

The legacy product already has useful interaction patterns: daily brief, course and assignment views, calendar, command palette, undo, bulk operations, saved views, empty states, loading feedback, light/dark/system themes, keyboard navigation, responsive navigation and reduced-motion handling. Preserve the useful behavior and the recognizable Liquid Lens visual identity.

Do not reproduce the current one-file implementation. The inspected frontend has a single app.js of roughly 1.1 MB and a single style.css of roughly 870 KB, with no React/Vite component build in the current package manifest. This increases the cost of code navigation, route-level loading, isolated testing and long-term component consistency.

### 8.2 Experience principles

1. The dashboard answers three questions immediately: What needs attention? What happens next? How fresh is this information?
2. One obvious primary action per context; avoid competing calls to action.
3. Progressive disclosure: essential information first, advanced settings only when needed.
4. Use plain Persian error messages with a useful next step; never show stack traces.
5. Clearly distinguish queued, running, partial, failed and last-successful sync states.
6. Keep notifications configurable by category, channel, quiet hours and frequency.
7. Use restrained motion and glass effects. Contrast and legibility always outrank decoration.
8. Persian/RTL and English/LTR are first-class. Test mixed-direction content, numbers, dates, punctuation and forms.
9. Mobile-first navigation, safe-area support and real Telegram client testing.
10. WCAG 2.2 AA is the target: keyboard access, visible focus, semantic controls, screen-reader labels, contrast, reduced motion, zoom/reflow and touch targets.
11. Every critical view has loading, empty, error, retry, offline/degraded, success and stale-data states where relevant.
12. No manipulative engagement mechanics or notification spam.

### 8.3 Critical student journeys

#### Journey A — First-time onboarding

1. Student opens UImate on web or Telegram.
2. UImate explains what it does and what LMS access is needed.
3. Student proves control of the institutional LMS account.
4. UImate explains exactly what data it will collect and why.
5. Student chooses notification preferences and timezone.
6. First sync begins with visible stages and an estimated/qualitative progress state.
7. Student lands on a useful dashboard, even if some connector stages fail.

Acceptance: onboarding can be completed on a phone; password is never logged; errors identify whether the problem is credentials, LMS availability or account linking; user can revoke the connection.

#### Journey B — Daily dashboard

1. Student opens the app.
2. The dashboard shows today's classes, upcoming deadlines, overdue tasks and important announcements.
3. Every data group indicates when it was last updated.
4. The next useful action is visually obvious.
5. A failed or stale connector is visible without hiding otherwise usable data.

Acceptance: the user can understand today's priorities without opening multiple pages.

#### Journey C — Assignment management

1. Student filters assignments by course, due date and status.
2. Student opens details and follows the original LMS source.
3. Student can create a manual task and associate it with a course.
4. Student marks a task complete and can undo the action.
5. Deadline reminders respect the user's preferences and timezone.

Acceptance: common task actions are fast, keyboard accessible and usable on a narrow mobile viewport.

#### Journey D — Sync recovery

1. Student starts or observes synchronization.
2. UImate displays persisted progress and the last successful sync.
3. If the LMS is unavailable, the rest of the product remains usable.
4. The user sees what failed and whether retry is automatic or manual.
5. Worker restart does not erase the run record or duplicate imported records.

Acceptance: sync state survives API/worker restart and repeated delivery.

#### Journey E — Account and security

1. Student reviews linked LMS and Telegram accounts.
2. Student sees active sessions/devices and can revoke them.
3. Student can change notification/privacy settings.
4. Student exports data or requests account deletion.
5. Sensitive actions require re-authentication/step-up where appropriate.

Acceptance: no hidden data-retention behavior; clear explanation of what deletion removes and what legal/operational retention may remain.

### 8.4 Proposed navigation model

Primary mobile navigation should expose the highest-frequency student tasks: Home, Courses, Tasks, Calendar and More. Desktop can use a persistent sidebar with the same information architecture. Search/command palette is a secondary accelerator, not the only way to discover features.

Suggested dashboard hierarchy:
- Today / next action hero.
- Upcoming deadlines and overdue work.
- Today's class timeline.
- Important course announcements.
- Sync freshness and recoverable warnings.
- Quick actions: add task, open calendar, sync now.

Do not put every statistic, every module and every administrative control on the home screen.

## 9. Recommended target architecture

### 9.1 Accepted direction

The product owner has approved the major stack change. Use this as the working architecture baseline:

- Rust stable modular monolith for backend and workers.
- Axum + Tokio for HTTP and async runtime.
- SQLx with PostgreSQL as the only authoritative application database.
- React + TypeScript + Vite for the shared web and Telegram Mini App frontend.
- Tailwind CSS and shadcn/ui built on Radix primitives, with a custom UImate design system.
- TanStack Query for server state; TanStack Router for routes.
- React Hook Form + Zod for forms and client-side validation.
- REST API with OpenAPI contract.
- PostgreSQL-backed durable jobs and transactional outbox initially.
- S3-compatible object storage only when file/export needs justify it.
- Structured tracing/logging and OpenTelemetry-compatible observability.
- GitHub Actions for required checks and release gates.

### 9.2 Recommended engineering tools

| Concern | Recommended tool or approach | Notes |
|---|---|---|
| Rust toolchain | Stable Rust, rustfmt, Clippy, Cargo.lock | Pin toolchain and commit lockfiles |
| HTTP | Axum, Tokio, tower-http | Timeouts, request IDs, tracing, compression and carefully configured CORS |
| Database | PostgreSQL + SQLx | Explicit transactions, compile-time query checking where practical, versioned migrations |
| API docs | utoipa/OpenAPI | Generate and validate contract; generate typed frontend client |
| Authentication | WebAuthn/passkeys where supported; Argon2id for password fallback | LMS account proof is distinct from ongoing UImate authentication |
| Secrets | Managed KMS/key manager, envelope encryption, secrecy/zeroize patterns | No secrets in source, logs, browser storage or fixtures |
| HTTP integrations | reqwest with rustls | Explicit host allowlists, timeout and response limits |
| HTML parsing | scraper/selectors behind connector contracts | Fixture-driven parser tests; no source HTML leaks in test artifacts |
| Frontend package manager | pnpm | Reproducible workspace and lockfile |
| Frontend testing | Vitest, Testing Library, Playwright | Unit/component and real browser journeys |
| Accessibility | axe-core plus manual keyboard/screen-reader review | Automated checks do not replace human review |
| UI documentation | Storybook if component complexity justifies it | Use for shared design-system review, not as a mandatory runtime dependency |
| Static analysis | Clippy, cargo audit, cargo deny; TypeScript strict mode, ESLint or Biome | Pin tool versions and make CI checks required |
| Observability | tracing, structured JSON logs, OpenTelemetry | Redact PII and secrets |
| Job system | PostgreSQL queue/outbox; evaluate Apalis during foundation spike | Choose based on retry, lease, scheduling and operational evidence |
| Local environment | Docker Compose for PostgreSQL and local dependencies | Development convenience only; not a production deployment decision |

Do not pin package versions in this discovery report. Select supported stable versions when Phase 1 begins and commit the resulting lockfiles.

### 9.3 Logical modules

- Identity & Access
- Institutions & Tenancy
- Academic Catalog
- LMS Connectors
- Synchronization & Jobs
- Assignments & Tasks
- Calendar & Events
- Announcements & Content
- Communication & Notifications
- Quera Connector
- Learning Resources
- Campus Services
- Support & Administration
- Audit & Privacy

Keep modules in one deployable backend initially. A module boundary is not automatically a microservice boundary.

### 9.4 Authentication recommendation

Separate three concerns:

1. **Institutional proof:** validate the student's LMS account during initial linking.
2. **UImate authentication:** use passkeys/WebAuthn as the preferred ongoing sign-in mechanism where supported, with a carefully designed recovery method. A password fallback, if needed, must use Argon2id.
3. **LMS connector authorization:** store the minimum revocable session material needed for background synchronization. Do not retain the LMS password if a supported session/token approach can satisfy the workflow. If password retention is unavoidable, explain it clearly, make it revocable and encrypt it with managed key lifecycle.

Web sessions should be opaque, database-backed, HttpOnly and Secure cookies with CSRF protection and rotation. Telegram should exchange freshly verified initData for a scoped UImate session. Do not use long-lived JWTs as a substitute for revocable server-side sessions.

### 9.5 Deployment topology

Initial topology:
- One Rust API service.
- One Rust worker service, possibly the same binary with a different command.
- Managed PostgreSQL with automated backups and tested restore.
- Static frontend hosting/CDN.
- Optional S3-compatible storage for files/exports.
- Telegram Bot API integration and a thin Telegram adapter if it remains useful.

No production hosting provider is selected by this report. The legacy frontend currently points its API base to uimate.onrender.com, while legacy Telegram documentation also refers to uimate.ir in places and the bot bridge hardcodes uimate.onrender.com. Resolve the canonical API origin and deployment configuration before launch. The repository does not contain enough deployment-as-code evidence to verify persistent disk, database backup, region, TLS or current production environment settings.

Do not assume a free ephemeral application filesystem is safe for primary data. Production database durability must not depend on a container filesystem.

## 10. MVP scope proposal

### MVP — student academic core

1. Secure identity, account linking, session/device management and privacy controls.
2. Institution configuration and one fully supported LMS connector for the initial institution.
3. Courses, terms and schedules.
4. Durable sync runs with checkpoints and clear freshness.
5. Assignments, manual tasks and completion/undo.
6. Calendar and events.
7. Dashboard/daily brief.
8. Announcements, content and change history.
9. Shared web + Telegram Mini App experience.
10. User-controlled Telegram notifications and delivery history.
11. Minimal admin and support operations required to run the service safely.
12. Export and account deletion.

### Post-MVP

- Quera integration after the primary LMS connector contract is stable, unless the product owner explicitly includes it in MVP.
- Resource library, ratings, comments and moderation.
- Campus map and campus services.
- Study groups and collaborative features.
- AI summaries, semantic search and personalized planning only after data quality and privacy controls are proven.

AI must cite source records, expose uncertainty, be opt-in and never silently change academic records.

## 11. Architecture decisions and open questions

### 11.1 Working decisions already approved in principle

- Replace the legacy Python/SQLite/Vanilla-JS architecture for the new product.
- Use Rust, PostgreSQL, React and TypeScript.
- Keep a modular monolith rather than microservices.
- Keep one shared web and Telegram frontend.
- Make security and UX first-class from Phase 0.
- Preserve the legacy repository as a behavioral reference; do not overwrite it.

### 11.2 Decisions requiring product-owner confirmation

1. **Initial institution scope:** launch with University of Isfahan as the first complete connector while making the domain model multi-institution capable, or require multiple institutions in the first public release?
2. **Desktop client:** retire the PySide6 desktop app in favor of responsive web/PWA + Telegram, or keep a desktop client as a supported product surface?
3. **Credential retention:** should background sync be allowed to retain LMS passwords when no durable token alternative exists, or should the user re-authenticate after session expiry?
4. **Quera:** MVP requirement or post-MVP connector?
5. **Legacy user data:** must existing user accounts and academic history be imported, or can the new system start clean and let users reconnect?
6. **Telegram role:** keep Telegram Serverless as a thin bot/static adapter, or move all bot delivery to a direct Bot API integration from the worker?
7. **Hosting and budget:** target provider, deployment region, expected initial user count, acceptable monthly budget and required availability.
8. **Account recovery:** available recovery channel and policy if a student loses both passkey and access to the institutional LMS.
9. **Data retention:** retention duration for academic records, sync snapshots, logs, audit events and deleted accounts.
10. **Notification defaults:** default categories, quiet hours, daily summary time and opt-in policy.

These questions do not block completing discovery, but decisions 1–8 affect scope, cost, security or migration design and must be settled before their implementation slices.

## 12. Phase 1 implementation file plan (not created)

The following is a proposed initial workspace. It is a plan only; none of these runtime files have been created.

    /
      Cargo.toml
      Cargo.lock
      rust-toolchain.toml
      pnpm-workspace.yaml
      package.json
      pnpm-lock.yaml
      .env.example
      .gitignore
      SECURITY.md
      CONTRIBUTING.md
      README.md
      crates/
        domain/
        application/
        infrastructure/
        api/
        worker/
      apps/
        web/
      migrations/
      infra/
        local/
      .github/
        workflows/
          ci.yml
          security.yml
      docs/
        adr/
        security/
        ux/

Phase 1 should add only the foundations required for a clean local bootstrap:
- Rust workspace and module boundaries.
- React/Vite workspace and strict TypeScript settings.
- Local PostgreSQL development environment and schema migration bootstrap.
- Health/readiness endpoints, configuration validation, structured logs and OpenAPI.
- CI for formatting, linting, tests, frontend typecheck/build, secret/dependency scanning and SBOM.
- Design tokens, localization/RTL foundations, application shell and accessible primitives.
- No unfinished domain feature scaffolding merely to populate directories.

## 13. Quality gates and definition of done

Every feature must include:
- A user story and measurable acceptance criteria.
- Explicit ownership/tenant permissions and negative authorization tests.
- Loading, empty, error, retry, stale and success states as appropriate.
- Unit and integration tests.
- Browser tests for critical journeys.
- RTL/LTR, responsive and accessibility checks.
- Observability for important asynchronous behavior.
- Migration and recovery notes.
- No secrets or personal data in logs, fixtures, screenshots or URLs.

Release blockers:
- Cross-user or cross-institution data leakage.
- Plaintext LMS credentials or tokens.
- Unverified Telegram identity or account linking.
- CSRF/SSRF or unsafe file handling in a sensitive flow.
- Non-durable or non-idempotent critical background jobs.
- Unrecoverable schema migration or untested database restore.
- Unresolved critical/high security findings.
- Broken keyboard/mobile/accessibility behavior in core student journeys.

## 14. Discovery exit status

| Deliverable | Status |
|---|---|
| Current-state architecture inventory | Completed from source/repository review |
| Feature inventory and migration priorities | Completed at product/module level |
| Data model and persistence review | Completed at schema/repository level |
| Security/privacy risk register | Completed as a static threat-model baseline; requires implementation verification |
| Existing behavior to preserve | Completed at capability level |
| MVP proposal | Completed; product-owner confirmation required for open scope items |
| User journeys and UX principles | Completed at flow/wireframe-description level |
| Decisions requiring product-owner approval | Listed above |
| Phase 1 file plan | Listed; no files created |
| Live security testing / load testing / usability testing | Not performed; planned for later phases |

**Phase 0 discovery is complete as a static repository and product audit.** It does not certify the legacy product or production deployment as secure. The next step is to confirm the open product decisions, record the ADRs, and begin Phase 1 foundations only after that review.

## 15. References inspected

Legacy repository source and documentation:
- README.md
- AGENTS.md
- pyproject.toml and package.json
- config/settings.py
- src/storage/schema.sql
- src/storage/migrations.py
- src/storage/database.py
- src/storage/repositories/user_repo.py
- src/web/app.py
- src/web/security.py
- src/web/session.py
- src/web/telegram_auth.py
- src/web/deps.py
- src/web/rate_limit.py
- src/web/routers/auth.py
- src/web/routers/telegram.py
- src/web/routers/telegram_bot.py
- src/web/routers/proxy.py
- src/web/routers/sync.py
- src/web/routers/courses.py
- src/web/routers/places.py
- src/services/sync_service.py
- src/services/credentials_manager.py
- web/index.html
- web/static/js/app.js
- web/static/js/telegram-runtime.js
- web/static/js/telegram-mini-app.js
- web/static/css/style.css
- tgcloud.jsonc
- tgcloud/schema.js
- tgcloud/handlers/message.js
- tgcloud/handlers/callback_query.js
- tgcloud/lib/bridge.js
- docs/TELEGRAM_MINI_APP_IMPLEMENTATION.md
- docs/RESTORE.md
- docs/tgcloud-sdk.md
- .github/workflows/ci.yml
- .github/workflows/telegram-mini-app-ci.yml
- tests/test_security_basics.py
- tests/test_auth.py
- tests/test_sync.py
- tests/test_telegram_auth.py
- tests/test_telegram_migration.py
- tests/test_telegram_proxy_navigation.py
- tests/test_bot_query_isolation.py
