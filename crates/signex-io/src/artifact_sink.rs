//! The port for publishing outputs (ADR-0006, port table: `ArtifactSink`).
//! Completion-style, like `DocumentStore`. The write side lands one output
//! file or makes its folder within the scope's write confine; the read side,
//! a probe, says where a place really lies and what is there, within the
//! read confine, so placement checks run before anything is written. An
//! Export Job's package is its first caller (IO grant series S3).

use crate::{EffectScope, Failure, Listed, Reply, StoreKey};

/// One output file, landed crash-safely at `key`. The folder must be there;
/// a link at the name is refused (`Failure::LinkAtName`), so an output never
/// writes through one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactWrite {
    pub key: StoreKey,
    pub bytes: Vec<u8>,
    /// Whether a file at `key` is replaced. Without it the write lands only
    /// where nothing is, decided as the name is taken.
    pub replace: bool,
}

/// The files of one export into one folder no root store bound: one the
/// person picked, or one a command named outside every open project. Each key
/// lies below `folder`; the folder and the ones on a file's way are made when
/// they are missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedFolderWrite {
    pub folder: StoreKey,
    pub files: Vec<ArtifactWrite>,
}

/// Why an export into such a folder stopped at `at`, and how many of its
/// files had landed by then, in the order given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotLanded {
    pub at: StoreKey,
    pub failure: Failure,
    pub landed: usize,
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

/// Every file of an export into a picked folder landed, or where it stopped.
pub type PickedFolderOutcome = Result<(), NotLanded>;

/// A probe's placement, or why the place cannot be named.
pub type ProbeOutcome = Result<Placement, Failure>;

/// What a granted folder holds, one level, and where the folder really lies:
/// its path with links and `..` resolved, in the host's plain spelling, so
/// the caller judges the folder the write reaches (#4344).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderListing {
    pub entries: Vec<Listed>,
    pub resolved: StoreKey,
}

/// A granted folder's listing, or why it could not be listed.
pub type FolderListOutcome = Result<FolderListing, Failure>;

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

    /// Land the files of `write` in its folder, the one folder `scope`'s
    /// write confine names itself: a folder the person picked, which no root
    /// store bound. The store reaches it for this one export and keeps no
    /// hold on it. Every place is checked before the first file lands: a key
    /// outside the folder is `Failure::RefusedReference`, a link at a file's
    /// name or on its way below the folder `Failure::LinkAtName`.
    fn write_picked_folder(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    );

    /// Land the files of `write` by their paths, on no held folder: weaker
    /// than [`Self::write_picked_folder`], since a folder swapped between the
    /// check and the write is not noticed. A caller asks for it by name, for
    /// a command's folder outside every open project and for a picked folder
    /// whose volume keeps no stable identity; no other call of this port
    /// falls back to it. The folder must be the one `scope`'s write confine
    /// names, or lie in it on the disk with links followed, else
    /// `Failure::RefusedReference` at the folder. Every file's name, and every
    /// link at it or on its way below the folder, is checked before the first
    /// file lands. A folder where a file goes is not: the write stops there,
    /// and the files before it stay.
    fn write_folder_by_path(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    );

    /// Make the folder `folder` and every missing folder above it, within
    /// `scope`'s write confine.
    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ArtifactOutcome>);

    /// Where `key` really lies and what is there, within `scope`'s read
    /// confine. Reads nothing and changes nothing.
    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>);

    /// The names and kinds of what `folder` holds, one level, no file read,
    /// and where it really lies: a folder the person picked or a command
    /// named, which no root store bound, reached as
    /// [`Self::write_folder_by_path`] reaches it (#4306, #4344). A folder
    /// that is not there is `Failure::NotFound` only when the folders still
    /// to be made below its deepest part that is there hold no `..`, and
    /// fails otherwise (past a missing folder a `..` could lead anywhere
    /// once the write makes it); one `scope` does not reach,
    /// `Failure::RefusedReference`. A store that lists nothing says so, and
    /// the export that asked is refused: a sink that writes picked folders
    /// must list them.
    fn list_folder(
        &self,
        _scope: &EffectScope,
        _folder: StoreKey,
        reply: Reply<FolderListOutcome>,
    ) {
        reply.send(Err(Failure::Io(
            "the store does not list folders".to_string(),
        )));
    }
}
