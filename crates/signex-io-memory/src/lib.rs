//! `signex-io-memory`: `signex-io` ports that keep everything in the process
//! and touch no file (ADR-0006, "Crates of the IO path"). A production
//! adapter: a hermetic run and the tests install it. Only a configurator
//! listed in `scripts/io-census/adapter-users.txt` may name it.
//!
//! - [`MemoryPersonalStore`]: the `PersonalStore` port, empty when it is
//!   made and gone with the process.

mod personal_store;

pub use personal_store::MemoryPersonalStore;
