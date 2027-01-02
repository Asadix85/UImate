# Phase 3.7 — Institutional OIDC sign-in and account linking

**Status:** implementation in progress; not production-ready  
**Branch:** `phase-3.7/institutional-oidc-sign-in`  
**Base:** `main` after Phase 3.6 / PR #15

## Implemented in this branch

- Added a read-only PostgreSQL adapter for enabled institution SSO configuration.
- Client secrets are resolved only from server-side `env://VARIABLE_NAME` references. Arbitrary URLs, filesystem paths and client-provided secret references are rejected.
- OIDC discovery metadata must match the exact authorization, token and JWKS endpoint URLs stored in the institution configuration. HTTPS and host allowlisting remain enforced.
- The current verifier accepts one configured audience, exactly equal to the registered client ID.
- Added public OIDC login start and callback routes. Login succeeds only for a previously linked external identity belonging to an active UImate account; there is no automatic account creation or email-based account linking.
- Added authenticated OIDC account linking. The start endpoint requires the exact configured Origin, a valid session and authentication within the previous 10 minutes. The callback re-resolves the same session and user before linking.
- OIDC account-link transactions have a one-time `identity_linked_at` completion marker. Identity insertion and the security event are committed together.
- Successful login issues a host-only Secure/HttpOnly/SameSite=Lax cookie and redirects to the configured application origin.
- Added `app.issue_oidc_session`, a restricted SECURITY DEFINER function that resolves only a pre-linked active identity, serializes against account status changes, inserts the session and appends authentication/session events atomically.
- Added `authenticated_at` to sessions, backfilled from the original `created_at`. Session rotations preserve it.
- Added `app.rotate_session`, a restricted SECURITY DEFINER function. The runtime role cannot set or reset `authenticated_at` directly; the function atomically revokes the predecessor, inserts the successor and appends the rotation event.
- Updated `infra/ops/provision-identity-roles.sql` with the exact role ownership and function grants.
- Added API unit tests for disabled OIDC, origin validation, cookie parsing, callback URL validation, key parsing, provider key stability, secure cookies and the 10-minute reauthentication window.
- Extended PostgreSQL session integration coverage for OIDC session issuance and rotation timestamp preservation.
- Added a PostgreSQL repository integration test for OIDC identity linking, user/config transaction binding, audit persistence and replay rejection.
- Added an API callback integration test proving provider-declared errors consume the OIDC state exactly once, persist the consume audit event, and reject replay without contacting the provider.
- Added `docs/runbooks/institutional-oidc.md` covering official configuration validation, secret-manager requirements, client-secret/protocol-key rotation and incident response.

## Required runtime configuration

OIDC remains disabled unless both `UIMATE_OIDC_CALLBACK_URL` and `UIMATE_OIDC_PROTOCOL_KEY_HEX` are configured. `APP_ORIGIN` must also be valid. Each enabled institution configuration must contain exact issuer/endpoint/redirect values and a `client_secret_ref` of the form `env://UPPERCASE_SECRET_NAME`. The referenced secret must be injected into the API process by the deployment secret manager.

No real University of Isfahan issuer, client ID, endpoints, redirect registration or client secret have been supplied. Do not invent them or enable OIDC against guessed values.

## Outstanding before this phase can be considered complete

1. Final-SHA CI, Security and PostgreSQL integration checks must pass.
2. Extend API integration tests to cover successful and rejected login/account-link callbacks against a controlled mock OIDC provider; the provider-error state-consumption path is now covered.
3. Add abuse/rate limiting for public OIDC start and callback endpoints, using a deployment-aware client identity strategy.
4. [x] Add an operational SSO configuration validation and secret-rotation runbook. A real institution-specific operational drill remains outstanding.
5. Decide and implement the initial account provisioning and recovery workflow. Current policy is fail-closed: no auto-provisioning and no email-based identity linking.
6. Obtain and validate official institutional OIDC configuration before enabling the provider.
7. No production deployment or beta is authorized by this branch.

## Verification

- Rust formatting correction committed as `6e6b25f60926d78f8eacab52ccbd36bc7ab41761`; its Security run passed, while its CI run was cancelled after the next commit superseded it.
- Added callback state-consumption/replay integration coverage in `375992af00af1526d68f8b5299015ebd5fb39ca7`.
- CI `53304739782` and Security `53304739821` were queued at the time of this report update.
- Corrected the exact formatting differences from CI on `59a287d7ab06a96e74d94fcd6cba3b7b180e82fd`; commit `dc4e1860f2781db5120090cd5e08c3b743324c06` passed Security while CI was still running at the time of this report update.
- Added the OIDC operations runbook in `ace357b7ab85637a7dea69a22bea95131a2e36a7`; final CI/Security for the latest branch SHA must be rechecked.
- The first post-format CI reached Clippy and found two `uninlined_format_args` warnings in the new PostgreSQL account-link test; both were corrected in `305e1f85674f7f8ec64d1a8eb91d689f0ec9e252`.
- Final CI/Security for the newest branch SHA remains required; no test result is inferred from earlier runs.
- A PostgreSQL regression test exposed that migration `20270101000011_session_authentication_time.sql` had replaced the resolver without retaining the 14-day idle predicate. Restored the predicate in commit `e0d0f7f4c4fb025ed35250a2e01feb043d314212`; the existing idle-expiry integration assertion now guards this behavior.
- A follow-up PostgreSQL integration run confirmed the resolver idle predicate but exposed a test fixture using hyphenated bearer tokens that violate the actual alphanumeric session-token contract. Replaced those fixtures with valid alphanumeric values in commit `60018032b6f85dd596d97715f2c0a6928a6325b4`.
- A subsequent integration run found the rotation function could use transaction-start `now()` for the successor's `created_at`, which can precede a later preserved `authenticated_at` in long-running transactions. The function now explicitly writes `statement_timestamp()` for the successor creation time in migration `20270101000012_atomic_session_rotation.sql` (commit `47f03322af769cdf986f45e754c374b4ac209924`).
- Final CI/Security on the latest branch SHA remain required; do not infer success from earlier runs.
