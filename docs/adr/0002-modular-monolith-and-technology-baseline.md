# ADR 0002: Modular Monolith and Technology Baseline

- Status: **Accepted**
- Date: 2027-01-01
- Decision owner: Product owner

## Context

UImate needs a maintainable and efficient backend, durable asynchronous processing, and one consistent user experience across web and Telegram. A distributed architecture would add deployment, observability and data-consistency costs before product scale or team size justifies them.

## Decision

Adopt a modular monolith with explicit domain boundaries.

- Backend: stable Rust.
- HTTP/runtime: Axum + Tokio.
- Database access: SQLx.
- Primary database: PostgreSQL, the only authoritative application database.
- Frontend: React + TypeScript + Vite.
- Workspace: pnpm.
- UI foundation: Tailwind CSS, Radix/shadcn primitives and a custom UImate design system.
- Server state: TanStack Query.
- Routing: TanStack Router.
- Forms: React Hook Form + Zod.
- API: REST with OpenAPI.
- Async processing: PostgreSQL-backed durable jobs and transactional outbox; evaluate Apalis before final selection.
- Observability: tracing, structured logs and OpenTelemetry-compatible instrumentation.

The backend is organized into domain, application, infrastructure, API and worker boundaries. The web application is shared with Telegram Mini App; Telegram-specific behavior belongs in an adapter and must not duplicate business logic.

## Consequences

- One codebase and a small number of deployable processes.
- Clear module contracts and dependency direction.
- Easier local development and transaction boundaries.
- No microservices, Redis, Kafka, Kubernetes or separate search cluster until measured need justifies them.
- Temporary compatibility adapters may be used only when explicitly bounded, tested and scheduled for removal.

## Dependency direction

- Domain depends on no infrastructure or delivery framework.
- Application depends on domain and defines ports.
- Infrastructure implements ports.
- API and worker invoke application use cases.
- Frontend communicates through the versioned API contract.

## Revisit when

A module has demonstrable independent scaling, security isolation, deployment cadence or team ownership requirements that cannot be met safely within the modular monolith.
