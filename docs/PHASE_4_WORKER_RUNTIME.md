# Phase 4 worker runtime

## Purpose

The `uimate-worker` binary is the first executable background-processing host for UImate. It uses PostgreSQL-backed durable leases and the transactional security-event outbox; it does not depend on Redis or an in-memory queue.

## Runtime database roles

Set these variables through the deployment secret manager:

- `JOB_DATABASE_URL`: connection using the `uimate_outbox_worker` role for durable job claim/complete/retry.
- `OUTBOX_DATABASE_URL`: connection using the `uimate_outbox_worker` role for security outbox leases and state transitions.
- `AUDIT_DATABASE_URL`: connection using the INSERT-only `uimate_audit_writer` role for audit writes.

The worker uses separate pools so the audit writer cannot claim jobs or read the outbox. The worker must not use a superuser, schema owner, or the ordinary API runtime login. Use distinct strong passwords even when two pools share the same role.

## Local execution

After starting the local PostgreSQL service and provisioning the roles with `infra/ops/provision-identity-roles.sql`, configure the three URLs in the local, untracked `.env` file and run:

```bash
cargo run -p uimate-worker
```

The worker emits structured logs, processes security outbox batches, claims due `system` queue jobs, and shuts down gracefully on Ctrl+C. It never logs job payloads, session tokens, provider credentials or audit metadata.

## Current job handlers

- `security.outbox.dispatch`: dispatches a bounded security outbox batch and acknowledges the job only after the dispatch operation succeeds.
- Unknown job types are not acknowledged. They are rescheduled with the stable `handler_not_registered` error code and eventually dead-lettered by the durable queue's attempt policy.

## Current limitations

- The worker host is executable, but no academic connector job handler is registered yet.
- There is no concrete University of Isfahan LMS adapter. Do not infer the LMS vendor or scrape undocumented/private endpoints.
- The worker does not yet execute sync runs, refresh connector credentials, or project connector records into academic domain tables.
- A production worker deployment, metrics/alerts and dead-letter operator drill have not been performed.
- This is a runtime foundation, not Phase 4 completion or production readiness.
