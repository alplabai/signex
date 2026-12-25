//! The shared confine scenarios against the frozen `confined_fs` copy: the
//! same file `signex-io-platform-fs` runs against its `Root`, so the two
//! copies keep one behaviour until this one goes
//! (`docs/architecture/confine-freeze.md`; decided 2026-12-17, Hakan). The
//! file lives outside every crate (`tests/shared/` at the repository root)
//! and is read as source; nothing here depends on that crate.

#[path = "../../../../../tests/shared/confine_scenarios.rs"]
mod confine;

use std::io;
use std::path::Path;

use confine::{Confined, Seen};

use super::confined_fs::{Landing, check_read, check_write};

/// The frozen copy as its callers use it with a confine.
struct Frozen;

fn seen(error: &io::Error) -> Seen {
    match error.kind() {
        io::ErrorKind::NotFound => Seen::Missing,
        io::ErrorKind::AlreadyExists => Seen::Taken,
        _ => Seen::Refused,
    }
}

impl Confined for Frozen {
    fn read(&self, root: &Path, path: &Path, max_bytes: u64) -> Result<Vec<u8>, Seen> {
        check_read(root, path)
            .and_then(|checked| checked.read(max_bytes))
            .map_err(|e| seen(&e))
    }

    fn write(&self, root: &Path, target: &Path, bytes: &[u8], new: bool) -> Result<(), Seen> {
        let landing = if new {
            Landing::New
        } else {
            Landing::ReplaceInExistingFolder
        };
        check_write(root, target)
            .and_then(|checked| checked.write(bytes, landing))
            .map_err(|e| seen(&e))
    }
}

#[test]
fn the_shared_confine_scenarios_hold_for_the_frozen_copy() {
    confine::run_all(&Frozen);
}
