# UImate

**A student-first platform for managing university life.**

UImate brings courses, assignments, deadlines, calendars, university information, and student workflows into one coherent experience — on the web and inside Telegram.

> This repository currently contains the product architecture and engineering blueprint. The implementation is planned as a staged migration from the existing [LMS Assistant](https://github.com/Asadix85/lms-assistant) product.

## Architecture & planning

- [Product architecture and roadmap](docs/PRODUCT_ARCHITECTURE_AND_ROADMAP.md)
- [Phase 0 discovery report](docs/PHASE_0_DISCOVERY_REPORT.md)
- [Master engineering prompt](docs/MASTER_IMPLEMENTATION_PROMPT.md)

## Direction

- Rust modular-monolith backend (Axum, Tokio, SQLx)
- PostgreSQL as the single authoritative database
- React + TypeScript + Vite shared web / Telegram Mini App frontend
- Accessible UI primitives (shadcn/ui + Radix) with a custom UImate design system
- Durable background synchronization, transactional outbox, and observable workers
- Mobile-first, Persian/RTL and English/LTR support

These are proposed architecture decisions, not a claim that the stack has already been implemented. See the roadmap for trade-offs, migration strategy, phases, and approval gates.

## Legacy reference

The current working product and its existing features are maintained in [Asadix85/lms-assistant](https://github.com/Asadix85/lms-assistant). That repository must remain intact during the migration and is the behavioral reference for feature parity.

## Project status

**Planning / architecture proposal.** No application implementation or production deployment is included in this phase.
