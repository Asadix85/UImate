# ADR 0003: PostgreSQL as the Source of Truth and Tenant Isolation

- Status: **Accepted**
- Date: 2027-01-01
- Decision owner: Product owner

## Context

The application is multi-user and designed to support more than one institution. Academic and personal records must remain isolated, consistent and recoverable.

## Decision

- PostgreSQL is the only authoritative application database.
- Internal entity identifiers use UUIDs unless a documented technical reason requires otherwise.
- Institutional source identifiers are stored separately from internal identifiers.
- User ownership and institution scope are explicit in the domain and schema.
- Foreign keys, unique constraints, check constraints and transactions enforce invariants.
- All timestamps are stored as UTC `timestamptz`; localization occurs at the application boundary.
- JSONB is reserved for genuinely flexible metadata or sanitized source snapshots, not core relational entities.
- Transactional outbox is required for database changes that enqueue external side effects.
- PostgreSQL Row-Level Security is evaluated as defense in depth and must be accompanied by explicit authorization and cross-user negative tests.

## Consequences

- Schema design must model ownership and institution scope before feature implementation.
- Query/repository APIs must make user/tenant scope explicit.
- Tests must attempt cross-user and cross-institution access, not merely verify successful owner access.
- Backups and restore drills are launch requirements.
- No application data is persisted in Telegram Serverless or local container filesystems.
