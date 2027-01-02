//! The one reader of a kind's files, for a Reload from disk and a History
//! restore. It is given the bytes and touches no file; what it read it also
//! puts in the place of the open document.

use std::path::Path;

use iced::Task;

use super::document_kinds;
use crate::app::restore_job::{EditStamp, KnownContent, RestoreJobDocument, RestoreKind};
use crate::app::state::DocumentState;
use crate::app::{Message, Signex};
use crate::persist::ContentHash;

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

    /// Put `document` in the place of the open one at `at`. `Err` gives back
    /// a document of another kind, untouched.
    fn install(
        &self,
        app: &mut Signex,
        document: RestoreJobDocument,
        at: ReadTarget<'_>,
    ) -> Result<LandedRead, RestoreJobDocument>;

    /// The file at `path`, open in the tab at index `tab`, was restored and
    /// cannot be read: drop the open document, which a save would write over
    /// it, and raise the error card, which says `card`.
    fn drop_unread(&self, app: &mut Signex, tab: usize, path: &Path, card: String)
    -> Task<Message>;

    /// The hash of everything an edit to the open document at `path` can
    /// change, for a read to compare before it replaces it (#859); dirty
    /// marks are left out, a save is no edit. `None` when this kind holds
    /// nothing there a read could replace: no edit is lost then.
    fn edit_stamp(&self, docs: &DocumentState, path: &Path) -> Option<EditStamp>;

    /// What the open document at `path` was read from or last saved as, for a
    /// restore the document store does not write to compare the file with.
    /// `None` when nothing is open there, and for a kind the store writes:
    /// the store compares with the recorded baseline.
    fn known_content(&self, _docs: &DocumentState, _path: &Path) -> Option<KnownContent> {
        None
    }
}

/// Where a document read back goes.
#[derive(Clone, Copy)]
pub(crate) struct ReadTarget<'a> {
    pub(crate) path: &'a Path,
    /// The index of its tab, which need not be the one in view.
    pub(crate) tab: usize,
    /// The open document as this read may replace it.
    pub(crate) read_from: EditStamp,
    /// The fingerprint of a file read again from disk; `None` for a restore.
    pub(crate) disk: Option<ContentHash>,
}

/// What came of a document read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LandedRead {
    /// False when the older document was kept.
    pub(crate) is_installed: bool,
    /// A repair left the document differing from its file.
    pub(crate) is_repaired: bool,
    /// A restore's bytes are committed now.
    pub(crate) commits: bool,
}

impl LandedRead {
    /// The document is what its file holds.
    pub(crate) const CLEAN: Self = Self {
        is_installed: true,
        is_repaired: false,
        commits: true,
    };
}

/// Install `document` by the kind that takes it; `Err` gives back one that
/// no kind takes.
pub(crate) fn install_read(
    app: &mut Signex,
    mut document: RestoreJobDocument,
    at: ReadTarget<'_>,
) -> Result<LandedRead, RestoreJobDocument> {
    let kinds = document_kinds().into_iter();
    for reader in kinds.filter_map(|kind| kind.file_reader()) {
        match reader.install(app, document, at) {
            Ok(landed) => return Ok(landed),
            Err(given_back) => document = given_back,
        }
    }
    Err(document)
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

/// The reason alone; a reload and a restore put their own words around it.
impl std::fmt::Display for ReadRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotText(error) => write!(f, "{error}"),
            Self::Malformed(error) => write!(f, "{error}"),
            Self::Empty(what) => write!(f, "contains zero {what}"),
        }
    }
}

/// `bytes` as text.
pub(super) fn text_of(bytes: &[u8]) -> Result<&str, ReadRefusal> {
    std::str::from_utf8(bytes).map_err(ReadRefusal::NotText)
}

/// How a file is read back. Picked where the job is made, by the tab, and
/// carried to its worker.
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
