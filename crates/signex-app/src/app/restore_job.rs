//! The blocking half of a History restore (#859).
//!
//! `handle_history_restore_clicked` used to open the project repo, wait for
//! running saves, rewrite the file from the chosen revision and re-read it
//! inside `update`. All of that is now one job on a worker thread; it never
//! touches `Signex` state and hands the re-read document back as plain data
//! for the completion handler to install.

use std::path::{Path, PathBuf};

use signex_library::adapters::local_git_project::LocalGitProjectAdapter;
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;

use crate::persist::{DiskDrift, SaveBarrier, SaveClaim};

/// Fingerprint of a document's in-memory content when a restore started,
/// compared again when it finishes (see `restore_fingerprint`).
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
    /// The store did not answer: whether the file was restored is not known.
    Unanswered(String),
}

impl RestoreFailure {
    /// The reason in a sentence, after the file name.
    pub fn reason(&self) -> String {
        match self {
            Self::NotRestored(why) | Self::NotReloaded { why, .. } | Self::Unanswered(why) => {
                why.clone()
            }
            Self::DiskChanged(drift) => drift.describe().to_owned(),
        }
    }

    /// Whether the file on disk may hold the picked version now.
    pub(crate) fn may_have_written(&self) -> bool {
        match self {
            Self::NotRestored(_) | Self::DiskChanged(_) => false,
            Self::NotReloaded { .. } | Self::Unanswered(_) => true,
        }
    }
}

/// The version of a file a restore picks from its project's history.
#[derive(Debug, Clone)]
pub struct Revision {
    pub project_root: PathBuf,
    pub rel_path: PathBuf,
    pub full_path: PathBuf,
    pub sha: String,
    pub kind: RestoreKind,
}

impl Revision {
    fn repository(&self) -> Result<LocalGitProjectAdapter, RestoreFailure> {
        let adapter =
            signex_library::adapters::local_git_project::LocalGitProjectAdapter::open_or_init(
                self.project_root.clone(),
            )
            .map_err(|e| {
                RestoreFailure::NotRestored(format!(
                    "Could not open the version-control repository at {}: {e}",
                    self.project_root.display()
                ))
            })?;
        Ok(adapter)
    }

    /// Write the version back through the library's own writer; its bytes.
    fn write_back(&self, adapter: &LocalGitProjectAdapter) -> Result<Vec<u8>, RestoreFailure> {
        let bytes = adapter
            .restore_at_from_sha(&self.rel_path, &self.sha)
            .map_err(|e| self.not_restored(e))?;
        Ok(bytes)
    }

    /// The restored file as it holds the version now, whose bytes are `bytes`.
    fn reloaded(&self, bytes: Vec<u8>) -> Result<RestoredFile, RestoreFailure> {
        let document = read_back(self.kind, &self.full_path)?;
        Ok(RestoredFile {
            document,
            bytes: std::sync::Arc::new(bytes),
        })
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
        let document = std::str::from_utf8(&bytes)
            .map_err(unreadable)
            .and_then(|text| parse_text(self.kind, text, &self.full_path))
            .map_err(|failure| {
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
    pub saves: SaveBarrier,
    /// The admitted write, counted as saving until the job ends.
    pub claim: SaveClaim,
}

impl RestoreJob {
    pub fn run(self) -> Result<Box<RestoredFile>, RestoreFailure> {
        let Self {
            revision,
            saves,
            claim,
        } = self;
        let adapter = revision.repository()?;
        // A write still running for this file would land after the restore
        // and put the pre-restore content back on disk; let it finish first
        // (same bounded wait as Save All).
        saves.wait();
        let bytes = claim.hold(|| revision.write_back(&adapter))?;
        revision.reloaded(bytes).map(Box::new)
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

pub(crate) fn read_back(
    kind: RestoreKind,
    path: &Path,
) -> Result<RestoreJobDocument, RestoreFailure> {
    if kind == RestoreKind::Library {
        return Ok(RestoreJobDocument::Library);
    }
    let text = std::fs::read_to_string(path).map_err(unreadable)?;
    parse_text(kind, &text, path)
}

/// The document `text` holds, as the file at `path`.
fn parse_text(
    kind: RestoreKind,
    text: &str,
    path: &Path,
) -> Result<RestoreJobDocument, RestoreFailure> {
    match kind {
        RestoreKind::Schematic => {
            let mut parsed = signex_types::format::SnxSchematic::parse(text).map_err(unparsable)?;
            crate::app::project_bodies::hydrate_from_disk(&mut parsed.sheet, path);
            Ok(RestoreJobDocument::Schematic(Box::new(parsed.sheet)))
        }
        RestoreKind::Pcb => {
            let parsed = signex_types::format::SnxPcb::parse(text).map_err(unparsable)?;
            Ok(RestoreJobDocument::Pcb(Box::new(parsed.board)))
        }
        RestoreKind::Footprint | RestoreKind::Symbol => parse_primitive(kind, text.as_bytes()),
        RestoreKind::BlockDiagram => {
            let read =
                signex_types::block_diagram::parse_block_diagram(text).map_err(unparsable)?;
            Ok(RestoreJobDocument::BlockDiagram(Box::new(read)))
        }
        RestoreKind::Library => Ok(RestoreJobDocument::Library),
    }
}

/// A symbol or footprint file's `bytes`, parsed as a restore or a
/// disk-conflict Reload (#3197) installs them. `kind` is `Symbol` or
/// `Footprint`; any other kind is refused.
pub(crate) fn parse_primitive(
    kind: RestoreKind,
    bytes: &[u8],
) -> Result<RestoreJobDocument, RestoreFailure> {
    match kind {
        RestoreKind::Footprint => {
            let text = std::str::from_utf8(bytes).map_err(unreadable)?;
            let file = signex_library::FootprintFile::from_toml_str(text).map_err(unparsable)?;
            if file.footprints.is_empty() {
                return Err(empty("footprints"));
            }
            Ok(RestoreJobDocument::Footprint(Box::new(file)))
        }
        RestoreKind::Symbol => {
            let file = signex_library::SymbolFile::from_bytes(bytes).map_err(unparsable)?;
            if file.symbols.is_empty() {
                return Err(empty("symbols"));
            }
            Ok(RestoreJobDocument::Symbol(Box::new(file)))
        }
        _ => Err(unparsable(format!("{kind:?} is not a symbol or footprint"))),
    }
}
