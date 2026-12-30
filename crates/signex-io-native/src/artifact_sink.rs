//! `NativeArtifactSink`: the `ArtifactSink` port on the local file system,
//! through the shared [`ScopedFs`] (write-ledger.md, B7). A write lands by
//! temp file and rename into a folder that is there, a link at the name
//! refused, so an output never writes through a link into a design file; a
//! folder is made one name at a time beneath the held root; a probe says
//! where a place really lies below its root, links followed, and opens
//! nothing. A file the person picked lands the same way in its own folder,
//! opened for that one write.

use std::path::{Component, Path};
use std::sync::Arc;

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, ClearOutputs, EffectScope, Failure,
    FileByPathOutcome, FileByPathWrite, FolderListAsk, FolderListOutcome, ListOutcome,
    OutputsCleared, PackageWrite, PackageWritten, PickedFileWrite, PickedFolderOutcome,
    PickedFolderWrite, PlaceKind, Placement, ProbeOutcome, Reply, StoreKey,
};
use signex_io_platform_fs::{ConfineError, Landing, Links, Root};

use crate::scoped_fs::{failure_of, path_of};
use crate::{Scoped, ScopedFs};
use crate::{file_by_path, folder_by_path, granted_listing, old_outputs, package, picked_folder};

/// Whether the volume of a folder ignores case: `None` when there is nothing
/// to tell it by, `Err` when it could not be asked.
pub type CaseProbe = fn(&Path) -> Result<Option<bool>, String>;

/// The native artifact sink: outputs under the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeArtifactSink {
    fs: Arc<ScopedFs>,
    /// What a granted folder's listing says of its volume's case rule; with
    /// none, the listing says nothing of it.
    case_probe: Option<CaseProbe>,
}

impl NativeArtifactSink {
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self {
            fs,
            case_probe: None,
        }
    }

    /// This sink, whose granted folder listings ask `probe` whether the
    /// listed folder's volume ignores case (#4348). The probe is to judge
    /// that folder's own entries alone, so the listing reads nothing above
    /// it; a probe that fails fails the listing.
    #[must_use]
    pub fn with_case_probe(mut self, probe: CaseProbe) -> Self {
        self.case_probe = Some(probe);
        self
    }

    fn write_now(&self, scope: &EffectScope, write: &ArtifactWrite) -> ArtifactOutcome {
        let scoped = self.fs.for_write_or_unbound(scope, &write.key)?;
        land(scoped.root(), scoped.path(), write, Landing::Replace)
    }

    fn make_folder_now(&self, scope: &EffectScope, folder: &StoreKey) -> ArtifactOutcome {
        let scoped = self.fs.for_write_or_unbound(scope, folder)?;
        scoped
            .root()
            .create_folders(scoped.path())
            .map_err(artifact_failure)
    }

    /// The bound root `scope` may write `key` under.
    pub(crate) fn scoped_for_write(
        &self,
        scope: &EffectScope,
        key: &StoreKey,
    ) -> Result<Scoped, Failure> {
        self.fs.for_write_or_unbound(scope, key)
    }

    pub(crate) fn probe_now(&self, scope: &EffectScope, key: &StoreKey) -> ProbeOutcome {
        let scoped = self.fs.for_read_or_unbound(scope, key)?;
        let probed = scoped.root().probe(scoped.path()).map_err(failure_of)?;
        let below = probed
            .below
            .components()
            .map(|part| match part {
                Component::Normal(name) => Ok(name.as_encoded_bytes().to_vec()),
                _ => Err(Failure::UnsupportedKey),
            })
            .collect::<Result<_, _>>()?;
        Ok(Placement {
            root: scoped.root_key().clone(),
            below,
            kind: kind_of(probed.kind),
            link: probed.link,
        })
    }
}

