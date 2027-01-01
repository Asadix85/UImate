# Architecture Decision Records

This directory contains the decisions that constrain architecture and implementation. Read the root [AGENT_CONTEXT.md](../../AGENT_CONTEXT.md) first.

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-clean-start-no-legacy-data-migration.md) | Clean start; no legacy user-data migration | Accepted |
| [0002](0002-modular-monolith-and-technology-baseline.md) | Modular monolith and technology baseline | Accepted |
| [0003](0003-postgresql-data-and-tenant-isolation.md) | PostgreSQL source of truth and tenant isolation | Accepted |
| [0004](0004-shared-frontend-and-accessibility-baseline.md) | Shared web/Telegram frontend and accessibility | Accepted |
| [0005](0005-authentication-and-lms-credential-policy.md) | Authentication separation and LMS credential safety | Accepted constraints; mechanism partly open |
| [0006](0006-identity-and-tenant-isolation-model.md) | Identity and tenant isolation model | Accepted constraints; auth/recovery choices open |

## ADR lifecycle

- **Proposed:** documented for review; do not treat as approved.
- **Accepted:** approved baseline; implementation must follow it.
- **Superseded:** replaced by a newer ADR; retain for history.
- **Deprecated:** no longer recommended; migration/removal plan required.

When a decision changes, create a new ADR rather than silently rewriting history. Update this index and AGENT_CONTEXT.md in the same change.
