# Domain model

This directory documents UImate's canonical domain language and ownership boundaries. The domain model is independent of Axum, SQLx, Telegram, and any particular LMS.

## Phase 2 scope

Phase 2 establishes identity and tenant safety: UImate user identity, external identity linking, revocable sessions, one-time account-link challenges, roles, audit events, user ownership, and PostgreSQL Row-Level Security (RLS).

Academic entities such as courses, offerings, assignments, announcements, and sync state belong to later phases. Do not add them to the identity migration simply because the legacy product already has them.

## Read in this order

1. [Identity and tenancy model](IDENTITY_AND_TENANCY_MODEL.md)
2. [Identity schema proposal](PHASE_2_SCHEMA.md)
3. [ER diagram](ERD.md)
4. [Security test plan](SECURITY_TEST_PLAN.md)
5. [ADR 0006](../adr/0006-identity-and-tenant-isolation-model.md)

## Modeling rules

- Internal identifiers are UUIDs; external provider identifiers are separate opaque values.
- User authentication, external account proof, and connector authorization are separate concerns.
- Never store raw session tokens or one-time link challenges; store cryptographic hashes.
- Never treat client-supplied Telegram IDs as proof of identity.
- RLS is defense in depth, not a replacement for authorization in application/domain services.
- User context must be transaction-local; never leave tenant context on a pooled connection.
- Role grants and audit writes are privileged operations, not self-service profile mutations.
- No legacy user data or credentials are imported.
