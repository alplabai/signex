//! `NativePickedFiles`: the `PickedFileReader` port on the local file
//! system. The file's folder is opened for the one read and never joins the
//! held roots, as a picked file's write does it (`artifact_sink.rs`).

use signex_io::{EffectScope, Failure, PickedFileReader, ReadOutcome, Reply, StoreKey};
use signex_io_platform_fs::Root;

use crate::document_store::MAX_DOCUMENT_BYTES;
use crate::picked_folder::folder_failure;
use crate::scoped_fs::{failure_of, path_of};

/// The native reader of picked files. It holds nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativePickedFiles;

fn read_now(scope: &EffectScope, file: &StoreKey) -> ReadOutcome {
    if !scope.confine().read().contains(file) {
        return Err(Failure::RefusedReference);
    }
    let path = path_of(file).ok_or(Failure::UnsupportedKey)?;
    let folder = path.parent().ok_or(Failure::UnsupportedKey)?;
    let root = Root::open(folder).map_err(folder_failure)?;
    root.read(&path, MAX_DOCUMENT_BYTES).map_err(failure_of)
}

impl PickedFileReader for NativePickedFiles {
    fn read_picked(&self, scope: &EffectScope, file: StoreKey, reply: Reply<ReadOutcome>) {
        reply.send(read_now(scope, &file));
    }
}
