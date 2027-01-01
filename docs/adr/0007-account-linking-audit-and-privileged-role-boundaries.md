# ADR 0007: Account Linking, Audit Writers and Privileged Role Operations

- Status: Accepted implementation boundary; provider and authentication policies remain open
- Date: 2027-01-01
- Decision owner: Product owner

## Context

The identity schema already reserves one-time link challenges, external identities, privileged role assignments and append-only audit events. Those tables must not be exposed through one general-purpose database login. Account linking also crosses a trust boundary: a client-provided provider subject is not proof of ownership.

## Decisions

1. Account-link challenges are opaque random values; only SHA-256 digests are persisted.
2. Issuing a new challenge for the same user/provider consumes any older pending challenge.
3. Provider proof verification is an application port. A concrete adapter must verify signature, issuer, audience, freshness and exact challenge binding before returning a verified provider subject.
4. Challenge consumption and external-identity insertion occur in one PostgreSQL transaction. Conditional consumption is the one-time/replay boundary; concurrent callbacks have at most one winner.
5. Provider-subject uniqueness conflicts consume the challenge and return a generic already-linked outcome. They do not reveal the owner account.
6. Unlinking is serialized per user and refuses to remove the final external identity. This is a conservative interim invariant, not a claim that external identities are the selected sign-in method.
7. Audit events are append-only. The dedicated audit-writer login receives INSERT only; it cannot SELECT, UPDATE, DELETE, or bypass RLS.
8. Privileged role changes use a separate security-operator login. That role has BYPASSRLS only because it is restricted to SELECT on users/role assignments, INSERT on role assignments/audit, and UPDATE of role revocation timestamps. It has no access to sessions, profiles, LMS data or other application tables.
9. The role adapter verifies an active administrator actor, rejects self-modification, requires an active target, and writes the audit event in the same transaction as the role mutation.
10. Administrator mutations lock active administrator rows before authorization. This serializes concurrent revocations so two administrators cannot revoke each other and leave the system without an administrator.
11. The first administrator is bootstrapped once by an explicit operator script, only when the target is active and no active administrator exists; the bootstrap action is audited.
12. The ordinary runtime login remains non-superuser and NOBYPASSRLS. Migration ownership, runtime, audit and security-operator credentials are separate.

## Consequences

- The ordinary runtime pool must never be reused for audit or security-operator adapters.
- Application hosts must keep separate credentials/pools for audit writes and privileged role operations.
- Session and account-link lifecycle events are not yet emitted to the audit table. Add a transactional outbox/dispatcher before production authentication rollout.
- A concrete Telegram verifier is not implemented in this slice. Tests use a synthetic verifier and prove only the application/database contract, not Telegram cryptographic verification.
- No sign-in mechanism, account-recovery path, session TTL, support impersonation or first institution is selected here.
- Identity HTTP endpoints remain deferred until those product decisions are approved.
- Provisioning scripts are operational artifacts and must be reviewed/run by an authorized database operator; CI uses disposable synthetic roles only.

## Verification

The Phase 2.2 PostgreSQL integration test exercises challenge hashing, cross-user denial, concurrent one-time consumption, expired and superseded challenges, global provider-subject uniqueness, last-identity unlink protection, insert-only audit access, self-grant denial, audited role mutations, and concurrent administrator revocation.
