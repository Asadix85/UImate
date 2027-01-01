//! Application use cases and ports.
//!
//! Use cases are introduced alongside the domain model. Delivery and database
//! frameworks must depend on this layer, never the reverse.

#![forbid(unsafe_code)]

/// Session lifecycle use cases and persistence/token/clock ports.
pub mod sessions;
