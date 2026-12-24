//! The saved `.snxprj` as a shell port (#3829): the read and the write a
//! library rename's re-point of the project file does, and a delete's restore
//! of its original bytes (#3960), on the local disk.

use std::cell::Cell;
use std::path::Path;

use signex_types::project::{
    ProjectData, ProjectError, SavedProjectFile, encode_project, parse_project,
};

use crate::persist::ContentHash;

/// The saved project file on the local disk. The write follows a link to a
/// regular file, so a linked project file stays a link, as a save keeps it.
/// The document lease hook is asked before the job that writes it starts
/// (`handle_rename_submit`, listed in the project-file writers test).
///
/// It remembers what it found and what it wrote last, so the open project's
/// next save compares with the file as the job left it.
#[derive(Default)]
pub(crate) struct LocalSavedProject {
    found: Cell<Option<ContentHash>>,
    written: Cell<Option<ContentHash>>,
}

impl LocalSavedProject {
    /// The hashes of the file before the job and after its last write;
    /// `None` when it was not rewritten.
    pub(crate) fn rewrite(&self) -> Option<(ContentHash, ContentHash)> {
        self.found.get().zip(self.written.get())
    }
}

impl SavedProjectFile for LocalSavedProject {
    fn read(&self, path: &Path) -> Result<Option<ProjectData>, ProjectError> {
        if !path.exists() {
            return Ok(None);
        }
        parse_project(path).map(Some)
    }

    fn write(&self, path: &Path, data: &ProjectData) -> Result<(), ProjectError> {
        data.refuse_save()
            .map_err(|source| ProjectError::ReadOnly {
                path: path.display().to_string(),
                source,
            })?;
        let io = |source: std::io::Error| ProjectError::Io {
            path: path.display().to_string(),
            source,
        };
        let bytes = encode_project(data).map_err(|e| io(std::io::Error::other(e.to_string())))?;
        signex_types::atomic_io::atomic_write_existing_dir(path, &bytes).map_err(io)?;
        if self.found.get().is_none() {
            let read = data.source_hash().map(ContentHash::from_raw);
            self.found.set(read);
        }
        self.written.set(Some(ContentHash::of(&bytes)));
        Ok(())
    }

    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        signex_types::atomic_io::atomic_write_existing_dir(path, bytes)?;
        self.written.set(Some(ContentHash::of(bytes)));
        Ok(())
    }
}
