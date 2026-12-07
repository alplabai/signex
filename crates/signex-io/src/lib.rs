//! The IO contracts the application core drives (ADR-0006, "Crates of the IO
//! path"). A leaf crate: no IO, no clock read, no thread, no runtime, so it
//! builds for wasm32-unknown-unknown. The adapters that do the IO live in the
//! `signex-io-<env>` crates.

mod content_hash;
mod reply;

pub use content_hash::ContentHash;
pub use reply::{Lost, Reply, Unsupported};
