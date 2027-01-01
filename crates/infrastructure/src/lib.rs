//! Adapters for PostgreSQL and external systems.
//!
//! Concrete repositories and connector clients are introduced only after
//! domain contracts and data ownership rules are established.

#![forbid(unsafe_code)]

/// PostgreSQL-backed session lifecycle adapter and secure token issuer.
pub mod sessions;
