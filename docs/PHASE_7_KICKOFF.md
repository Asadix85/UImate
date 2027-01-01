# Phase 7 kickoff — Operations and controlled beta

Date: 2027-01-01
Status: Planning baseline only; Phase 6 and earlier exit gates remain open.

## Purpose

Phase 7 prepares UImate for a controlled, observable and recoverable beta. It must not be used to bypass unfinished authentication, connector, academic API, frontend or Telegram verification.

## Workstreams

### 7.1 Runtime and deployment model
- Select the hosting region/provider using actual availability, privacy, budget and data-residency constraints.
- Define separate API, worker and scheduler processes within the modular monolith.
- Define configuration and secret injection; no secrets in source control or frontend bundles.
- Add health/readiness checks and graceful shutdown behavior.
- Define environment separation and least-privilege database roles.

### 7.2 Observability and operations
- Structured logs with request, job, sync-run and trace correlation IDs.
- Redact credentials, session material, Telegram initData and sensitive LMS payloads.
- Metrics for request latency/errors, job age/retries/dead letters, sync freshness and provider failures.
- Tracing across API, database and worker boundaries.
- Alerts with actionable runbooks; avoid alerting on expected user errors.

### 7.3 Data protection and recovery
- Define retention and deletion rules for identity, sessions, academic records, connector snapshots and audit data.
- Implement user export and account deletion with documented legal/security exceptions.
- Configure encrypted backups and point-in-time recovery where supported.
- Perform and document a restore drill in an isolated staging environment.
- Verify RLS, database roles and secrets after restore.

### 7.4 Security and abuse resistance
- Independent review of authentication, account linking, session revocation, provider verification and authorization.
- Rate limits and abuse controls for authentication, recovery, linking and public endpoints.
- Dependency, container and secret scanning.
- Security incident response, key rotation and credential revocation runbooks.
- No production access until threat-model findings are resolved or explicitly accepted.

### 7.5 Beta readiness
- Define a small, opt-in cohort and clear consent/onboarding.
- Use synthetic data until authorized LMS integration and privacy controls are verified.
- Add support/feedback intake and incident communication.
- Define rollback criteria, release flags and a kill switch for provider sync/notifications.
- Monitor product reliability and user-reported issues before expanding access.

## Required runbooks

- Deploy and rollback.
- Database migration and rollback/forward-fix policy.
- Backup, restore and recovery objectives.
- Worker stuck-lease and dead-letter handling.
- LMS provider outage and credential revocation.
- Security incident and suspected account compromise.
- Data export and account deletion.
- Telegram delivery outage and notification pause.

## Exit criteria

Phase 7 is complete only when:
- Production-like staging is reproducible and uses managed secrets.
- Least-privilege roles are verified against the deployed schema.
- Monitoring, alerts and operational dashboards are live and tested.
- Backup restoration is demonstrated, with measured recovery time and data-loss window.
- Security review and abuse tests pass.
- Export/deletion and retention behavior are verified.
- Rollback and incident runbooks have been exercised.
- Beta cohort, consent, support and release gates are approved.
- Critical web and Telegram journeys pass against the staging environment.

## Dependencies not waived

- Phase 3: real WebAuthn/OIDC, recovery, session middleware, verified Telegram identity and authenticated API.
- Phase 4: authorized institutional connector, worker handlers, live sync validation and operational sync behavior.
- Phase 5: authenticated academic API, projection and data lifecycle journeys.
- Phase 6: complete responsive web/Telegram experience and accessibility verification.

No production deployment, live university access or beta invitation is authorized by this kickoff document.
