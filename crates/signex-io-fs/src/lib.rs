//! `signex-io-fs`: the file-system adapter of ADR-0006 for headless callers.
//!
//! A host that reads and writes project files (today `signex-batch`) hands
//! its library a port and fills that port from this crate, so the library
//! holds no file IO. Only a configurator file named in
//! `scripts/io-census/adapter-users.txt` may name this crate.
//!
//! - [`read_capped`]: the bytes of a regular file, refused over a size cap.
//! - [`list_dir`]: a folder's entries, sorted.
//! - [`write_atomic`]: replace a file all at once, by
//!   `signex_types::atomic_io`.
//! - [`absolute`]: a path against the working directory.
//! - [`unix_seconds`]: the clock, pinned by `SOURCE_DATE_EPOCH` when set.

mod clock;
mod error;
mod ops;

#[cfg(test)]
mod tests;

pub use clock::{SOURCE_DATE_EPOCH, unix_seconds};
pub use error::FsError;
pub use ops::{absolute, list_dir, read_capped, write_atomic};
