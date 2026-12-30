//! The port for publishing outputs (ADR-0006, port table: `ArtifactSink`).
//! Completion-style, like `DocumentStore`. The write side lands one output
//! file or makes its folder within the scope's write confine; the read side,
//! a probe, says where a place really lies and what is there, within the
//! read confine, so placement checks run before anything is written. An
//! Export Job's package is its first caller (IO grant series S3).

use crate::document_store::no_such_change;
use crate::{
    ClearOutputs, EffectScope, Failure, ListOutcome, Listed, NotCleared, OutputsCleared,
    PackageStep, PackageStop, PackageWrite, PackageWritten, Reply, StoreKey,
};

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

/// The one file a person picked, in a folder no root store bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedFileWrite {
    pub file: ArtifactWrite,
    /// Whether the file's missing folders are made for this write. Only a
    /// dialog whose own field names the file asks for it; without it a
    /// missing folder is `Failure::MissingParentDir`.
    pub makes_folder: bool,
}

/// One file landed by its path ([`ArtifactSink::write_file_by_path`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileByPathWrite {
    pub file: ArtifactWrite,
    /// Whether a link at the name is replaced, the file behind it kept: only
    /// for a file the person picked on a volume without stable identity
    /// (maintainer decision, 2026-12-23). Without it the link is
    /// `Failure::LinkAtName`.
    pub replaces_link: bool,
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

/// Why one file was not written by its path. Nothing at its name changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileNotWritten {
    /// A file is there and the write may not replace it.
    AlreadyThere,
    /// A folder, a device or a pipe is at the name.
    NotAFile,
    /// The folder the file goes in could not be made.
    FolderNotMade(Failure),
    Failed(Failure),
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

/// One file landed by its path, or why not.
pub type FileByPathOutcome = Result<(), FileNotWritten>;

/// A probe's placement, or why the place cannot be named.
pub type ProbeOutcome = Result<Placement, Failure>;

/// The listing of one granted folder ([`ArtifactSink::list_folder`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderListAsk {
    pub folder: StoreKey,
    /// The extension of the one file looked for in each folder above:
    /// the file named after that folder, `<its name>.<named_after>`
    /// (#4348). The store holds no rule about what such a file is.
    pub named_after: String,
}

/// What a granted folder holds, one level, and where the folder really lies:
/// its path with links and `..` resolved, in the host's plain spelling, so
/// the caller judges the folder the write reaches (#4344).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderListing {
    /// What `listed` holds.
    pub entries: Vec<Listed>,
    /// The folder as the write reaches it; for a folder that is not there,
    /// the resolved deepest part that is there with the plain names still to
    /// be made below it.
    pub resolved: StoreKey,
    /// The folder `entries` are of: `resolved`, or the deepest part of it
    /// that is there when the folder is not (#4348), where the write makes
    /// the folders still missing.
    pub listed: StoreKey,
    /// Each folder from `listed` up to the volume's root that holds a file
    /// (anything but a folder) named after it with the asked extension,
    /// nearest first, as the file system finds the name (#4348).
    pub named_after: Vec<StoreKey>,
    /// Whether the volume `listed` lies on ignores case, when the store
    /// could tell; names are compared under that volume's rule.
    pub ignores_case: Option<bool>,
}

/// A granted folder's listing, or why it could not be listed.
pub type FolderListOutcome = Result<FolderListing, Failure>;

/// Publishing outputs.
pub trait ArtifactSink: Send + Sync {
    /// Land `write.bytes` at `write.key`, within `scope`'s write confine.
    fn write(&self, scope: &EffectScope, write: ArtifactWrite, reply: Reply<ArtifactOutcome>);

