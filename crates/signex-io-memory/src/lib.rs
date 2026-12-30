//! `signex-io-memory`: `signex-io` ports that keep everything in the process
//! and touch no file (ADR-0006, "Crates of the IO path"). A production
//! adapter: a hermetic run and the tests install it. Only a configurator
//! listed in `scripts/io-census/adapter-users.txt` may name it.
//!
//! - [`MemoryPersonalStore`]: the `PersonalStore` port, empty when it is
//!   made and gone with the process.
//! - [`MemoryRecoveryStore`]: the `RecoveryStore` port, likewise.

mod personal_store;
mod recovery_store;

pub use personal_store::MemoryPersonalStore;
pub use recovery_store::MemoryRecoveryStore;
