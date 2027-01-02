//! Adapters for PostgreSQL and external systems.
//!
//! Concrete repositories and connector clients are introduced only after
//! domain contracts and data ownership rules are established.

#![forbid(unsafe_code)]

/// User-scoped academic courses, tasks, calendar and feed repository.
pub mod academic;
/// PostgreSQL-backed account-link repository and secure challenge issuer.
pub mod account_links;
/// Dedicated append-only PostgreSQL audit writer.
pub mod audit;
/// PostgreSQL durable job queue for connector synchronization.
pub mod jobs;
/// Institutional OpenID Connect authorization and identity verification.
pub mod oidc;
/// Server-managed institutional OIDC configuration lookup and secret resolution.
pub mod oidc_config;
/// Encrypted, single-use institutional OIDC transaction persistence.
pub mod oidc_transactions;
/// Durable security-event outbox dispatcher.
pub mod outbox;
/// PostgreSQL passkey ceremony and credential repository.
pub mod passkey_repository;
/// Server-side WebAuthn passkey ceremony and credential verifier.
pub mod passkeys;
/// Dedicated privileged PostgreSQL role-management adapter.
pub mod roles;
/// PostgreSQL-backed session lifecycle adapter and secure token issuer.
pub mod sessions;
/// User-scoped sync runs, records and checkpoint persistence.
pub mod sync;
