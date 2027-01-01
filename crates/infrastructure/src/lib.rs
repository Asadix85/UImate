//! Adapters for PostgreSQL and external systems.
//!
//! Concrete repositories and connector clients are introduced only after
//! domain contracts and data ownership rules are established.

#![forbid(unsafe_code)]

/// PostgreSQL-backed account-link repository and secure challenge issuer.
pub mod account_links;
/// Dedicated append-only PostgreSQL audit writer.
pub mod audit;
/// Dedicated privileged PostgreSQL role-management adapter.
pub mod roles;
/// PostgreSQL-backed session lifecycle adapter and secure token issuer.
pub mod sessions;
/// Durable security-event outbox dispatcher.
pub mod outbox;
/// PostgreSQL durable job queue for connector synchronization.
pub mod jobs;
