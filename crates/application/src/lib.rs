//! Application use cases and ports.
//!
//! Use cases are introduced alongside the domain model. Delivery and database
//! frameworks must depend on this layer, never the reverse.

#![forbid(unsafe_code)]

/// Academic core validation and use-case input types.
pub mod academic;
/// Provider-neutral account-link challenge and external identity use cases.
pub mod account_links;
/// Append-only audit event contract.
pub mod audit;
/// Provider-neutral LMS connector contracts.
pub mod connectors;
/// Privileged role-management use cases.
pub mod roles;
/// Session lifecycle use cases and persistence/token/clock ports.
pub mod sessions;
