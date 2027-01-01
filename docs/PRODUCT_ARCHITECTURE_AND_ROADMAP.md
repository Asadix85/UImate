# UImate — Product Architecture & Engineering Roadmap

> Status: **Proposal / architecture baseline — not an implementation**
>
> Date: 2027-01-01  
> Source product: [Asadix85/lms-assistant](https://github.com/Asadix85/lms-assistant)  
> Destination repository: [Asadix85/UImate](https://github.com/Asadix85/UImate)

## 1. Product direction

UImate should evolve from an LMS companion into a dependable **student life platform**: one personal workspace for academic work, university information, planning, collaboration, and student services.

The product should reduce fragmentation rather than become a collection of unrelated features. Its primary promise is:

**Know what matters, know what to do next, and keep university life organized in one place.**

The product must be:
- Student-first, mobile-first, Persian/RTL-ready, and accessible.
- Multi-university by design, without hard-coding one LMS or institution into the core domain.
- Useful as a web app and as a Telegram Mini App, with one shared product experience.
- Reliable with background synchronization, clear freshness indicators, recoverable failures, and user-controlled notifications.
- Modular enough to add new academic systems and student services without turning the codebase into a distributed system too early.
- Privacy-conscious: collect the minimum data, explain retention, isolate every user's data, and provide export/deletion controls.

### Product boundaries

**Core experience**
1. Personal dashboard / daily brief.
2. Courses, terms, schedules, and course details.
3. Assignments, deadlines, progress, and manual tasks.
4. Academic calendar and personal events.
5. LMS announcements, course content, and change history.
6. Telegram notifications and Mini App access.
7. Student resource library and campus information.
8. Account, privacy, preferences, support, and administration.

**Future expansion (after the core is reliable)**
- Study groups and collaborative planning.
- Shared notes and resource collections with moderation.
- AI-assisted summarization, search, and study planning with explicit user control.
- University-specific integrations and student service directories.
- Cross-platform notifications and calendar integrations.

Do not build all future features in the first release. The platform should make them possible without pretending they are already validated product needs.

## 2. Audit findings from the existing product

The current `lms-assistant` repository is not a blank prototype. Its README and source tree describe a substantial working product, including:
- FastAPI backend and a multi-user SQLite data layer with repositories and schema migrations.
- LMS and Quera collectors/parsers, synchronization orchestration, change detection, and per-user data.
- A large vanilla HTML/CSS/JavaScript web application with a distinctive Liquid Lens visual system.
- Courses, assignments, calendar, content, posts, changes, Quera, library, map, settings, support, admin, exports, and Telegram-related functionality.
- Telegram Mini App support with a shared web frontend, server-validated Telegram identity, and a memory-only access token in the browser.
- Tests, CI workflows, backups, security controls, and operational documentation.

Important architectural observations:
- The existing database implementation is SQLite, not PostgreSQL. SQLite has served the single-instance product, but PostgreSQL is the recommended authoritative database for the next multi-user, multi-instance product.
- The current UI is vanilla JavaScript. A component-driven frontend is justified for the next generation, but it must preserve the existing product's workflows and visual identity rather than replace them with a generic dashboard.
- The repository also contains Telegram Serverless JavaScript modules. They are a deployment adapter/integration, not a reason to duplicate core business logic or create a second source of truth.
- Existing LMS scraping/parsing behavior is valuable domain knowledge. It must be treated as a compatibility asset and migrated deliberately, not casually discarded during a rewrite.
- The destination UImate repository is currently a minimal shell. Keep the legacy repository intact as the reference implementation during the transition.

This is a repository-level review of the default branch and its documentation/source layout, not a full line-by-line security audit or production load test. Every implementation phase must validate assumptions against the actual code and tests.

## 3. Recommended target architecture

### 3.1 Architectural style: modular monolith

Start with a **modular monolith**, not microservices.

Deploy a small number of independently scalable processes from one well-structured codebase:
- API process.
- Background worker process.
- Scheduled task runner (can initially be the same worker process).
- Static frontend hosting/CDN.

Keep domain boundaries explicit inside the codebase. Split a module into a separate service only when a measurable scaling, security, team-ownership, or deployment requirement justifies it.

### 3.2 Technology baseline

| Layer | Recommendation | Why |
|---|---|---|
| Core backend | **Rust**, stable toolchain | Memory safety, predictable performance, efficient concurrency, low runtime overhead |
| HTTP/API | **Axum + Tokio** | Mature async ecosystem and clear composition with Rust services |
| Database access | **SQLx** | Async PostgreSQL access, typed queries, explicit transactions |
| Primary database | **PostgreSQL** (managed, supported current major) | Transactions, constraints, indexing, JSONB where appropriate, reliable concurrent writes, backup/restore, future multi-tenant growth |
| Schema migrations | **SQLx migrations** (or one consistently selected migration tool) | Versioned, reviewable, repeatable schema changes |
| Frontend | **React + TypeScript + Vite** | Component architecture, maintainability, shared web/Telegram UI, strong tooling |
| UI primitives | **shadcn/ui + Radix UI** | Accessible, composable primitives that can be customized rather than a rigid visual framework |
| Styling | **Tailwind CSS + design tokens/CSS variables** | Consistent responsive styling and fast iteration; retain UImate's own visual language |
| Client data | **TanStack Query** | Server-state caching, retries, invalidation, and loading/error states |
| Routing | **TanStack Router** | Typed route definitions and nested layouts |
| Forms/validation | **React Hook Form + Zod** | Consistent client validation; server remains authoritative |
| API contract | REST + OpenAPI | Straightforward browser/Telegram integration, generated clients, debuggability |
| Background work | PostgreSQL-backed jobs + transactional outbox; evaluate **Apalis** for Rust workers | Durable retries and scheduling without introducing Redis prematurely |
| File/object storage | S3-compatible object storage (e.g. R2) | Avoid storing large files/blobs in the relational database |
| Cache/rate limits | Start with PostgreSQL and process-local caches where safe; add Redis/Valkey only when measured need appears | Fewer services and lower operational burden in the first release |
| Search | PostgreSQL full-text search initially | Avoid operating a separate search cluster before it is needed |
| Observability | `tracing`, structured JSON logs, OpenTelemetry-compatible traces/metrics | Diagnose sync, API, and worker behavior in production |
| Testing | Rust unit/integration tests, API contract tests, Playwright browser tests | Validate business logic, integration boundaries, and user journeys |
| CI/CD | GitHub Actions | Reproducible formatting, linting, tests, security checks, and deployment gates |

Pin supported versions in lockfiles at implementation time. Do not chase a version number merely because it is newest.

### 3.3 Why Rust — and where not to force it

Rust should own the core API, domain services, synchronization orchestration, and worker processes. This gives UImate strong concurrency and resource efficiency without splitting the product into many services.

Do **not** rewrite every existing parser blindly. First isolate LMS-specific behavior behind a stable connector contract and compare the Rust implementation against fixtures captured from the existing Python collectors/parsers. If a Python-only integration is materially faster to preserve and safe to operate, keep it temporarily as a clearly bounded adapter/worker. Remove it only after feature parity and operational tests pass.

Do not create a Python/Rust microservice boundary just for theoretical purity. One deployable Rust application with a temporary, explicitly documented compatibility adapter is acceptable during migration.

### 3.4 Logical system map

```text
 Web browser ───────────────┐
                            ├── Shared React/TypeScript application
 Telegram Mini App ─────────┘          │
                                       │ HTTPS / REST / OpenAPI
                                       ▼
                              Rust API (Axum)
                                       │
                 ┌─────────────────────┼──────────────────────┐
                 ▼                     ▼                      ▼
           Domain modules       PostgreSQL              Object storage
       identity / academics     source of truth          files / exports
       assignments / calendar   tenant isolation
       integrations / library   transactions
       notifications / admin
                 │
                 ▼
       Transactional outbox + durable job queue
                 │
                 ▼
          Rust background workers
       LMS sync / retries / reminders
       Telegram delivery / scheduled jobs
                 │
                 ▼
       External LMS / Quera / Telegram APIs
```

Telegram Serverless may remain as a thin Telegram-facing adapter if it provides useful platform capabilities. It must not own a parallel copy of student/course/assignment data. The Rust API and PostgreSQL remain authoritative. Any adapter must authenticate requests, validate Telegram `initData` on the trusted server side, and forward narrowly scoped operations to the core API.

## 4. Domain design

Use domain modules with explicit public interfaces. Suggested initial modules:

- **Identity & Access** — users, sessions, linked identities, roles, account recovery, Telegram linking.
- **Institutions & Tenancy** — universities, campuses, terms, institution-specific configuration.
- **Academic Catalog** — courses, sections, instructors, enrollments, schedules.
- **Assignments & Tasks** — imported assignments, manual tasks, completion state, deadlines, reminders.
- **Calendar** — academic events, personal events, recurrence, time zones, Jalali/Gregorian display.
- **LMS Connectors** — authentication, collection, parsing, rate limits, source-specific mapping, health status.
- **Synchronization** — sync runs, stages, checkpoints, deduplication, incremental updates, retry policy.
- **Communication** — announcements, notifications, delivery preferences, Telegram integration.
- **Learning Resources** — resource library, tags, ratings, comments, moderation.
- **Campus Services** — locations, categories, maps, opening-hours metadata where available.
- **Support & Administration** — tickets, audit trail, moderation, operational controls.
- **Analytics** — privacy-respecting personal progress and product-level aggregate metrics.

Keep the canonical domain model independent of LMS HTML/JSON response shapes. Every connector maps source data into normalized domain records and stores source identifiers/provenance for traceability.

## 5. Database design principles

PostgreSQL is the single authoritative database. Do not add a second application database in Telegram Serverless.

Core design:
- Use UUID primary keys for internal entities; keep external LMS identifiers in separate source-key columns/tables.
- Model `university_id` / tenant ownership explicitly where institution-scoped data exists.
- Scope all personal records by `user_id`; use PostgreSQL Row-Level Security as defense in depth where it can be implemented and tested correctly.
- Enforce ownership and referential integrity with foreign keys, unique constraints, and check constraints.
- Use normalized relational tables for core entities. Use JSONB only for source payload snapshots or genuinely flexible metadata, not as a replacement for relational design.
- Store timestamps as `timestamptz` in UTC; convert to user timezone and Jalali/Gregorian presentation at the application boundary.
- Add indexes based on real access patterns, especially tenant/user scope, course, status, and deadline queries.
- Use explicit transactions for sync batches and state transitions.
- Implement a transactional outbox so domain changes and queued side effects cannot drift apart.
- Keep audit events append-only and redact secrets/credentials from logs.
- Encrypt sensitive LMS credentials using envelope encryption with a separately managed key; never store plaintext passwords or encryption keys in the database/repository.
- Never store Telegram bot tokens or API secrets in ordinary application rows.
- Establish retention, export, deletion, backup, restore, and disaster-recovery policies before public launch.

Potential core tables (refine after domain modelling): users, institutions, campuses, academic_terms, courses, course_sections, enrollments, assignments, user_tasks, events, announcements, contents, source_accounts, connector_runs, sync_checkpoints, linked_identities, sessions, notification_preferences, notification_deliveries, resources, resource_reviews, support_tickets, support_messages, audit_events, outbox_events, background_jobs.

Avoid speculative tables for features that are not scheduled for implementation.

## 6. API, authentication, and security

### API
- Version public endpoints (for example `/api/v1`).
- Use REST resources and consistent pagination, filtering, sorting, and error envelopes.
- Publish an OpenAPI document and validate generated clients against it.
- Use idempotency keys for operations that may be retried (manual creation, sync triggers, payment-like or delivery-like operations if introduced).
- Return explicit sync state and data freshness metadata; do not make the frontend infer whether data is current.

### Authentication
- Web: secure, HttpOnly, SameSite cookies; CSRF protection for state-changing cookie-authenticated requests.
- Telegram: validate the raw `initData` signature and auth date on the backend; exchange it for a short-lived UImate session. Never trust a Telegram user ID supplied by the client.
- Rotate refresh/session credentials, support revocation, and keep browser tokens out of localStorage and URLs.
- Keep LMS credentials separate from UImate authentication credentials.
- Apply rate limits to login, account linking, sync triggers, and sensitive endpoints.

### Security baseline
- Threat-model account linking, tenant isolation, proxy/navigation, file downloads, admin actions, and credential storage.
- Validate all external URLs and prevent SSRF; use explicit host allowlists for LMS proxying.
- Apply least privilege to service credentials and database roles.
- Use CSP, HSTS, secure headers, strict CORS, input validation, output encoding, and safe file handling.
- Add dependency and secret scanning to CI.
- Keep an auditable admin trail; require stronger checks for destructive/admin actions.
- Provide user-visible security/session management and data export/deletion.

## 7. Frontend and component system

The frontend should be a real component system, not a pile of page-specific DOM manipulation.

Recommended structure:
- `app/`: bootstrap, providers, route tree, layouts.
- `features/`: domain-oriented feature modules (dashboard, courses, assignments, calendar, resources, settings, etc.).
- `components/ui/`: accessible primitives and composed design-system components.
- `components/domain/`: reusable course, assignment, event, notification, and timeline components.
- `lib/api/`: generated/typed API client and query keys.
- `lib/telegram/`: Telegram WebApp adapter; no business rules.
- `lib/i18n/`: Persian/English localization, RTL/LTR, number/date formatting.
- `styles/`: tokens, themes, motion, typography, responsive foundations.

Design system requirements:
- Preserve the recognizable UImate/Liquid Lens identity, but formalize it into design tokens rather than one-off effects.
- Support light, dark, and system themes; accessible contrast; reduced motion; responsive density; scalable typography.
- Build consistent primitives: Button, IconButton, Input, Select, Combobox, Checkbox, Switch, Tabs, Tooltip, Dialog, Drawer/Sheet, Popover, DropdownMenu, Toast, Alert, Skeleton, EmptyState, DataTable, Pagination, DatePicker, Calendar, CommandPalette, Navigation, Card, Badge, Progress, Avatar.
- Build domain components: CourseCard, AssignmentCard, DeadlineIndicator, TodayTimeline, DailyBrief, SyncProgress, ChangeFeed, EventCard, ResourceCard.
- Use Radix/shadcn primitives for accessibility and composability; customize visual treatment at the design-token/component layer.
- Use semantic HTML, keyboard navigation, focus management, screen-reader labels, and WCAG 2.2 AA as the target.
- Keep Telegram-specific safe-area, theme, viewport, back-button, and haptic behavior inside a small adapter. The product UI should remain shared between web and Telegram.
- Prefer a mobile-first navigation model and test actual Telegram clients, not only browser emulation.

Do not install a large component library on top of shadcn/Radix. Avoid duplicate primitive systems.

## 8. Reliability, synchronization, and performance

Synchronization is a critical product workflow and must be treated as a durable job, not a request that lives only as long as an HTTP process.

- Every sync has a persisted run ID, owner, status, stage, timestamps, counters, and safe error summary.
- Use per-account locks/leases to prevent duplicate concurrent syncs.
- Make each stage idempotent and safe to retry.
- Use checkpoints and incremental sync where the source allows it.
- Apply bounded concurrency and source-specific rate limits.
- Use exponential backoff with jitter for transient failures; classify permanent vs retryable errors.
- Store normalized data and change events transactionally.
- Emit notifications through the outbox after commit.
- Expose progress by polling initially; consider SSE only when hosting/proxy support is verified end-to-end.
- Display last successful sync, partial failures, and source freshness in the UI.
- A failed connector must not make the entire dashboard unusable.

Performance goals (initial engineering targets; validate with realistic load tests):
- Common authenticated read endpoints: p95 under 300 ms at expected initial load, excluding external LMS latency.
- Dashboard should avoid N+1 queries and return only the fields needed for its view.
- Frontend should lazy-load non-critical routes and heavy map/chart modules.
- Sync and notification delivery must never block interactive API requests.
- Set explicit connection, request, job, and external HTTP timeouts.
- Measure before adding caches or extra infrastructure.

## 9. Deployment topology and cost discipline

Initial production topology:
1. One Rust API service.
2. One Rust worker service (can share the same binary with a different command).
3. Managed PostgreSQL with automated backups and tested restore.
4. Static frontend hosting/CDN.
5. S3-compatible object storage for uploaded/exported files.
6. Telegram Bot API integration; optional thin Telegram Serverless adapter.

Do not introduce Kubernetes, Kafka, a service mesh, multiple databases, or a separate Redis cluster in the initial release. Add Redis/Valkey only when a measured need exists for distributed caching, rate limiting, or ephemeral coordination. Prefer managed services with predictable free/low-cost development tiers, but never choose a free tier that can silently erase the primary database or required persistent state.

Maintain separate development, staging, and production configuration. Secrets must be injected through the hosting platform's secret manager/environment settings, never committed.

## 10. Migration strategy from lms-assistant

The legacy repository remains the behavioral reference until the new product reaches feature parity for each migrated area.

1. **Inventory:** document current routes, database tables, user journeys, Telegram flows, sync stages, security rules, and tests.
2. **Contract capture:** create fixtures from representative LMS/Quera responses and expected normalized outputs. Do not include real student secrets or personal data.
3. **Domain mapping:** map existing SQLite entities and behavior to the new canonical domain model. Record intentional changes.
4. **Fresh PostgreSQL schema:** create migrations from the new domain model; do not copy SQLite schema mechanically.
5. **Connector compatibility:** implement source adapters and compare outputs against fixtures.
6. **Vertical slices:** migrate one end-to-end feature at a time (identity → courses/sync → assignments → calendar → notifications → remaining modules).
7. **Dual validation:** compare old/new outputs using sanitized fixtures and test accounts. Avoid uncontrolled dual writes to production systems.
8. **Cutover:** take a verified backup, perform a tested import if legacy user data must be retained, switch traffic only after acceptance checks, and keep a rollback window.
9. **Retirement:** archive legacy runtime only after parity, backup restore, and operational ownership are proven.

Never delete, overwrite, or repurpose the legacy repository as part of this migration.

## 11. Phased roadmap and exit criteria

### Phase 0 — Product and repository discovery
- Complete source inventory and map existing features/routes/data flows.
- Confirm the target user segments, first release scope, supported universities/LMS systems, and deployment budget.
- Produce domain glossary, user journeys, threat model, ADRs, and acceptance criteria.

**Exit:** architecture and MVP scope approved; no implementation begins on unresolved critical assumptions.

### Phase 1 — Foundations
- Create Rust workspace, frontend workspace, local development environment, CI, formatting/linting, test scaffolding, configuration and secrets policy.
- Establish PostgreSQL migrations, health/readiness checks, structured logging, tracing, and OpenAPI.
- Establish design tokens, shared layout, routing, localization, RTL, and accessibility baseline.

**Exit:** reproducible local setup; CI green; migrations and health checks work from a clean database.

### Phase 2 — Identity and tenant safety
- Users, sessions, secure web auth, Telegram account linking, roles, audit trail, data isolation.
- Add security tests for cross-user access and account-linking abuse.

**Exit:** all protected resources are ownership-scoped; auth/session revocation tests pass.

### Phase 3 — LMS connector and durable sync
- Connector contract, LMS authentication, course discovery, sync runs, checkpoints, retryable jobs, normalized persistence.
- Preserve source provenance and sync freshness.

**Exit:** repeatable fixture-backed sync; retries do not duplicate records; external failures are recoverable.

### Phase 4 — Academic core
- Dashboard/daily brief, courses, assignments, manual tasks, calendar, announcements, content, changes.
- Build shared domain components and mobile-first flows.

**Exit:** primary student workflows work end-to-end on web and Telegram Mini App.

### Phase 5 — Telegram and notifications
- Bot linking, preferences, reminders, scheduled summaries, delivery logs, deep links, Mini App native behavior.

**Exit:** delivery is idempotent, user-controlled, observable, and resilient to Telegram/API downtime.

### Phase 6 — Community and campus services
- Resource library, moderation, support, campus locations/map, admin workflows.

**Exit:** moderation/audit/privacy controls are tested; optional modules do not compromise the academic core.

### Phase 7 — Hardening and launch
- Load tests, accessibility review, penetration-oriented review, backup/restore drill, incident runbooks, monitoring, staged rollout.

**Exit:** documented operational readiness and rollback plan; no unresolved critical/high security findings.

### Phase 8 — Intelligent student tools
- Only after data quality and core retention are validated: AI summaries, semantic search, personalized planning, study group workflows.
- AI must cite source records, expose uncertainty, protect private course data, and never silently change academic records.

**Exit:** each AI feature has measurable usefulness, privacy review, opt-in controls, and non-AI fallback.

## 12. Quality gates and definition of done

Every feature must include:
- User story, acceptance criteria, and explicit permission/ownership rules.
- Loading, empty, error, retry, offline/degraded, and success states.
- Unit tests for domain logic and integration tests for persistence/API behavior.
- Browser tests for critical user journeys.
- Accessibility and RTL/LTR checks.
- Logs/metrics for operationally important background behavior.
- Documentation and migration notes.
- No secrets, personal data, or raw credentials in logs or fixtures.

Release blockers:
- Cross-user or cross-tenant data leakage.
- Plaintext credential/token storage.
- Unbounded or non-idempotent background jobs.
- Unrecoverable database migrations or untested backups.
- Telegram authentication based on client-supplied identity without server-side signature validation.
- Critical keyboard, mobile, or accessibility regressions in core journeys.

## 13. Explicit non-goals for the first release

- Microservices.
- Kubernetes/service mesh/Kafka.
- Redis before measured need.
- GraphQL without a demonstrated use case.
- AI features before trustworthy normalized data and privacy controls.
- A second authoritative database in Telegram Serverless.
- A big-bang rewrite with no feature parity tests.
- Replacing the existing product's distinctive design with an unmodified admin template.
- Deploying or changing production infrastructure before architecture, security, and budget approval.

## 14. Architecture decisions to confirm before implementation

The following are proposed defaults, not hidden assumptions:
1. Rust modular monolith (Axum/Tokio/SQLx) for the core backend.
2. PostgreSQL as the only authoritative application database.
3. React + TypeScript + Vite for a shared web/Telegram frontend.
4. shadcn/ui + Radix primitives with a custom UImate design system.
5. PostgreSQL-backed durable jobs/outbox initially; Redis only when justified.
6. Existing LMS integrations migrated behind connector contracts, with temporary compatibility adapters allowed.
7. One API + one worker + static frontend as the initial deployment topology.
8. No production deployment or destructive legacy changes until the relevant phase is explicitly approved.

These choices should be recorded as Architecture Decision Records (ADRs) and revised only with documented evidence (cost, reliability, performance, security, or developer productivity).


## 15. Security-first and user-experience standards

Security and usability are product requirements from the first design artifact. They are not a final polish phase and must be evaluated together: a secure flow that users cannot understand will be bypassed, while a convenient flow that leaks data is unacceptable.

### Security engineering baseline

- Maintain a living threat model from Phase 0. Cover account takeover, session theft, Telegram account linking, cross-user/tenant access, LMS credential compromise, SSRF through connector/proxy features, malicious uploads, notification/deep-link abuse, admin privilege escalation, dependency compromise, and data exposure through logs/backups.
- Use defense in depth and least privilege. Separate runtime identities and database roles; give workers only the permissions they need; keep admin capabilities separate from ordinary user capabilities.
- Prefer phishing-resistant passkeys/WebAuthn where supported. Provide a carefully designed recovery path; do not make account recovery weaker than normal authentication. If passwords are supported, hash with Argon2id using parameters benchmarked for the deployment environment. Require MFA for privileged/admin accounts and step-up authentication for sensitive actions.
- Use short-lived sessions, secure HttpOnly cookies, appropriate SameSite settings, CSRF defenses, session rotation/revocation, and clear device/session management. Never store bearer credentials in localStorage or URLs.
- Validate Telegram Mini App initData server-side, enforce freshness/replay protections, and bind the resulting UImate session to the verified identity. Never accept a Telegram user ID as proof of identity.
- Treat LMS credentials and tokens as high-value secrets. Minimize collection, encrypt with envelope encryption backed by a managed KMS/key-management service where available, rotate keys, restrict decryption permissions, and never expose secrets to the frontend or logs.
- Enforce authorization at the domain/service boundary for every read and write. Use tenant/user scoping in repository APIs and consider PostgreSQL RLS as an additional barrier. Test both allowed and denied access paths, including guessed IDs and bulk/export endpoints.
- Defend external integrations against SSRF, DNS rebinding, redirect abuse, credential forwarding, and unbounded responses. Use strict host/scheme allowlists, safe DNS/IP checks, egress restrictions where practical, timeouts, response-size limits, and redirect revalidation.
- Apply secure upload/download handling: content-type and size validation, generated object names, private-by-default storage, authorization on every download, short-lived signed URLs where appropriate, and malware scanning when user-uploaded files become a supported feature.
- Establish a secure-by-default browser policy: restrictive Content Security Policy, HSTS, safe CORS allowlists, secure headers, output encoding, dependency hygiene, and no unsafe HTML rendering without a reviewed sanitization boundary.
- Keep append-only security/audit events for sensitive actions. Redact passwords, cookies, tokens, raw LMS payloads, and unnecessary personal data from logs and telemetry.
- Add automated checks to CI: secret scanning, dependency/SCA and license review, Rust and frontend static analysis, formatting/linting, container/image scanning if containers are built, and software bill of materials (SBOM) generation. Pin and review dependencies; automate update PRs with tests.
- Add targeted fuzz/property tests for parsers, URL validation, auth/token boundaries, and data normalization. Add API security tests and browser-level tests for privilege boundaries.
- Define vulnerability reporting, patch SLAs by severity, incident response, key rotation, backup encryption, and restore drills before public launch.
- Security gates must block release for unresolved critical/high findings, broken tenant isolation, exposed secrets, unsafe credential handling, or unverified backup recovery. Record exceptions with owner, rationale, mitigation, and expiry.

Do not claim that a product is "secure" because it uses Rust, HTTPS, or a security scanner. Security claims require scoped tests, review evidence, and operational controls.

### User experience and visual quality baseline

- Design from real student journeys. The primary dashboard should answer: what needs attention, what is next, and whether the displayed information is up to date.
- Make the interface calm and legible. Prioritize hierarchy, spacing, typography, meaningful color, and clear actions over decorative glass effects, gradients, blur, and animation. Keep the Liquid Lens identity as a restrained visual signature, not an obstacle to readability or performance.
- Use progressive disclosure: show essential information first and reveal advanced settings only when needed. Avoid crowded dashboards, excessive cards, ambiguous icons, and multiple competing primary actions.
- Make every workflow predictable: consistent navigation, terminology, action placement, confirmation patterns, and feedback. Destructive actions require clear consequences and a deliberate confirmation or undo path.
- Every page and component must define loading, skeleton, empty, error, retry, offline/degraded, success, and stale-data states where relevant. Error messages should explain what happened in plain language and what the user can do next; never expose stack traces or internal details.
- Show synchronization freshness and status in context. Distinguish queued, running, partially successful, failed, and last successful sync states. Never present stale data as live.
- Make onboarding short and contextual. Ask only for information required at that step, explain why sensitive permissions or LMS credentials are needed, and let users understand and revoke linked accounts.
- Keep notifications opt-in/configurable by category, channel, quiet hours, and frequency. Avoid manipulative engagement patterns, unnecessary badges, and notification spam.
- Meet WCAG 2.2 AA as the target: semantic structure, keyboard operation, visible focus, screen-reader names, sufficient contrast, non-color status cues, reduced motion, zoom/reflow, and appropriately sized touch targets.
- Treat Persian/RTL and English/LTR as first-class layouts. Test mixed-direction text, numbers, dates, punctuation, forms, tables, navigation, and icons. Support Jalali and Gregorian display without changing UTC storage.
- Use mobile-first responsive layouts, but do not assume Telegram's embedded browser behaves exactly like Safari/Chrome. Test on actual supported Telegram clients and ordinary mobile browsers.
- Optimize perceived performance: route-level code splitting, lightweight interactions, image optimization, stable layouts, and optimistic updates only when rollback/error behavior is clear.
- Establish a design system with documented tokens for color, typography, spacing, radius, elevation, motion, breakpoints, and component states. Components must be consistent, accessible, and theme-aware.
- Run usability reviews with representative students before major releases. Track task completion, confusion points, accessibility defects, and performance—not vanity engagement metrics.

### Required security and UX artifacts

Phase 0 must produce:
1. A threat model with assets, trust boundaries, abuse cases, mitigations, and residual risks.
2. A data classification and retention matrix, including LMS credentials, academic records, personal profile data, telemetry, and audit events.
3. An authentication/account-recovery and Telegram-linking flow specification.
4. A permissions matrix for user, moderator, support, and administrator roles.
5. Critical user journey maps and low-fidelity wireframes for onboarding, dashboard, courses, assignments, calendar, sync status, and account/security settings.
6. An accessibility and RTL/LTR test checklist.
7. A security verification plan mapping each high-risk threat to automated or manual evidence.

These artifacts are approval gates before implementation of identity, integrations, or other sensitive flows.


## 16. Confirmed product-owner decisions and current execution

The product owner has confirmed that the new system must **start completely from scratch**.

- No legacy SQLite users or records are migrated.
- No legacy LMS passwords, cookies, tokens, sessions or encryption material are migrated.
- No legacy assignments, courses, calendars, announcements, preferences or sync history are imported.
- Existing users reconnect their institutional LMS account and establish a new UImate identity.
- The legacy repository remains intact as a behavioral reference only.

These decisions are recorded in `docs/adr/0001-clean-start-no-legacy-data-migration.md` and summarized in the root `AGENT_CONTEXT.md`.

### Accepted ADRs

- `0001` — Clean start; no legacy user-data migration.
- `0002` — Modular monolith and technology baseline.
- `0003` — PostgreSQL source of truth and tenant-isolation baseline.
- `0004` — Shared web/Telegram frontend and accessibility baseline.
- `0005` — Authentication separation and LMS credential safety constraints; detailed authentication mechanism remains open.

### Phase 1 status

Phase 1 has started on branch `phase-1/foundation`. The central agent context map and initial ADR set are recorded. The remaining foundation work is workspace/toolchain setup, local PostgreSQL, configuration, health/readiness, tracing, OpenAPI, CI, and the frontend RTL/LTR shell. Do not treat Phase 1 as complete until its exit criteria in `AGENT_CONTEXT.md` are verified from a clean checkout.

### Remaining product decisions

Initial institution/connector, desktop support, exact LMS credential/session renewal policy, Quera MVP status, Telegram delivery topology, hosting/region/budget, account recovery, retention, and notification defaults remain open. They must be resolved before the implementation slices that depend on them; agents must not silently invent decisions.


## 17. Phase 2 execution baseline — identity and tenant safety

Phase 2 follows the approved roadmap's identity-first sequence. The initial design artifacts are in `docs/domain/` and ADR 0006.

Scope is intentionally limited to UImate users, profiles, provider-neutral external identities, revocable sessions, one-time account-link challenges, privileged role assignments, append-only audit events, and user-scoped RLS. Academic entities and LMS credential persistence are excluded until later phases and their decisions are approved.

Implementation must include a non-superuser database role in integration tests, transaction-local user context, cross-user read/write denial, missing-context denial, session revocation/rotation tests, and Telegram identity proof/replay tests. RLS is defense in depth; application authorization remains mandatory.

Open product decisions remain: passkey/password/SSO method, recovery, session lifetime, support access policy, initial institution, and data retention. Do not silently choose these in code.
