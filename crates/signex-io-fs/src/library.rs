//! Reading a local library for the BOM's library columns (#3639) and for the
//! parts' 3D models a DRC run measures (#3663).
//!
//! The batch CLI fills its price, lifecycle and library-name cells, and reads
//! its footprints' 3D models, from the libraries a project declares. This is
//! the one place it reads them: through `signex_library`'s read-only local
//! adapter (`LocalGitAdapter::open_to_read`, no Git history is looked at and
//! nothing is written), so the batch library holds no library IO. A library
//! that lives on a library server (mode = database) is refused here: there is
//! no network in the batch CLI.

use std::path::{Path, PathBuf};

use signex_library::LibraryError;
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::{self, LibraryRoot, ModelsRead};
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

use crate::error::FsError;

/// The rows, cached prices and symbol names of the local library at `path`
/// (its `.snxlib` file). `symbols` are the `(library uuid, symbol uuid)` pairs
/// whose names the caller wants; the pairs of other libraries are passed over.
///
/// A missing file is [`FsError::NotFound`]; a file that is not a library, a
/// library-server library, or a library whose table list cannot be read is
/// [`FsError::Library`] with the reason. One table that fails to read does not
/// fail the call: its rows are empty and the reason is in
/// [`LibraryRows::problems`].
pub fn read_library(path: &Path, symbols: &[(Uuid, Uuid)]) -> Result<LibraryRows, FsError> {
    let adapter = LocalGitAdapter::open_to_read(path).map_err(|e| library_error(path, e))?;
    LibraryRows::read(&adapter, symbols.iter().copied()).map_err(|e| library_error(path, e))
}

/// The 3D models of the library footprints `sources` from the local
/// libraries at `libraries` (their `.snxlib` files), read-only, as the app
/// reads them for a DRC run (`signex_library::footprint_model`, #3663). Each
/// library is opened once and found by its own id. A library-server library
/// does not open as a local one, so it is passed over, as is any file that
/// is not a library; a part whose library is not found, or whose model
/// cannot be read, is a failure with its reason, and DRC measures its stored
/// height.
pub fn read_footprint_models(sources: &[FootprintSourceRef], libraries: &[PathBuf]) -> ModelsRead {
    let roots: Vec<LibraryRoot> = libraries.iter().cloned().map(LibraryRoot::at).collect();
    footprint_model::read_footprint_models(sources, &roots, None)
}

fn library_error(path: &Path, error: LibraryError) -> FsError {
    match error {
        LibraryError::LibraryFileMissing { .. } => FsError::NotFound(path.to_path_buf()),
        other => FsError::Library {
            path: path.to_path_buf(),
            reason: other.to_string(),
        },
    }
}
