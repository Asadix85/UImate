# PostgreSQL migrations

This directory contains versioned SQLx migrations for the **new** UImate schema.

- Start from an empty PostgreSQL database.
- Never import legacy SQLite users, credentials, sessions, academic records or history.
- Add schema changes as forward-only, reviewable migrations.
- Test migrations against a freshly created database and a database at the previous supported version.
- Do not run destructive or production migrations automatically during API startup.
- Keep synthetic seed data separate from schema migrations.
- Never place production data, credentials or dumps in this directory.

The Phase 2 identity migration creates users, profiles, provider-neutral external identities, hashed sessions/challenges, privileged role assignments, audit events, and RLS policies. Review `docs/domain/PHASE_2_SCHEMA.md` before changing it.

- Migrations never create production database roles or grant production privileges.
- The runtime role must be non-superuser and must not have `BYPASSRLS`.
- User context is set transaction-locally through `app.user_id`; never at connection scope.
- CI integration tests create a disposable non-superuser role and verify cross-user denial and missing-context default deny.
- Role assignment writes and audit mutations are intentionally unavailable to the ordinary user-scoped role.
