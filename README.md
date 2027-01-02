# UImate

**A student-first platform for managing university life.**

UImate brings courses, assignments, deadlines, calendars, university information, and student workflows into one coherent experience — on the web and inside Telegram.

> This repository is the clean-slate successor to [LMS Assistant](https://github.com/Asadix85/lms-assistant). The legacy repository is retained as a behavioral reference only. No legacy user data or credentials will be migrated.

## Start here — agents and contributors

**Read [AGENT_CONTEXT.md](AGENT_CONTEXT.md) before making any change.** It is the central project memory map and contains the mission, architecture boundaries, phase plan, current status, open decisions and agent workflow.

## Architecture & planning

- [Product architecture and roadmap](docs/PRODUCT_ARCHITECTURE_AND_ROADMAP.md)
- [Phase 0 discovery report](docs/PHASE_0_DISCOVERY_REPORT.md)
- [Master engineering prompt](docs/MASTER_IMPLEMENTATION_PROMPT.md)
- [Architecture Decision Records](docs/adr/)
- [Phase 1 verification report](docs/PHASE_1_FOUNDATION_REPORT.md)
- [Phase 2 plan](docs/PHASE_2_PLAN.md)
- [Domain model and identity boundaries](docs/domain/README.md)
- [Phase 4 progress](docs/PHASE_4_PROGRESS_REPORT.md)
- [Phase 4 worker runtime](docs/PHASE_4_WORKER_RUNTIME.md)
- [Phase 5 academic core progress](docs/PHASE_5_PROGRESS_REPORT.md)
- [Phase 6 experience kickoff](docs/PHASE_6_KICKOFF.md)
- [Phase 6 experience blueprint](docs/ux/PHASE_6_EXPERIENCE_BLUEPRINT.md)
- [Phase 6 progress report](docs/PHASE_6_PROGRESS_REPORT.md)
- [Phase 7 operations and beta kickoff](docs/PHASE_7_KICKOFF.md)
- [Canonical academic core ADR](docs/adr/0010-academic-core-projections.md)

## Approved direction

- Rust modular-monolith backend (Axum, Tokio, SQLx)
- PostgreSQL as the only authoritative database
- React + TypeScript + Vite shared web / Telegram Mini App frontend
- Accessible UI primitives (shadcn/ui + Radix) with a custom UImate design system
- Durable background synchronization, transactional outbox, and observable workers
- Mobile-first, Persian/RTL and English/LTR support

These are accepted architecture decisions, not a claim that the stack has already been implemented.

## Clean-start policy

UImate starts with an empty PostgreSQL database. Existing users must establish a new UImate identity and reconnect their institutional LMS account. No old accounts, LMS credentials, cookies, sessions, academic records, preferences or sync history are imported. See [ADR 0001](docs/adr/0001-clean-start-no-legacy-data-migration.md).

## Legacy reference

[Asadix85/lms-assistant](https://github.com/Asadix85/lms-assistant) remains intact and is used only to understand existing workflows, feature behavior, edge cases and visual identity. Do not modify it as part of this repository's work unless the product owner explicitly asks.

## Project status

**Backend implementation is in progress.** Phase 3 authentication foundations (Passkey and institutional OIDC) are being hardened. Phase 4 has PostgreSQL durable jobs, transactional sync persistence and a new executable worker host; academic connector handlers and an authorized first-institution LMS adapter are still outstanding. Phase 5 academic persistence foundations exist, but authenticated academic API journeys are not complete. Phase 6 frontend shell exists, but it is not yet connected to the complete academic API. No production deployment, live LMS connection or beta is authorized.
