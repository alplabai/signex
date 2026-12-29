//! The library adapter's own file access, held in the open (#3750).
//!
//! A temporary home until ADR-0006 slice 5a moves it into `signex-io-fs`
//! (registered in `scripts/io-census/shell-own.txt`). Callers take a trait and
//! are handed the real implementation at the edge, so a test can stand in.
//! Only the asset read builds without `local-git`: footprint files embed
//! `step/` models with or without version control.

mod asset_files;
#[cfg(feature = "local-git")]
mod attributes_file;
#[cfg(feature = "local-git")]
mod library_locks;
#[cfg(feature = "local-git")]
mod new_file;
#[cfg(feature = "local-git")]
mod part_files;
#[cfg(feature = "local-git")]
mod skip_stamp;
#[cfg(feature = "local-git")]
mod working_files;

pub(crate) use asset_files::{AssetFiles, LocalAssetFiles};
#[cfg(feature = "local-git")]
pub(crate) use attributes_file::{AttributesFile, LocalAttributesFile, Place};
#[cfg(feature = "local-git")]
pub(crate) use library_locks::{LibraryLocks, LocalLibraryLocks};
#[cfg(feature = "local-git")]
pub(crate) use new_file::{LocalNewFile, NewFile};
#[cfg(feature = "local-git")]
pub(crate) use part_files::{LocalPartFiles, PartFiles};
#[cfg(feature = "local-git")]
pub(crate) use skip_stamp::{LocalSkipStamp, SkipStamp};
#[cfg(all(test, feature = "local-git"))]
pub(crate) use working_files::take_hashed;
#[cfg(feature = "local-git")]
pub(crate) use working_files::{LocalWorkingFiles, PreparedFile, WorkingFiles, note_hashed};
