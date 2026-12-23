//! The port for publishing outputs (ADR-0006, port table: `ArtifactSink`).
//! Completion-style, like `DocumentStore`. The write side lands one output
//! file or makes its folder within the scope's write confine; the read side,
//! a probe, says where a place really lies and what is there, within the
//! read confine, so placement checks run before anything is written. An
//! Export Job's package is its first caller (IO grant series S3).

use crate::{EffectScope, Failure, Reply, StoreKey};

/// One output file: its bytes replace what is at `key`, crash-safely. The
/// folder must be there; a link at the name is refused
/// (`Failure::LinkAtName`), so an output never writes through one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactWrite {
    pub key: StoreKey,
    pub bytes: Vec<u8>,
}

/// What a probed place holds, its links followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceKind {
    Nothing,
    File,
    Folder,
    /// A device, a pipe, a socket.
    Other,
}

/// Where a probed place really lies: the confine root it is under, its
/// names below that root with links followed (a missing tail as given), and
/// what is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub root: StoreKey,
    pub below: Vec<Vec<u8>>,
    pub kind: PlaceKind,
    /// A link sits at the place's own name; `kind` is what it leads to. An
    /// output write there is refused (`Failure::LinkAtName`).
    pub link: bool,
}

/// A write or a folder made, or why not.
pub type ArtifactOutcome = Result<(), Failure>;

/// A probe's placement, or why the place cannot be named.
pub type ProbeOutcome = Result<Placement, Failure>;

/// Publishing outputs.
pub trait ArtifactSink: Send + Sync {
    /// Land `write.bytes` at `write.key`, within `scope`'s write confine.
    fn write(&self, scope: &EffectScope, write: ArtifactWrite, reply: Reply<ArtifactOutcome>);

    /// Land `write.bytes` at `write.key`, the one file `scope`'s write
    /// confine names itself: a file the person picked, whose folder no root
    /// store bound. The store reaches that folder for this one write and
    /// keeps no hold on it. A key the confine does not name exactly is
    /// `Failure::RefusedReference`.
    fn write_picked(
        &self,
        scope: &EffectScope,
        write: ArtifactWrite,
        reply: Reply<ArtifactOutcome>,
    );

    /// Make the folder `folder` and every missing folder above it, within
    /// `scope`'s write confine.
    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ArtifactOutcome>);

    /// Where `key` really lies and what is there, within `scope`'s read
    /// confine. Reads nothing and changes nothing.
    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>);
}
