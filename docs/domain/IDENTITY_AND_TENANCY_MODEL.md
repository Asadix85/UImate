# Identity and tenancy model

## 1. Purpose and scope

This model defines who a UImate user is, how external identities are linked, how application sessions are controlled, and how user-owned data is isolated.

It does not choose a password/passkey provider, define the first university connector, or authorize LMS credential retention. Those remain governed by ADR 0005 and the open-decision list.

## 2. Core concepts

| Concept | Meaning | Ownership |
|---|---|---|
| User | A person's UImate account and stable internal identity | Global identity |
| User profile | Display name, locale, timezone, and user-facing preferences | One user |
| External identity | A verified identity at an external provider, identified by provider + opaque subject | One user; provider subject globally unique |
| Session | A revocable UImate browser/client session represented by a random secret whose hash is stored | One user |
| Account-link challenge | Short-lived, one-time proof that authorizes linking an external identity to an authenticated UImate user | One user |
| Role assignment | A grant of a named privilege, issued by an authorized actor | User or explicitly scoped resource |
| Audit event | Append-only record of a security- or administration-relevant action | Actor and target, with restricted visibility |
| Institution | A university or other academic organization supported by UImate | Shared reference data; later phase |
| Tenant context | The authenticated user and, when needed, institution scope for one operation | Transaction-local |

A Telegram identity is an external identity with provider `telegram`. Telegram identity is not itself a UImate account and must never be trusted from a client-supplied numeric ID.

## 3. Trust boundaries

1. **Browser / Telegram WebView → UImate API:** untrusted client input. The API authenticates the request and derives the user identity.
2. **Telegram platform → UImate API:** signed `initData` must be validated server-side, including freshness and replay protections, before it can establish or link an identity.
3. **UImate API → PostgreSQL:** the API sets the authenticated user context inside a transaction. RLS provides a second barrier against missing ownership predicates.
4. **Privileged operations:** role grants, support access, account recovery, and audit administration use explicit service authorization and append audit records. Ordinary user-scoped queries must not silently bypass RLS.
5. **External LMS:** institution proof and connector authorization are distinct from UImate sign-in. Credential storage is not designed in this phase.

## 4. Identity lifecycle

- A new UImate user receives an internal UUID.
- Authentication method(s) are attached through provider-neutral identity records; authentication-specific credential storage is not added until the product owner chooses the sign-in and recovery policy.
- External identities are linked only after a server-verified proof flow.
- A provider subject can belong to only one active UImate user.
- Unlinking an external identity requires an authenticated, audited operation and must not strand the account without a usable sign-in method.
- User deletion is a lifecycle state, not a blind cascade. Retention and legal/operational exceptions remain to be decided.

## 5. Session lifecycle

- Generate high-entropy random session secrets; store only a one-way cryptographic hash.
- Use `Secure`, `HttpOnly`, appropriately `SameSite` cookies for web sessions; state-changing cookie-authenticated requests require CSRF defenses.
- Session records have explicit expiry, revocation, last-use timestamps, and rotation lineage.
- Rotation revokes the prior session and creates a successor transactionally.
- Logout revokes the current session; “log out all devices” revokes all active sessions for the user.
- Session identifiers, cookie values, authorization headers, and raw Telegram init data must never enter logs or analytics.
- Exact expiry windows and refresh strategy require product/security review before production.

## 6. Telegram account-link lifecycle

1. The user is already authenticated to UImate.
2. UImate creates a cryptographically random, short-lived challenge and stores only its hash, bound to the user and provider.
3. The Telegram flow returns the challenge to the backend together with the original signed Telegram `initData`.
4. The backend validates Telegram's signature and `auth_date`, checks challenge expiry and unused status, and derives the Telegram subject from the verified payload.
5. In one database transaction, it consumes the challenge and inserts the unique external identity. A uniqueness conflict means the Telegram account is already linked elsewhere; do not silently transfer it.
6. The result is recorded in the audit trail. Replays and expired challenges fail closed.

The client never gets to choose the Telegram subject that is stored.

## 7. Roles and privileged access

- Ordinary users receive baseline student capabilities by policy; no self-service role grant exists.
- `support_agent` and `admin` are privileged roles.
- Role grants/revocations require a privileged workflow, actor identity, reason, timestamp, and audit event.
- Support access to a user's academic records is explicit, time-bounded where practical, and auditable.
- A user-facing role query may expose only that user's own effective role assignments.
- Do not grant the general API database role unrestricted write access to role assignments or audit history.

## 8. Tenant and row ownership

Phase 2 starts with user isolation. Institution-level sharing is modeled separately in later academic phases.

- User-owned rows carry a non-null `user_id`.
- External identities and sessions are user-owned.
- Shared institution/course data must not be made visible merely because the caller knows its UUID; access will be mediated by an enrollment or another explicit relationship in the academic model.
- Repository/service methods require an authenticated user context for user-owned data.
- RLS is enabled and forced on user-owned tables where supported.
- Policies fail closed when the transaction-local user context is absent.
- Runtime connections use a non-superuser role without `BYPASSRLS`.
- Every operation is tested for both allowed owner access and denied cross-user access.

RLS protects against accidental query omissions. It does not protect against a compromised application role that can freely impersonate arbitrary users by setting the context variable; the API must authenticate before setting it, and database privileges must remain least-privileged.

## 9. Transaction-local user context

The API sets context only inside an explicit transaction, using a parameterized call equivalent to:

```sql
SELECT set_config('app.user_id', $1, true);
```

The third argument makes the setting transaction-local. It must not be set at connection/session scope because SQLx pools reuse connections. Every transaction that accesses RLS-protected data sets the context before the first query. Background jobs must establish an explicit owner context or use a separately reviewed service role.

## 10. Privacy and audit

- Store the minimum identity attributes required for account operation.
- Provider subjects and device labels are sensitive identifiers; keep them out of logs and metric labels.
- Audit metadata is structured, size-limited, and redacted. Never put credentials, cookies, tokens, raw init data, or full upstream payloads in it.
- Audit events are append-only for the runtime application role.
- Retention, account export, deletion, and legal-hold rules remain open decisions.

## 11. Decisions deliberately not made

- Passkey/WebAuthn sign-in as the only method vs passkey-first with a fallback.
- Whether email identity or university SSO is required at launch.
- Account recovery and lost-authenticator handling.
- Exact session TTL, idle timeout, and rotation cadence.
- Support access/impersonation policy and whether it is needed at all.
- First institution and institutional account proof flow.
- Data retention and deletion exceptions.

No implementation may silently choose these policies.
