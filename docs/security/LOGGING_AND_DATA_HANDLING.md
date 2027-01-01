# Logging and sensitive-data boundaries

## Never log

- Passwords, access tokens, refresh tokens, API keys, signing secrets.
- Session cookies, authorization headers, Telegram init data or bot tokens.
- Raw LMS responses, which may contain student records and reusable session material.
- Full request/response bodies for authenticated academic endpoints.
- Database URLs or connection strings.

## Safe observability defaults

- Use structured events with stable event names.
- Attach request/correlation IDs, route templates, status codes, durations and coarse outcome categories.
- Redact authorization, cookie, set-cookie and proxy authorization headers before any HTTP trace layer records them.
- Prefer internal opaque IDs only where operationally necessary; do not use email addresses, student numbers or Telegram IDs as metric labels.
- Keep high-cardinality or user-identifying values out of metric dimensions.
- Log error classes and safe context, not raw upstream payloads or secrets.

## Review requirement

Before adding a field to a log, trace, metric, audit event or error response, document why it is needed, whether it can identify a student, how long it is retained, and how it is redacted.
