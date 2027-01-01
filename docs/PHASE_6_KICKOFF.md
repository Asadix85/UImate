# Phase 6 kickoff — Experience foundations

Date: 2027-01-01
Branch: `phase-6/experience-foundations`
Base: `phase-4.1/worker-and-academic-core`

## Purpose

Phase 6 turns the academic core into a coherent, accessible, responsive web and Telegram Mini App experience. This kickoff establishes the implementation sequence and acceptance criteria. It does not claim that unfinished Phase 3–5 gates are satisfied.

## Dependency and release gates

Phase 5 is not yet complete. Authenticated academic APIs, pagination/filter contracts, imported-record projection, browser journeys, and data lifecycle workflows remain outstanding. Phase 6 work may proceed in parallel only where it does not expose protected data or bypass those gates.

The frontend must not ship mock authentication as a production path, call database-facing endpoints without a verified session, or treat Telegram initData as UImate authentication. Telegram is a client context and optional linked channel; server-side verification and the approved identity flow remain mandatory.

## Phase 6 workstreams

### 6.1 Experience architecture and design system

- Establish a route and feature map for Dashboard, Courses, Assignments, Calendar, Announcements, Settings, and account/security.
- Define shared tokens for color, typography, spacing, radii, elevation, focus, and motion.
- Define semantic UI states: loading, empty, error, retry, stale/offline, success, and permission denied.
- Make Persian/RTL the default and English/LTR a first-class alternative.
- Use accessible primitives and preserve keyboard navigation, visible focus, reduced-motion preferences, and adequate contrast.

### 6.2 Responsive application shell

- Build a shared shell that adapts between desktop navigation and compact mobile navigation.
- Keep primary actions reachable without relying on hover.
- Support safe-area insets and Telegram viewport changes.
- Ensure content layouts work at narrow widths and with Persian text expansion.
- Keep navigation state and page content separate from Telegram-specific integration.

### 6.3 Dashboard and academic journeys

Implement user-facing journeys only after the corresponding authenticated API contracts exist:
- Dashboard and daily brief.
- Course list and course detail.
- Assignment list, filters, and detail.
- Manual task creation and completion.
- Calendar and event creation.
- Announcements and change feed.

Use TanStack Query for server state and invalidate/refetch by domain events. Avoid duplicating server state in local component stores.

### 6.4 Telegram Mini App adapter

- Isolate Telegram WebApp SDK access under `lib/telegram`.
- Treat Telegram data as untrusted until server-side cryptographic verification succeeds.
- Handle theme, viewport, back button, main button, and safe-area integration as progressive enhancement.
- Preserve a usable browser/PWA experience when Telegram APIs are absent.
- Never put bot tokens or provider secrets in frontend bundles.

### 6.5 Notifications and preferences

- Design notification preference and delivery-history screens around user control.
- Support category-level opt-in, quiet hours, timezone-aware schedules, and delivery status.
- Do not assume default notification categories or schedule without a product decision.
- Backend delivery and preference APIs must be authoritative; frontend state is a view, not a second source of truth.

### 6.6 Quality and accessibility

- Add component and browser-level coverage for critical journeys.
- Verify keyboard-only use, focus order, semantic landmarks, form labels, error announcements, contrast, and reduced motion.
- Test RTL and LTR, Persian and English content, mobile and desktop breakpoints, and Telegram viewport changes.
- Run an automated accessibility scan, then perform manual review. Automated scans alone are not a WCAG conformance claim.

## Recommended implementation order

1. Inspect the actual frontend tree and current dependencies; do not scaffold a parallel app.
2. Add or refine design tokens, typography, and direction-aware layout primitives.
3. Implement responsive shell and route structure with explicit unavailable/auth-required states.
4. Add API client and typed contracts only against reviewed OpenAPI schemas.
5. Implement dashboard and academic journeys as authenticated APIs become available.
6. Add Telegram adapter and notification preferences after their backend trust boundaries are implemented.
7. Add Playwright journeys and accessibility review.

## Exit criteria

Phase 6 is complete only when:
- The same core journeys work in web and Telegram Mini App contexts.
- RTL/LTR, mobile/desktop, keyboard and reduced-motion behavior are verified.
- Loading, empty, stale, error, retry and permission states are implemented.
- Critical authenticated browser journeys pass against a real test backend.
- Telegram client integration is tested in a real Telegram client with server-verified identity.
- Accessibility review findings are addressed and documented; no unsupported WCAG certification claim is made.
- Notification preferences and delivery history are backed by authoritative APIs.
- No protected academic data is accessible without authenticated, tenant-scoped APIs.

## Explicitly out of scope for this kickoff

- Production authentication or provider verification.
- Real University of Isfahan LMS integration.
- Production Telegram bot credentials or deployment.
- Production data, secrets, or database provisioning.
- Claiming Phase 5 or Phase 6 completion.

## Current blockers inherited from earlier phases

- Phase 3: WebAuthn/OIDC ceremonies, recovery flows, session middleware, verified Telegram initData and identity HTTP APIs.
- Phase 4: concrete authorized LMS adapter, handler registry, live sync and operations runbook.
- Phase 5: authenticated academic APIs, connector-to-academic projection, pagination/filtering, browser journeys, export/deletion and retention behavior.

These are tracked as dependencies, not silently waived by starting Phase 6.
