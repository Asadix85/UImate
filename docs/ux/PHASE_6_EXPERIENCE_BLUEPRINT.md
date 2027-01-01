# Phase 6 experience blueprint

Status: proposed implementation baseline; visual tokens and components must be reconciled with the existing frontend before code changes.

## Information architecture

| Area | Primary user goal | Core screens |
|---|---|---|
| Dashboard | Understand what matters next | Daily brief, upcoming deadlines, recent changes |
| Courses | Find course context quickly | Course list, course detail, course activity |
| Assignments | Track required work | Assignment list, filters, assignment detail |
| Tasks | Manage personal work | Task list, create/edit, completion |
| Calendar | Understand time commitments | Agenda, week/month views, event detail |
| Announcements | Catch important updates | Announcement list, detail, unread state |
| Notifications | Control reminders | Category preferences, quiet hours, delivery history |
| Account & security | Manage identity and devices | Passkeys, linked institutions, linked Telegram, sessions, recovery |
| Settings | Control the experience | Language/direction, theme, timezone, accessibility preferences |

Navigation must prioritize Dashboard, Courses, Assignments, and Calendar. Secondary destinations may live in a clearly labeled “More” area on compact screens. Do not hide core actions behind hover-only interactions.

## Layout behavior

### Desktop
- Persistent side navigation with a clear active route.
- Main content constrained for readable line length, with responsive grids for dashboard summaries.
- Contextual page actions placed consistently in the page header.
- No horizontal scrolling for primary application content.

### Mobile
- Compact top bar and bottom navigation for the highest-frequency destinations.
- Secondary destinations available through a labeled overflow/navigation sheet.
- Forms use full-width controls and preserve visible labels.
- Dialogs become full-height sheets only when that improves small-screen usability; destructive actions always require clear confirmation.

### Telegram Mini App
- Respect Telegram viewport and safe-area insets.
- Use native BackButton/MainButton only when they map clearly to the current page action.
- Do not make the app unusable when Telegram APIs are unavailable.
- Avoid duplicate navigation chrome when Telegram's own controls already provide the needed affordance.

## Design-system principles

1. Semantic tokens, not hard-coded colors in feature components.
2. Direction-aware spacing and layout; avoid left/right assumptions.
3. Consistent type scale with Persian-capable font fallback and readable line height.
4. Visible keyboard focus and touch targets suitable for mobile.
5. Motion is brief, purposeful, and disabled/reduced when the user requests reduced motion.
6. Color is never the only signal for status.
7. Glass/blur effects, if retained from the legacy visual identity, must not reduce contrast, readability, or performance on low-end mobile devices.
8. Theme support must include tested contrast in light and dark modes; do not treat decorative translucency as a substitute for hierarchy.

## Reusable component inventory

- AppShell, DesktopSidebar, MobileNavigation, PageHeader, Breadcrumbs.
- Surface/Card, SectionHeader, EmptyState, ErrorState, LoadingSkeleton, Offline/StaleBanner.
- SearchField, FilterBar, SortMenu, Pagination.
- CourseCard, AssignmentRow, TaskItem, CalendarEvent, AnnouncementItem.
- DateTimeField, TimezoneLabel, StatusBadge, PriorityIndicator.
- ConfirmDialog, FormField, FieldError, Toast/LiveRegion.
- NotificationPreferenceRow, QuietHoursEditor, SessionDeviceCard.

Build only components required by an actual journey; this is an inventory, not a mandate to scaffold unused primitives.

## Interaction and data rules

- TanStack Query owns remote/server state; component state is for transient UI only.
- Query keys are centralized and include relevant user/tenant context without exposing secrets.
- Mutations use server-confirmed results and explicit optimistic-update rollback.
- Dates are stored and transported as UTC instants or explicit local-date types; timezone display is user-configurable.
- Pagination/filter semantics come from OpenAPI contracts, not frontend assumptions.
- Every async view defines loading, empty, error/retry, stale/offline, and permission-denied behavior.
- Destructive operations require confirmation and an accessible announcement of the result.

## Accessibility acceptance checklist

- Semantic landmarks and heading order.
- Keyboard access to every control and menu.
- Visible focus that is not obscured by sticky navigation.
- Form labels, instructions, and programmatically associated errors.
- Screen-reader announcements for async status and mutation outcomes.
- Sufficient text and non-text contrast.
- No status communicated by color alone.
- Reduced-motion support.
- Logical focus management in dialogs/sheets.
- RTL and LTR reading order and icon mirroring reviewed manually.

## First browser journeys

1. Open dashboard in Persian/RTL on a narrow viewport; inspect empty, loading, error, and populated states.
2. Navigate Dashboard → Courses → Course detail using keyboard and touch.
3. Filter assignments and open an assignment detail.
4. Create a manual task, refresh, and verify persisted state.
5. Create a calendar event with timezone-aware display.
6. Open an announcement and return without losing navigation context.
7. Switch to English/LTR and verify layout, dates, and navigation.
8. Open the same core routes in Telegram and in a normal browser; compare behavior and ensure no Telegram-only dependency leaks into core flows.

These journeys are blocked from production-data execution until Phase 3 authenticated APIs and the relevant Phase 5 endpoints are available.
