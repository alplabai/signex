//! `signex-io-native`: the native adapters of ADR-0006 ("Crates of the IO
//! path"), the `signex-io` ports on the desktop and CLI file system. Only a
//! configurator listed in `scripts/io-census/adapter-users.txt` may name it;
//! no configurator installs it yet (write-ledger.md, Stage C).
//!
//! - [`ScopedFs`]: the confine roots, opened and bound by the configurator
//!   when it grants them (B7), shared by the native ports.

mod scoped_fs;

#[cfg(test)]
mod tests;

pub use scoped_fs::{RootRefused, Scoped, ScopedFs};
