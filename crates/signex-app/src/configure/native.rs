//! The native ports of the desktop and the CLI: the one configurator file
//! that names the native adapter crate (`scripts/io-census/adapter-users.txt`).
//! Every port shares one set of held roots, so a document or an output is
//! written only under a root the root store bound.

use std::sync::Arc;

use signex_io_native::{
    NativeArtifactSink, NativeDocumentStore, NativeJournalReader, NativeJournalSink, NativeRoots,
    ScopedFs,
};

use super::PortSet;

/// The native document store, artifact sink, journal sink, journal reader
/// and root store over one set of held roots.
pub fn native_ports() -> PortSet {
    let held = Arc::new(ScopedFs::default());
    PortSet::default()
        .with_document_store(Box::new(NativeDocumentStore::new(Arc::clone(&held))))
        .with_artifact_sink(Box::new(NativeArtifactSink::new(Arc::clone(&held))))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(NativeJournalReader::new(Arc::clone(&held))))
        .with_store_roots(Box::new(NativeRoots::new(held)))
}