/// Write the one file `scope` names. Its folder is opened for this write
/// alone, made first when `write` says so, and never joins the held roots, so
/// no other effect reaches it.
fn write_picked_now(scope: &EffectScope, write: &PickedFileWrite) -> ArtifactOutcome {
    let PickedFileWrite { file, makes_folder } = write;
    if !scope.confine().write().contains(&file.key) {
        return Err(Failure::RefusedReference);
    }
    let path = path_of(&file.key).ok_or(Failure::UnsupportedKey)?;
    let folder = path.parent().ok_or(Failure::UnsupportedKey)?;
    let opened = if *makes_folder {
        picked_folder::open_or_make(folder)
    } else {
        Root::open(folder)
    };
    let root = opened.map_err(picked_folder::folder_failure)?;
    // The person may pick on a network volume that sets no modes.
    land(&root, &path, file, Landing::ReplaceWhereModesAreFixed)
}

#[cfg(test)]
thread_local! {
    /// How this thread's last write was asked to land.
    pub(crate) static LANDED_AS: std::cell::Cell<Option<Landing>> =
        const { std::cell::Cell::new(None) };
}

/// Land `write` at `path` beneath `root`, a link refused. A write that may
/// replace a file does it as `replacing` says.
pub(crate) fn land(
    root: &Root,
    path: &Path,
    write: &ArtifactWrite,
    replacing: Landing,
) -> ArtifactOutcome {
    let landing = if write.replace {
        replacing
    } else {
        Landing::New
    };
    #[cfg(test)]
    LANDED_AS.set(Some(landing));
    match root.write(path, &write.bytes, landing, Links::Refuse) {
        Ok(written) => {
            for note in &written.notes {
                tracing::warn!(key = %write.key, "after the output was written: {note}");
            }
            for warning in &written.warnings {
                tracing::warn!(key = %write.key, "{warning}");
            }
            Ok(())
        }
        Err(unwritten) => {
            for note in &unwritten.notes {
                tracing::warn!(key = %write.key, "cleanup after a refused write: {note}");
            }
            Err(artifact_failure(unwritten.cause))
        }
    }
}

/// An output's failure: a link at the name is said as such, not as a
/// reference out of the confine.
pub(crate) fn artifact_failure(error: ConfineError) -> Failure {
    match error {
        ConfineError::Link => Failure::LinkAtName,
        other => failure_of(other),
    }
}

fn kind_of(kind: signex_io_platform_fs::PlaceKind) -> PlaceKind {
    use signex_io_platform_fs::PlaceKind as Probed;
    match kind {
        Probed::Nothing => PlaceKind::Nothing,
        Probed::File => PlaceKind::File,
        Probed::Folder => PlaceKind::Folder,
        Probed::Other => PlaceKind::Other,
    }
}

impl ArtifactSink for NativeArtifactSink {
    fn write(&self, scope: &EffectScope, write: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        reply.send(self.write_now(scope, &write));
    }

    fn write_picked(
        &self,
        scope: &EffectScope,
        write: PickedFileWrite,
        reply: Reply<ArtifactOutcome>,
    ) {
        reply.send(write_picked_now(scope, &write));
    }

    fn write_picked_folder(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(picked_folder::write_now(scope, &write));
    }

    fn write_folder_by_path(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(folder_by_path::write_now(scope, &write));
    }

    fn write_file_by_path(
        &self,
        scope: &EffectScope,
        write: FileByPathWrite,
        reply: Reply<FileByPathOutcome>,
    ) {
        reply.send(file_by_path::write_now(scope, &write));
    }

    fn list_folder_by_path(
        &self,
        scope: &EffectScope,
        folder: StoreKey,
        reply: Reply<ListOutcome>,
    ) {
        reply.send(folder_by_path::list_now(scope, &folder));
    }

    fn write_package(
        &self,
        scope: &EffectScope,
        write: PackageWrite,
        reply: Reply<PackageWritten>,
    ) {
        reply.send(package::write_now(self, scope, write));
    }

    fn clear_outputs(
        &self,
        scope: &EffectScope,
        clear: ClearOutputs,
        reply: Reply<OutputsCleared>,
    ) {
        reply.send(old_outputs::clear_now(self, scope, clear));
    }

    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ArtifactOutcome>) {
        reply.send(self.make_folder_now(scope, &folder));
    }

    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>) {
        reply.send(self.probe_now(scope, &key));
    }

    fn list_folder(
        &self,
        scope: &EffectScope,
        ask: FolderListAsk,
        reply: Reply<FolderListOutcome>,
    ) {
        reply.send(granted_listing::list_now(scope, &ask, self.case_probe));
    }
}
