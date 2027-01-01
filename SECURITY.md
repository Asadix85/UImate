# Security policy

## Reporting a vulnerability

Do not open a public issue for a suspected vulnerability. Report it privately through GitHub's **Report a vulnerability** feature for this repository, including the affected commit, impact, reproduction notes, and any safe proof of concept. Do not include real student records, credentials, cookies, tokens, or private LMS responses.

## Data handling rules

- Never commit secrets, personal student data, production database dumps, session cookies, Telegram init data, or LMS credentials.
- Use synthetic fixtures for tests and examples.
- Do not log passwords, bearer tokens, session cookies, Telegram init data, or raw LMS responses.
- Keep local environment files out of version control.
- Do not run destructive migrations against shared or production databases without an explicit reviewed deployment plan.
- UImate starts from a clean database; no legacy user data or credentials are imported.

## Scope

The current repository is an early development project. A passing CI run is not a security certification or penetration test. Reported issues will be triaged according to impact, exploitability, and affected users.
