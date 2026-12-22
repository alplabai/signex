//! The library adapter's own file access, held in the open (#3750).
//!
//! A temporary home until ADR-0006 slice 5a moves it into `signex-io-fs`
//! (registered in `scripts/io-census/shell-own.txt`). Callers take a trait and
//! are handed the real implementation at the edge, so a test can stand in.

mod attributes_file;
mod library_locks;
mod new_file;
mod part_files;
mod skip_stamp;
mod working_files;

pub(crate) use attributes_file::{AttributesFile, LocalAttributesFile, Place};
pub(crate) use library_locks::{LibraryLocks, LocalLibraryLocks};
pub(crate) use new_file::{LocalNewFile, NewFile};
pub(crate) use part_files::{LocalPartFiles, PartFiles};
pub(crate) use skip_stamp::{LocalSkipStamp, SkipStamp};
#[cfg(test)]
pub(crate) use working_files::take_hashed;
pub(crate) use working_files::{LocalWorkingFiles, PreparedFile, WorkingFiles, note_hashed};
