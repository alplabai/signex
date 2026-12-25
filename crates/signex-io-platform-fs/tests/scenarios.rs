//! The shared confine scenarios against this crate's `Root`
//! (`tests/shared/confine_scenarios.rs` at the repository root, outside every
//! crate; the app's frozen copy runs the same file).

#[path = "../../../tests/shared/confine_scenarios.rs"]
mod confine;

use std::path::Path;

use confine::{Confined, Seen};
use signex_io_platform_fs::{ConfineError, Landing, Links, Root};

/// The block as a document write uses it: links at the name followed when
/// they stay inside.
struct Block;

fn seen(error: &ConfineError) -> Seen {
    match error {
        ConfineError::NotFound | ConfineError::MissingParentDir => Seen::Missing,
        ConfineError::AlreadyExists => Seen::Taken,
        _ => Seen::Refused,
    }
}

impl Confined for Block {
    fn read(&self, root: &Path, path: &Path, max_bytes: u64) -> Result<Vec<u8>, Seen> {
        let root = Root::open(root).map_err(|e| seen(&e))?;
        root.read(path, max_bytes).map_err(|e| seen(&e))
    }

    fn write(&self, root: &Path, target: &Path, bytes: &[u8], new: bool) -> Result<(), Seen> {
        let root = Root::open(root).map_err(|e| seen(&e))?;
        let landing = if new { Landing::New } else { Landing::Replace };
        root.write(target, bytes, landing, Links::FollowInside)
            .map(drop)
            .map_err(|e| seen(&e.cause))
    }
}

#[test]
fn the_shared_confine_scenarios_hold_for_the_block() {
    confine::run_all(&Block);
}
