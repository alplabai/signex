//! The blocking half of a History restore (#859).
//!
//! `handle_history_restore_clicked` used to open the project repo, wait for
//! running saves, rewrite the file from the chosen revision and re-read it
//! inside `update`. All of that is now one job on a worker thread; it never
//! touches `Signex` state and hands the restored document back as plain data
//! for the completion handler to install. The picked version is parsed before
//! anything is written, and replaces only the content the app knows (#4566).

use std::path::{Path, PathBuf};

use signex_library::{DiskStamp, FootprintFile, SymbolFile};
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;

use crate::app::dispatch::library::rewrite_unmounted;
use crate::app::handlers::document_files::VersionSource;
use crate::app::state::document_kinds::{FileReader, ReadAs, ReadRefusal};
use crate::library::external_poll::libraries_changed;
use crate::persist::{ContentHash, DiskDrift, SaveClaim};

/// Fingerprint of a document's in-memory content when a restore started,
/// compared again when it finishes (see `state/sheet_stamp.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditStamp(pub u64);

/// What the tab being restored holds, which decides how the restored file
/// is read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreKind {
    Schematic,
    Pcb,
    Footprint,
    Symbol,
    BlockDiagram,
    /// Library tabs reload from their mounted adapter on the UI side.
    Library,
}

/// The restored file, read back and parsed.
#[derive(Debug, Clone)]
pub enum RestoreJobDocument {
    Schematic(Box<SchematicSheet>),
    Pcb(Box<PcbBoard>),
    Footprint(Box<signex_library::FootprintFile>),
    Symbol(Box<signex_library::SymbolFile>),
    BlockDiagram(Box<signex_types::block_diagram::ReadBlockDiagram>),
    Library,
}

/// A finished restore: the document read back from the restored file, and
/// the exact bytes the restore wrote there. The commit that records the
/// restore uses `bytes`, so an edit to the file after the restore cannot
/// change what "Restore X" says it restored.
#[derive(Debug, Clone)]
pub struct RestoredFile {
    pub document: RestoreJobDocument,
    pub bytes: crate::persist::SharedBytes,
}

/// How a restore failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreFailure {
    /// The revision was not written back; the text is the error card's.
    NotRestored(String),
    /// The file was restored but could not be loaded back into the tab.
    /// `unreadable` is true for an IO error, where reopening can help.
    NotReloaded { why: String, unreadable: bool },
    /// The file is not the version the document was loaded or saved as, so
    /// nothing was written: the File Changed on Disk card asks.
    DiskChanged(DiskDrift),
    /// What the file `held` cannot be read, so nothing was written: the same
    /// restore asked again replaces those bytes.
    Unreadable { held: ContentHash, why: String },
    /// The store did not answer: whether the file was restored is not known.
    Unanswered(String),
}

impl RestoreFailure {
    /// The reason in a sentence, after the file name.
    pub fn reason(&self) -> String {
        match self {
            Self::NotRestored(why)
            | Self::NotReloaded { why, .. }
            | Self::Unreadable { why, .. }
            | Self::Unanswered(why) => why.clone(),
            Self::DiskChanged(drift) => drift.describe().to_owned(),
        }
    }

    /// Whether the file on disk may hold the picked version now.
    pub(crate) fn may_have_written(&self) -> bool {
        match self {
            Self::NotRestored(_) | Self::DiskChanged(_) | Self::Unreadable { .. } => false,
            Self::NotReloaded { .. } | Self::Unanswered(_) => true,
        }
    }
}

/// The version of a file a restore picks from its project's history.
#[derive(Debug, Clone)]
pub struct Revision {
    pub rel_path: PathBuf,
    pub full_path: PathBuf,
    pub sha: String,
    pub(crate) kind: ReadAs,
}

