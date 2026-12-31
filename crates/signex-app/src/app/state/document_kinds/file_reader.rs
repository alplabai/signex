//! The one reader of a kind's files, for a Reload from disk and a History
//! restore. It is given the bytes and touches no file.

use super::document_kinds;
use crate::app::restore_job::{RestoreJobDocument, RestoreKind};

/// Reads the files of one kind of document.
pub(crate) trait FileReader: Sync {
    /// What a Reload and a restore call the files it reads.
    fn reads(&self) -> RestoreKind;

    /// Does the document store write these files whole, and a save compare
    /// the file with the version last read or written, its baseline? False
    /// for a library file, whose save merges with what is on disk.
    fn is_stored_whole(&self) -> bool;

    /// The document `bytes` hold. A sheet that names its library symbol
    /// bodies in its project file still waits for them.
    fn read(&self, bytes: &[u8]) -> Result<RestoreJobDocument, ReadRefusal>;
}

/// Why a file's bytes give no document. Whoever asked words it.
#[derive(Debug)]
pub(crate) enum ReadRefusal {
    /// The bytes are not UTF-8 text.
    NotText(std::str::Utf8Error),
    /// The format's parser refused the file.
    Malformed(Box<dyn std::error::Error + Send + Sync>),
    /// A library file that holds none of what it is a file of.
    Empty(&'static str),
}

impl ReadRefusal {
    /// The refusal of a format's own parser.
    pub(super) fn malformed(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Malformed(Box::new(error))
    }
}

/// `bytes` as text.
pub(super) fn text_of(bytes: &[u8]) -> Result<&str, ReadRefusal> {
    std::str::from_utf8(bytes).map_err(ReadRefusal::NotText)
}

/// How a file is read back. Picked where the job is made and carried to its
/// worker, which cannot reach the registry of kinds.
#[derive(Clone, Copy)]
pub(crate) enum ReadAs {
    /// A library, which has no reader: its tab reloads it.
    Library,
    /// A file of the kind its reader reads.
    File(&'static dyn FileReader),
}

impl ReadAs {
    /// How a file of `kind` is read back; `None` when no document kind has a
    /// reader of it.
    pub(crate) fn of(kind: RestoreKind) -> Option<Self> {
        if kind == RestoreKind::Library {
            return Some(Self::Library);
        }
        document_kinds()
            .into_iter()
            .filter_map(|document| document.file_reader())
            .find(|reader| reader.reads() == kind)
            .map(Self::File)
    }

    pub(crate) fn restore_kind(self) -> RestoreKind {
        match self {
            Self::Library => RestoreKind::Library,
            Self::File(reader) => reader.reads(),
        }
    }

    /// [`FileReader::is_stored_whole`]; a library is not.
    pub(crate) fn is_stored_whole(self) -> bool {
        match self {
            Self::Library => false,
            Self::File(reader) => reader.is_stored_whole(),
        }
    }
}

impl std::fmt::Debug for ReadAs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ReadAs").field(&self.restore_kind()).finish()
    }
}
