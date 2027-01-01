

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
