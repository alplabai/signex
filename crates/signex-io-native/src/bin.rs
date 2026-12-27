//! Where a delete puts a file: the platform's Recycle Bin or Trash, never a
//! permanent removal (#2652). The configurator hands [`OsBin`] to the
//! document store; a test hands in a stand-in, so no test fills the real bin.

use std::fmt::Debug;
use std::path::Path;

use signex_io::Failure;

/// A bin the document store moves files into.
pub trait Bin: Debug + Send + Sync {
    /// Move the file at `path`, or the folder there with everything in it,
    /// to the bin.
    ///
    /// # Errors
    ///
    /// Why it was not moved: `Failure::NoBin` where there is no bin. Nothing
    /// is removed then.
    fn move_to_bin(&self, path: &Path) -> Result<(), Failure>;
}

/// The platform's Recycle Bin (Windows) or Trash (macOS, Linux).
#[derive(Debug, Clone, Copy, Default)]
pub struct OsBin;

impl Bin for OsBin {
    fn move_to_bin(&self, path: &Path) -> Result<(), Failure> {
        if has_no_bin(path) {
            return Err(Failure::NoBin);
        }
        #[allow(
            clippy::disallowed_methods,
            reason = "the one place that may use the OS bin"
        )]
        let moved = trash::delete(path);
        moved.map_err(|error| Failure::Io(error.to_string()))
    }
}

/// A Windows network share has no Recycle Bin, and the shell deletes from one
/// permanently, so it is refused here. Elsewhere the `trash` crate reports a
/// volume it has no trash folder for as an error.
#[cfg(target_os = "windows")]
fn has_no_bin(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    )
}

#[cfg(not(target_os = "windows"))]
fn has_no_bin(_path: &Path) -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::{Bin as _, OsBin};
    use signex_io::Failure;
    use std::path::Path;

    #[test]
    fn a_network_share_is_refused_before_anything_moves() {
        for share in [r"\\server\share\a.snxsch", r"\\?\UNC\server\share\a.snxsch"] {
            assert_eq!(
                OsBin.move_to_bin(Path::new(share)),
                Err(Failure::NoBin),
                "{share}"
            );
        }
    }
}
