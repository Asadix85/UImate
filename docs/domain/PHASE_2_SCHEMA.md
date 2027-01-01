# Phase 2 identity schema proposal

This is the schema contract for the identity/tenant-safety slice. The migration must implement these invariants, not merely create tables.

## Tables

### app.users

- id UUID PRIMARY KEY
- status: active, suspended, deletion_pending, deleted
- created_at, updated_at: timestamptz
- No email, password, Telegram ID, or LMS credential is required on this root record.

### app.user_profiles

- user_id UUID PRIMARY KEY REFERENCES app.users(id)
- display_name, locale, timezone
- created_at, updated_at
- Exactly one profile per user.

### app.external_identities

- id UUID PRIMARY KEY
- user_id UUID NOT NULL REFERENCES app.users(id)
- provider TEXT NOT NULL
- provider_subject TEXT NOT NULL: opaque stable provider subject; never a client assertion
- verified_at, created_at
- Unique (provider, provider_subject) so one provider identity cannot be attached to two users.
- Unique (user_id, provider) for the initial one-identity-per-provider policy. Revisit through an ADR if product needs multiple accounts from one provider.

### app.user_sessions

- id UUID PRIMARY KEY
- user_id UUID NOT NULL REFERENCES app.users(id)
- token_hash BYTEA NOT NULL UNIQUE, exactly 32 bytes (SHA-256 of a random opaque token)
- created_at, expires_at, last_seen_at, revoked_at
- rotated_from_session_id UUID NULL with same-user composite foreign key
- Optional short, user-visible device_label; never persist raw user-agent or IP by default.
- Index active sessions by (user_id, expires_at).

### app.account_link_challenges

- id UUID PRIMARY KEY
- user_id UUID NOT NULL REFERENCES app.users(id)
- provider TEXT NOT NULL
- challenge_hash BYTEA NOT NULL, exactly 32 bytes
- created_at, expires_at, consumed_at
- Unique (provider, challenge_hash)
- A challenge is single-use and expires quickly; exact TTL is configuration/policy, not a hard-coded database default.

### app.role_assignments

- id UUID PRIMARY KEY
- user_id UUID NOT NULL REFERENCES app.users(id)
- role_key TEXT NOT NULL: initially support_agent or admin; baseline student is implicit
- granted_by_user_id UUID NULL REFERENCES app.users(id)
- granted_at, revoked_at
- Unique active assignment per (user_id, role_key)
- Runtime users may read their own roles but may not grant or revoke roles. User creation and role writes use separately privileged application paths.

### app.audit_events

- id UUID PRIMARY KEY
- actor_user_id UUID NULL REFERENCES app.users(id)
- action TEXT NOT NULL
- target_type TEXT NULL, target_id TEXT NULL
- outcome TEXT NOT NULL: success, denied, failure
- request_id UUID NULL
- metadata JSONB NOT NULL DEFAULT '{}', object only and sanitized
- created_at TIMESTAMPTZ NOT NULL DEFAULT now()
- Append-only for the normal runtime role; no insert/update/delete policy. Audit writes use a separately privileged writer.

## Invariants and indexes

- All internal IDs are UUIDs and all timestamps are timestamptz.
- Provider identities are globally unique per provider.
- Session and challenge secrets are never stored in plaintext.
- Expired/revoked sessions cannot authenticate.
- Consumed/expired challenges cannot be reused.
- Role assignments cannot be self-created by an ordinary user.
- Audit events cannot be modified by the ordinary runtime role.
- All user-owned tables have RLS enabled and forced, with default-deny behavior when app.user_id is missing.
- Runtime database role is non-superuser and has no BYPASSRLS. Provision column-level privileges so users can revoke sessions but cannot extend expiry or alter token hashes.
- No academic or LMS data table is introduced in this migration.

## Migration sequencing

1. Add identity tables and constraints.
2. Add app.current_user_id() helper using transaction-local app.user_id.
3. Enable and force RLS on user-owned tables.
4. Add owner-only policies for ordinary reads/writes.
5. Keep privileged role grants and audit mutation outside ordinary user permissions.
6. Add integration tests that run as a non-superuser role and prove cross-user denial.

The first implementation migration should be reviewed against this document before merge.
