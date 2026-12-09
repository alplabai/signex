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
//! - [`write_new`], [`create_new_folder`]: make a file all at once, or a
//!   folder, refused when anything is there (#3695).
//! - [`absolute`]: a path against the working directory.
//! - [`escapes_through_symlink`]: whether a path leaves a folder by a link.
//! - [`resolve`], [`exists`], [`is_folder`], [`create_folder`]: the probes of
//!   an output job's Package (links followed, is it there, is it a folder,
//!   make a folder).
//! - [`unix_seconds`]: the clock, pinned by `SOURCE_DATE_EPOCH` when set;
//!   [`epoch_warning`] words the problem when that value is malformed.
//! - [`read_library`]: a local library's rows, cached prices and symbol names,
//!   read-only, for the BOM's library columns (#3639).
//! - [`read_footprint_models`]: the 3D models of a board's library
//!   footprints from local libraries, read-only, for a DRC run's part bodies
//!   (#3663).

mod clock;
mod error;
mod library;
mod ops;

#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod new_tests;
#[cfg(test)]
mod tests;

pub use clock::{SOURCE_DATE_EPOCH, epoch_warning, unix_seconds};
pub use error::FsError;
pub use library::{read_footprint_models, read_library};
pub use ops::{
    absolute, create_folder, create_new_folder, escapes_through_symlink, exists, is_folder,
    list_dir, read_capped, resolve, write_atomic, write_new,
};
