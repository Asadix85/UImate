# Phase 9 — Student ecosystem and campus services

Date: 2027-01-01
Status: **Planning only — blocked on Phase 7 core readiness and Phase 8 data/privacy gates**
Branch baseline: follows `phase-8/intelligent-student-tools`

## Goal

Expand UImate from a dependable personal academic workspace into a curated student ecosystem without compromising the reliability, privacy or clarity of the core product.

## Candidate modules

1. **Resource library:** course notes, useful links, references and student-contributed resources.
2. **Campus services directory:** verified locations, services, accessibility information and opening-hour metadata where an authoritative source exists.
3. **Support workflows:** user-submitted support requests, status tracking and privacy-aware staff responses.
4. **Study groups:** opt-in groups around courses or topics, with membership controls and reporting.
5. **Shared planning/resources:** collaboration only where ownership, moderation and abuse controls are explicit.

## Product and safety boundaries

- Academic core remains useful when every optional module is disabled or unavailable.
- Institution-specific listings must have a verified source, owner and last-reviewed timestamp.
- Resource uploads are private by default, size/type validated, authorized on every download and subject to retention/deletion policy.
- Community content requires reporting, moderation queues, audit trails and clear appeal/support paths.
- Study groups are opt-in; do not expose enrollment or personal schedules by default.
- No public student directory or broad discoverability of personal academic records.
- Rate limits, spam controls and abuse reporting are required before enabling user-generated content.
- Support access is least-privilege and auditable; support staff do not gain implicit access to private academic data.
- Location data is optional and minimized; never collect continuous location for directory features.

## Delivery sequence

1. Validate demand with opt-in research and non-sensitive prototypes.
2. Implement curated read-only campus directory from authoritative sources.
3. Add resource library with private-by-default storage and moderation.
4. Add support ticket workflow with auditable staff access.
5. Add study groups only after reporting, moderation and abuse response are operational.
6. Measure task completion and safety outcomes; remove low-value features rather than accumulate clutter.

## Exit criteria

- Each module has an approved user story, data classification, retention policy and threat model.
- Moderation, reporting, access control and audit tests pass.
- Upload/download security and deletion behavior are verified where applicable.
- Campus information has source provenance and freshness metadata.
- Optional modules are feature-flagged and isolated from the academic core.
- Representative users validate usefulness; no sensitive student data is exposed by default.

## Deferred

No public directory, community access, user uploads, group messaging, location tracking or production campus integration is enabled by this plan. These require explicit product approval and operational readiness.
