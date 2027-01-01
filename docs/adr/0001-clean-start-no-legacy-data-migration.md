# ADR 0001: Clean Start — No Legacy Data Migration

- Status: **Accepted**
- Date: 2027-01-01
- Decision owner: Product owner

## Context

The existing LMS Assistant product uses a legacy SQLite data model and contains user accounts, LMS-linked credentials/session material, academic records and historical state. The new UImate architecture is a deliberate redesign around Rust, PostgreSQL and a shared modern frontend.

Importing legacy data would couple the new system to old schema and security assumptions, complicate tenant isolation and migration validation, and carry forward data whose quality and retention requirements have not been independently established.

## Decision

UImate starts with a completely fresh PostgreSQL database.

- No legacy user accounts are imported.
- No LMS passwords, cookies, tokens, sessions or encryption material are imported.
- No legacy courses, assignments, calendar events, announcements, sync history or user preferences are imported.
- No SQLite-to-PostgreSQL user-data migration tool will be built.
- Existing users create/link a new UImate identity and reconnect their institutional LMS account.
- The old repository remains available as a read-only behavioral and feature reference; it is not modified by this decision.

## Consequences

### Positive

- Clean schema and domain model without legacy compatibility constraints.
- Reduced risk of importing stale credentials or personal data.
- Simpler tenant-isolation, deletion and retention design.
- A clear onboarding and consent flow for every user.

### Negative / product implications

- Existing users must reconnect and configure their new account.
- Historical academic records and preferences will not appear automatically.
- Product communication must explain the reset before launch.
- The team must build a safe first-linking and first-sync journey.

## Implementation constraints

- Never add legacy user-data import code as part of normal migrations.
- SQL migrations define only the new schema.
- Development fixtures must be synthetic and contain no real student information.
- Account linking must verify institutional account control on the server.
- The first sync must show progress, partial failures and data freshness.
