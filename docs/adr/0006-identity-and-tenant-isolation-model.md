# ADR 0006: Identity and Tenant Isolation Model

- Status: **Accepted constraints; authentication provider and recovery policy remain open**
- Date: 2027-01-01
- Decision owner: Product owner

## Context

UImate must establish a trusted application identity before it can link institutional accounts or expose academic records. The system has distinct trust boundaries between UImate sign-in, Telegram identity, institutional account proof, and later connector authorization.

## Decision

1. Use an internal UUID-backed UImate user as the canonical owner of application data.
2. Keep authentication credentials, external provider identities, application sessions, institutional account proof, and connector authorization separate.
3. Store external identities as provider + opaque subject, with a unique provider-subject constraint.
4. Store only cryptographic hashes of opaque session secrets and one-time account-link challenges.
5. Validate Telegram signed initData server-side, enforce freshness/replay protections, and derive the Telegram subject only from the verified payload.
6. Never accept a client-supplied Telegram user ID as proof of identity.
7. Make sessions revocable and rotate them transactionally.
8. Treat support/admin roles as privileged grants; ordinary users cannot create or modify role assignments.
9. Record security-sensitive and privileged actions in an append-only audit trail with sanitized metadata.
10. Enforce ownership in application services and repository APIs; use PostgreSQL RLS as defense in depth on user-owned tables.
11. Set RLS user context transaction-locally. Never store user context on a pooled connection outside a transaction.
12. Use a non-superuser runtime DB role without BYPASSRLS; migrations use a separate owner role.
13. Do not import legacy identities, credentials, sessions, or user records.

## Consequences

- Identity and tenant-safety tests must include cross-user negative cases and missing-context cases.
- RLS alone is not considered authorization; a compromised application role can still set a custom context variable if allowed.
- Role assignment and audit mutation require explicit database privileges separate from ordinary user data operations.
- Academic entities and LMS credentials remain outside this phase.
- Account recovery, passkey/password choice, exact session lifetime, and support impersonation remain open until product-owner approval.

## References

- ADR 0003 — PostgreSQL source of truth and tenant isolation.
- ADR 0005 — Authentication separation and LMS credential safety.
- docs/domain/IDENTITY_AND_TENANCY_MODEL.md
- docs/domain/PHASE_2_SCHEMA.md
