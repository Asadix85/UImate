# Institutional OIDC operations runbook

**Status:** pre-production procedure; no institution is enabled by default.

This runbook describes how an authorized operator validates and rotates an institution's OIDC configuration. It does not supply or assume University of Isfahan issuer values, client identifiers, endpoints, or secrets.

## Preconditions

- Obtain the institution's official OIDC relying-party documentation and written authorization for the integration.
- Register the exact callback URL `https://<api-host>/api/v1/oidc/callback` with the institution.
- Confirm the issuer, client ID, authorization endpoint, token endpoint, JWKS URI, supported signing algorithms, subject stability, audience behavior, and logout/revocation expectations with the institution.
- Confirm the application origin and API callback are HTTPS and use the exact registered host/path.
- Provision the least-privilege PostgreSQL roles using the reviewed script in `infra/ops/provision-identity-roles.sql`.
- Use a managed deployment secret store. Never put client secrets or protocol encryption keys in Git, SQL rows, issue comments, CI logs, or operator shell history.

## Runtime configuration

The API requires:

- `APP_ORIGIN`: normalized HTTPS origin of the UImate frontend.
- `UIMATE_OIDC_CALLBACK_URL`: exact HTTPS callback URL registered at the institution.
- `UIMATE_OIDC_PROTOCOL_KEY_HEX`: 32 random bytes encoded as 64 hexadecimal characters. This key encrypts server-side PKCE verifier and nonce material.
- Each enabled institution row uses `client_secret_ref` in the exact form `env://UPPERCASE_SECRET_NAME`. The named secret is injected into the API process by the secret manager; arbitrary paths and URLs are rejected.

OIDC is disabled when callback URL and protocol key are both absent. Partial or malformed configuration must fail startup. Never enable a row until the provider values and callback registration have been independently verified.

## Configuration validation checklist

1. Confirm issuer is the institution's documented HTTPS issuer, not a user-supplied discovery URL.
2. Confirm authorization, token and JWKS endpoint values exactly match the institution's approved metadata.
3. Confirm redirect URI exactly matches `UIMATE_OIDC_CALLBACK_URL`.
4. Confirm client ID and configured audience policy with the institution.
5. Confirm the secret reference points to the intended secret-manager variable; do not print the value.
6. Verify test login using an institution-provided sandbox account and a pre-linked UImate test identity.
7. Verify unknown/unlinked subjects are denied and no account is provisioned automatically.
8. Verify account linking requires an active session and recent reauthentication.
9. Verify callback state is one-time, PKCE and nonce checks are enforced, and no authorization code or token appears in logs.
10. Verify the security outbox records the expected sanitized lifecycle events.

## Client-secret rotation

1. Ask the institution to issue a replacement client secret and confirm the overlap/activation window.
2. Add the new secret to the managed secret store under a new environment-variable name.
3. Update the institution's `client_secret_ref` to the new `env://...` reference using the approved operator path.
4. Restart/reload API instances so the new secret is resolved; do not expose the value in logs.
5. Run the sandbox sign-in and account-link verification checklist.
6. Revoke the old secret at the institution only after the new credential is verified across all API instances.
7. Remove the old secret-manager entry and record the rotation timestamp and operator identity in the approved audit system.

## Protocol-key rotation

The OIDC protocol encryption key protects in-flight transaction secrets. Rotation must account for unconsumed transactions: changing the key immediately makes those transactions unreadable and causes their callbacks to fail closed. Schedule rotation during a maintenance window, allow short-lived transactions (maximum five minutes) to expire or explicitly invalidate them, update the secret atomically across API instances, then verify a fresh sandbox flow. Never reuse the client secret as the protocol key.

## Incident response

- Disable the institution's SSO configuration if issuer metadata, signing keys, endpoint integrity, or client-secret control is in doubt.
- Revoke affected UImate sessions using the existing session revocation controls.
- Preserve sanitized security-outbox events and operational timestamps.
- Do not copy raw tokens, assertions, authorization codes, cookies, PKCE verifiers, or nonce values into incident tickets.
- Re-enable only after the institution confirms remediation and the full validation checklist passes.

## Known limitations

- No official University of Isfahan OIDC configuration or credentials have been supplied.
- Public OIDC rate limiting and controlled mock-provider success-path integration coverage remain release blockers.
- Account provisioning and recovery remain fail-closed and require a product/security decision before implementation.
- This runbook is not evidence of a production security review or an operational drill.