/// What the app last read from or wrote to a file its library's writer
/// restores. A restore replaces only this: a save of these files merges with
/// what is on disk, so no hash of the whole file is recorded for them.
#[derive(Debug, Clone)]
pub enum KnownContent {
    /// The symbols the open editor loaded or last saved.
    Symbol(Box<SymbolFile>),
    /// The file the open editor loaded or, when `is_saved`, last saved: the
    /// file may then hold another window's snap grids.
    Footprint {
        baseline: Box<FootprintFile>,
        is_saved: bool,
    },
    /// The stamp of the library file its open tables were read from. A change
    /// of the same length within one clock tick of the file system is not
    /// seen, as by the poll that watches the file.
    Library(DiskStamp),
}

impl KnownContent {
    /// Whether the file at `path`, whose bytes are `held`, still holds this.
    fn is_held_by(&self, held: &[u8], path: &Path) -> bool {
        match self {
            // Read as it was opened: a repaired draft knows the repaired text.
            Self::Symbol(known) => SymbolFile::from_bytes_repairing(held)
                .is_ok_and(|(file, _)| file.holds_content_of(known)),
            Self::Footprint { baseline, is_saved } => {
                FootprintFile::from_bytes(held).is_ok_and(|file| {
                    file.holds_content_of(baseline) && (*is_saved || file.holds_grids_of(baseline))
                })
            }
            Self::Library(known) => {
                libraries_changed(&[(path.to_path_buf(), Some(*known))]).is_empty()
            }
        }
    }
}

/// What a restore may replace of what its file holds.
#[derive(Debug)]
pub(crate) struct Replaceable {
    /// What the app knew the file to hold when the restore was asked; `None`
    /// when it has read nothing from it.
    pub(crate) known: Option<KnownContent>,
    /// The unreadable bytes the person was told of and restored over again.
    pub(crate) asked_over: Option<ContentHash>,
    /// The file is a library being read again, after a write of the app or of
    /// another program.
    pub(crate) is_read_again: bool,
}

/// A restore refused because its file could not be read, which the same one
/// asked again goes ahead with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnreadableRestore {
    pub(crate) path: PathBuf,
    pub(crate) sha: String,
    /// What the file held.
    pub(crate) held: ContentHash,
    /// The open document the person was ready to lose.
    pub(crate) edit_stamp: EditStamp,
}

impl UnreadableRestore {
    /// Whether the restore of `path` to `sha` now, with the open document at
    /// `edit_stamp`, is the same one.
    pub(crate) fn is_asked_again(&self, path: &Path, sha: &str, edit_stamp: EditStamp) -> bool {
        self.path == path && self.sha == sha && self.edit_stamp == edit_stamp
    }
}

impl Revision {
    /// Write `bytes` through the library's own writer if the file holds only
    /// what is `replaceable`; a file that is gone is written again.
    fn write_over(&self, replaceable: &Replaceable, bytes: &[u8]) -> Result<(), RestoreFailure> {
        let mut refusal = None;
        rewrite_unmounted(&self.full_path, &mut |held| {
            refusal = held.and_then(|held| self.refusal(replaceable, held));
            Ok(refusal.is_none().then(|| bytes.to_vec()))
        })
        .map_err(|e| self.not_restored(e))?;
        refusal.map_or(Ok(()), Err)
    }

    /// Why `held`, what the file holds now, must not be replaced.
    fn refusal(&self, replaceable: &Replaceable, held: &[u8]) -> Option<RestoreFailure> {
        let hash = ContentHash::of(held);
        let known = replaceable.known.as_ref();
        if replaceable.asked_over == Some(hash)
            || known.is_some_and(|known| known.is_held_by(held, &self.full_path))
        {
            return None;
        }
        if let Err(failure) = self.document_in(held) {
            let why = failure.reason();
            return Some(RestoreFailure::Unreadable { held: hash, why });
        }
        if replaceable.is_read_again {
            return Some(RestoreFailure::NotRestored(format!(
                "{} is being read again, so it was not restored. Try again in a moment.",
                self.rel_path.display()
            )));
        }
        if known.is_some() {
            return Some(RestoreFailure::DiskChanged(DiskDrift::Changed));
        }
        Some(self.not_restored(
            "what the file holds now was not read, so a change in it could be lost; \
             the file was left as it is",
        ))
    }

