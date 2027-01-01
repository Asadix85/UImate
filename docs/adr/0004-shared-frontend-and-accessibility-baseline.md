# ADR 0004: Shared Web and Telegram Frontend

- Status: **Accepted**
- Date: 2027-01-01
- Decision owner: Product owner

## Context

UImate must provide a coherent experience in a normal browser and inside Telegram Mini App without duplicating product UI or business rules.

## Decision

Build one React + TypeScript + Vite frontend used by both surfaces.

- Telegram WebApp integration is isolated behind a small adapter.
- The product UI does not depend directly on Telegram globals.
- Persian/RTL and English/LTR are first-class from the application shell onward.
- Responsive/mobile-first behavior, keyboard navigation, semantic HTML, visible focus and reduced-motion support are foundational.
- WCAG 2.2 AA is the target for core journeys.
- Use accessible Radix/shadcn primitives and customize them through UImate design tokens.
- Preserve the recognizable Liquid Lens visual identity only where it supports clarity and contrast; decoration never outranks legibility.

## Consequences

- Core journeys must be tested in browser and real Telegram clients.
- Mixed-direction text, dates, numbers and punctuation need explicit tests.
- Every critical view needs appropriate loading, empty, error, retry, stale/offline and success states.
- Telegram viewport, safe-area, theme and back-button integration remain adapter concerns.
