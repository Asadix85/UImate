# PostgreSQL migrations

This directory contains versioned SQLx migrations for the **new** UImate schema.

- Start from an empty PostgreSQL database.
- Never import legacy SQLite users, credentials, sessions, academic records or history.
- Add schema changes as forward-only, reviewable migrations.
- Test migrations against a freshly created database and a database at the previous supported version.
- Do not run destructive or production migrations automatically during API startup.
- Keep synthetic seed data separate from schema migrations.
- Never place production data, credentials or dumps in this directory.

The Phase 2 identity migration creates users, profiles, provider-neutral external identities, hashed sessions/challenges, privileged role assignments, audit events, and RLS policies. Review `docs/domain/PHASE_2_SCHEMA.md` before changing it.

- Migrations never create production database roles or grant production privileges.
- The runtime role must be non-superuser and must not have `BYPASSRLS`.
- User context is set transaction-locally through `app.user_id`; never at connection scope.
- Session authentication resolves an opaque token through `app.resolve_session(text)` before setting user context. Its SECURITY DEFINER owner is the non-login `uimate_auth_lookup` role, which has SELECT only on `app.users` and `app.user_sessions`; the ordinary runtime role receives EXECUTE only.
- CI integration tests create a disposable non-superuser role and verify cross-user denial and missing-context default deny.
- Role assignment writes and audit mutations are intentionally unavailable to the ordinary user-scoped role.

## Phase 3 and Phase 4 migrations

- Phase 3 adds a transactional security-event outbox, idempotent audit delivery, passkey credential metadata, hashed recovery codes, WebAuthn challenge hashes and institution-managed OIDC transaction/configuration records.
- Phase 3.4 stores webauthn-rs ceremony state and complete passkey credentials as bounded JSONB payloads in PostgreSQL. The serialization feature is enabled only for this server-side persistence boundary; ceremony state must never be sent to the browser, cookie, or local storage. The complete serialized credential is the verification source of truth; COSE key/counter/transport columns are derived projections.
- Institutional OIDC uses the audited openidconnect client with HTTPS-only, exact-host allowlisted discovery endpoints and redirects disabled. State and nonce are hashed; the PKCE verifier and raw nonce are encrypted together with XChaCha20-Poly1305 using a 32-byte key from the secret manager. Callback state is consumed atomically before token exchange. The encrypted database column is named `protocol_secrets_ciphertext` because it contains both values.
- Phase 4 adds durable jobs, institution/connector configuration, user-owned connector accounts, sync runs, checkpoints and idempotent connector-record snapshots.
- User-owned connector and sync tables use forced RLS and composite ownership constraints.
- Production roles are provisioned only through reviewed out-of-band scripts. The outbox worker, job scheduler and audit writer use separate least-privilege logins.
- A migration creating tables or contracts does not mean a live provider integration is complete.