    /// Land `write.file`, the one file `scope`'s write confine names itself:
    /// a file the person picked, whose folder no root store bound. The store
    /// reaches that folder for this one write, making it when it is missing
    /// and `write.makes_folder` says so, and keeps no hold on it. A key the
    /// confine does not name exactly is `Failure::RefusedReference`, and
    /// makes no folder.
    fn write_picked(
        &self,
        scope: &EffectScope,
        write: PickedFileWrite,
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

    /// Land one file by its path, its missing folders made: a command's
    /// outside every open project, or a picked file whose volume keeps no
    /// stable identity. A caller asks for it by name, as for
    /// [`Self::write_folder_by_path`]. `scope`'s write confine names the file
    /// or its folder; when it names a folder further up, the file must lie in
    /// that folder on the disk with links followed, else
    /// `Failure::RefusedReference`, as for every link at the name, and lands
    /// through that folder, held for the write. When the confine names the
    /// file or its folder, a link at the name is `Failure::LinkAtName` and
    /// kept, unless `write.replaces_link` says otherwise; one that leads to a
    /// folder or a device is `FileNotWritten::NotAFile` then. A sink that
    /// writes nothing this way says so.
    fn write_file_by_path(
        &self,
        _scope: &EffectScope,
        _write: FileByPathWrite,
        reply: Reply<FileByPathOutcome>,
    ) {
        reply.send(Err(FileNotWritten::Failed(no_such_change())));
    }

    /// List what `folder` holds, by its path and on no held folder: for the
    /// folders [`Self::write_folder_by_path`] and
    /// [`Self::write_picked_folder`] write in, which no root store bound. A
    /// folder under a bound root is listed by `DocumentStore::list`. The
    /// folder must be the one `scope`'s read confine names, or lie in it on
    /// the disk with links followed, else `Failure::RefusedReference`. A sink
    /// that lists nothing says so.
    fn list_folder_by_path(
        &self,
        _scope: &EffectScope,
        _folder: StoreKey,
        reply: Reply<ListOutcome>,
    ) {
        reply.send(Err(no_such_change()));
    }

    /// Write the package `write` in its folder, which must lie under the
    /// bound root `write.project`, within `scope`'s write confine. Every
    /// place is checked before anything is made: a link at a file's name is
    /// `Failure::LinkAtName`, a link on the way that leads out of the folder
    /// is refused, and no name the project keeps is written over. The files
    /// land in their order, the zip last, each through its folder's own
    /// handle. The earlier files `write.clear` lists are only looked for. A
    /// sink that writes no package says so.
    fn write_package(
        &self,
        _scope: &EffectScope,
        write: PackageWrite,
        reply: Reply<PackageWritten>,
    ) {
        let stop = PackageStop::Failed {
            step: PackageStep::Reach,
            at: write.folder.clone(),
            failure: no_such_change(),
        };
        reply.send(PackageWritten {
            stop: Some(stop),
            ..PackageWritten::nothing(write.folder)
        });
    }

    /// Delete the files of `clear` that are still the ones the package
    /// found: a link, a file with another identity or nothing at the name is
    /// passed over. The deleting stops at the first file that cannot go. A
    /// sink that deletes nothing says so.
    fn clear_outputs(
        &self,
        _scope: &EffectScope,
        clear: ClearOutputs,
        reply: Reply<OutputsCleared>,
    ) {
        let stop = clear.files.into_iter().next().map(|file| NotCleared {
            at: file.key,
            failure: no_such_change(),
        });
        reply.send(OutputsCleared {
            removed: Vec::new(),
            stop,
        });
    }

    /// Make the folder `folder` and every missing folder above it, within
    /// `scope`'s write confine.
    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ArtifactOutcome>);

    /// Where `key` really lies and what is there, within `scope`'s read
    /// confine. Reads nothing and changes nothing.
    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>);

    /// The names and kinds of what `ask.folder` holds, one level, no file
    /// read, and where it really lies: a folder the person picked or a
    /// command named, which no root store bound, reached as
    /// [`Self::write_folder_by_path`] reaches it (#4306, #4344). Above it,
    /// only whether each folder holds the one file named after it with
    /// `ask.named_after` as its extension (#4348). A folder that is not
    /// there is listed at its deepest part that is there, only when the
    /// folders still to be made below that part hold no `..`, and fails
    /// otherwise (past a missing folder a `..` could lead anywhere once the
    /// write makes it); one `scope` does not reach,
    /// `Failure::RefusedReference`. A store that lists nothing says so, and
    /// the export that asked is refused: a sink that writes picked folders
    /// must list them.
    fn list_folder(
        &self,
        _scope: &EffectScope,
        _ask: FolderListAsk,
        reply: Reply<FolderListOutcome>,
    ) {
        reply.send(Err(Failure::Io(
            "the store does not list folders".to_string(),
        )));
    }
}
