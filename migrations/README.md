# PostgreSQL migrations

This directory contains versioned SQLx migrations for the **new** UImate schema.

- Start from an empty PostgreSQL database.
- Never import legacy SQLite users, credentials, sessions, academic records or history.
- Add schema changes as forward-only, reviewable migrations.
- Test migrations against a freshly created database and a database at the previous supported version.
- Do not run destructive or production migrations automatically during API startup.
- Keep synthetic seed data separate from schema migrations.
- Never place production data, credentials or dumps in this directory.

The first domain schema migration will be added in Phase 2 after the domain glossary, ERD, tenant boundaries and ownership constraints are reviewed.
