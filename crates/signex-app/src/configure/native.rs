//! The native ports of the desktop and the CLI: the one configurator file
//! that names the native adapter crate (`scripts/io-census/adapter-users.txt`).
//! Every port shares one set of held roots, so a document or an output is
//! written only under a root the root store bound.

use std::sync::Arc;

use signex_io::{BindEpoch, Failure, StoreKey};
use signex_io_native::{
    Bin as _, NativeArtifactSink, NativeDocumentStore, NativeJournalReader, NativeJournalSink,
    NativeRoots, NativeVersionHistory, OsBin, ScopedFs,
};

use super::PortSet;
use crate::io_ports::BinRefusal;

/// The native document store, artifact sink, journal sink, journal reader,
/// version history and root store over one set of held roots.
pub fn native_ports() -> PortSet {
    ports_over(Arc::new(ScopedFs::default()))
}

/// The folder of the project `named` on a command line, resolved by the
/// native adapter before it is bound: the folder itself, or the folder a
/// project file is named in; a path that does not exist is an error.
///
/// # Errors
///
/// The path, or the folder it is named in, does not resolve.
pub(crate) fn named_project_folder(named: &std::path::Path) -> Result<std::path::PathBuf, String> {
    signex_io_native::named_project_folder(named)
}

/// Move `path` to the platform's Recycle Bin or Trash (#2652), never a
/// permanent delete. For the deletes `DocumentStore::remove_entry` does not
/// serve yet.
pub(crate) fn move_to_bin(path: &std::path::Path) -> Result<(), BinRefusal> {
    OsBin.move_to_bin(path).map_err(|failure| match failure {
        Failure::NoBin => BinRefusal::NoBin,
        Failure::Io(reason) => BinRefusal::Failed(reason),
        other => BinRefusal::Failed(format!("{other:?}")),
    })
}

/// [`native_ports`] holding the one folder `root`, bound here before the
/// core starts (ADR-0006 N12: confine roots are configurator input), and
/// the epoch of that bind. For a standalone read of a journal in it; no
/// later bind is made through these ports by that read.
///
/// # Errors
///
/// The store's failure when the folder cannot be held.
pub(crate) fn native_ports_holding(root: StoreKey) -> Result<(PortSet, BindEpoch), Failure> {
    let held = Arc::new(ScopedFs::default());
    let epoch = held.bind(root).map_err(|refused| refused.failure)?;
    Ok((ports_over(held), epoch))
}

fn ports_over(held: Arc<ScopedFs>) -> PortSet {
    PortSet::default()
        .with_document_store(Box::new(
            NativeDocumentStore::new(Arc::clone(&held)).with_bin(Arc::new(OsBin)),
        ))
        .with_artifact_sink(Box::new(NativeArtifactSink::new(Arc::clone(&held))))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(NativeJournalReader::new(Arc::clone(&held))))
        .with_version_history(Box::new(NativeVersionHistory::new(Arc::clone(&held))))
        .with_store_roots(Box::new(NativeRoots::new(held)))
}
