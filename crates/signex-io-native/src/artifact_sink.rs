//! `NativeArtifactSink`: the `ArtifactSink` port on the local file system,
//! through the shared [`ScopedFs`] (write-ledger.md, B7). A write lands by
//! temp file and rename into a folder that is there, a link at the name
//! refused, so an output never writes through a link into a design file; a
//! folder is made one name at a time beneath the held root; a probe says
//! where a place really lies below its root, links followed, and opens
//! nothing.

use std::path::Component;
use std::sync::Arc;

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, EffectScope, Failure, PlaceKind, Placement,
    ProbeOutcome, Reply, StoreKey,
};
use signex_io_platform_fs::{ConfineError, Landing, Links};

use crate::ScopedFs;
use crate::scoped_fs::failure_of;

/// The native artifact sink: outputs under the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeArtifactSink {
    fs: Arc<ScopedFs>,
}

impl NativeArtifactSink {
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self { fs }
    }

    fn write_now(&self, scope: &EffectScope, write: &ArtifactWrite) -> ArtifactOutcome {
        let scoped = self.fs.for_write(scope, &write.key).map_err(unbound)?;
        match scoped
            .root()
            .write(scoped.path(), &write.bytes, Landing::Replace, Links::Refuse)
        {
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

    fn make_folder_now(&self, scope: &EffectScope, folder: &StoreKey) -> ArtifactOutcome {
        let scoped = self.fs.for_write(scope, folder).map_err(unbound)?;
        scoped
            .root()
            .create_folders(scoped.path())
            .map_err(artifact_failure)
    }

    fn probe_now(&self, scope: &EffectScope, key: &StoreKey) -> ProbeOutcome {
        let scoped = self.fs.for_read(scope, key).map_err(unbound)?;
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

/// Picking the held root: a key under no root the scope reaches that is
/// bound is said as unbound, apart from a reference a bound root refuses.
fn unbound(failure: Failure) -> Failure {
    match failure {
        Failure::RefusedReference => Failure::NotBound,
        other => other,
    }
}

/// An output's failure: a link at the name is said as such, not as a
/// reference out of the confine.
fn artifact_failure(error: ConfineError) -> Failure {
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

    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ArtifactOutcome>) {
        reply.send(self.make_folder_now(scope, &folder));
    }

    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>) {
        reply.send(self.probe_now(scope, &key));
    }
}