    /// The document `bytes` hold, as the file reads back.
    fn document_in(&self, bytes: &[u8]) -> Result<RestoreJobDocument, RestoreFailure> {
        let text = std::str::from_utf8(bytes).map_err(unreadable)?;
        parse_text(self.kind, text, &self.full_path)
    }

    pub(crate) fn not_restored(&self, why: impl std::fmt::Display) -> RestoreFailure {
        RestoreFailure::NotRestored(format!(
            "Could not restore {} to {}: {why}",
            self.rel_path.display(),
            self.sha
        ))
    }

    /// The version's `bytes` and the document they hold; reads and writes no
    /// file.
    pub(crate) fn parsed(&self, bytes: Vec<u8>) -> Result<RestoredFile, RestoreFailure> {
        let document = self.document_in(&bytes).map_err(|failure| {
            let why = failure.reason();
            self.not_restored(format!("that version {why}; the file was left as it is"))
        })?;
        Ok(RestoredFile {
            document,
            bytes: std::sync::Arc::new(bytes),
        })
    }
}

/// Everything the worker needs, as owned data: a restore whose file the
/// library's own writer writes.
pub struct RestoreJob {
    pub revision: Revision,
    /// Where the picked version is read.
    pub(crate) version: VersionSource,
    pub(crate) replaceable: Replaceable,
    /// The admitted write, counted as saving until the job ends.
    pub claim: SaveClaim,
}

impl RestoreJob {
    pub fn run(self) -> Result<Box<RestoredFile>, RestoreFailure> {
        let Self {
            revision,
            version,
            replaceable,
            claim,
        } = self;
        let picked = (version.read(claim.stamp(), &revision.sha))
            .map_err(|why| revision.not_restored(why))?;
        let restored = revision.parsed(picked)?;
        claim.hold(|| revision.write_over(&replaceable, &restored.bytes))?;
        Ok(Box::new(restored))
    }
}

fn unreadable(e: impl std::fmt::Display) -> RestoreFailure {
    RestoreFailure::NotReloaded {
        why: format!("could not be read: {e}"),
        unreadable: true,
    }
}

fn unparsable(e: impl std::fmt::Display) -> RestoreFailure {
    RestoreFailure::NotReloaded {
        why: format!("could not be parsed: {e}"),
        unreadable: false,
    }
}

fn empty(what: &str) -> RestoreFailure {
    RestoreFailure::NotReloaded {
        why: format!("contains zero {what}"),
        unreadable: false,
    }
}

/// The document in the file at `path`, as a reload reads it back, for the
/// tests that reload without a worker.
#[cfg(test)]
pub(crate) fn read_back(kind: ReadAs, path: &Path) -> Result<RestoreJobDocument, RestoreFailure> {
    if matches!(kind, ReadAs::Library) {
        return Ok(RestoreJobDocument::Library);
    }
    let text = std::fs::read_to_string(path).map_err(unreadable)?;
    parse_text(kind, &text, path)
}

/// The document `text` holds, as the file at `path`. A library's tab reads
/// its file itself: here it is only known to parse.
fn parse_text(kind: ReadAs, text: &str, path: &Path) -> Result<RestoreJobDocument, RestoreFailure> {
    let ReadAs::File(reader) = kind else {
        signex_library::LibraryFile::parse_as_opened(text).map_err(unparsable)?;
        return Ok(RestoreJobDocument::Library);
    };
    read_document(reader, text.as_bytes(), path).map_err(|refusal| match refusal {
        ReadRefusal::NotText(e) => unreadable(e),
        ReadRefusal::Malformed(e) => unparsable(e),
        ReadRefusal::Empty(what) => empty(what),
    })
}

/// The document in the `bytes` read from the file at `path`, a sheet given
/// its bodies from its project file. Blocking. A restore and a Reload both
/// read through here, and each words a refusal itself.
pub(crate) fn read_document(
    reader: &dyn FileReader,
    bytes: &[u8],
    path: &Path,
) -> Result<RestoreJobDocument, ReadRefusal> {
    let mut document = reader.read(bytes)?;
    if let RestoreJobDocument::Schematic(sheet) = &mut document {
        crate::app::project_bodies::hydrate_from_disk(sheet, path);
    }
    Ok(document)
}
