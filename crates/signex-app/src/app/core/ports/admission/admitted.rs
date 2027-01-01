//! `Admitted`: what admission stamps for one admitted command (ADR-0006 N12,
//! "Admission stamps an `EffectScope`… `perform` passes it to every port
//! call"). Only admission makes one: its fields are private to this module
//! and its constructors to `admission`, so neither a job, a shell nor a
//! binary built on this crate can mint a scope or a capability of its own.
//! It carries exactly one command's stamped scope, the capability of its
//! row, what it was stamped for and the keys its effects may touch, nothing
//! more, so it is no standing authority. It is not `Clone`: whoever holds
//! the stamp holds the only one (round 13 of the IO grant series).

use std::collections::BTreeSet;

use signex_commands::capability::Capability;
use signex_io::{EffectScope, JournalKind, JournalRead, PersonalItem, PersonalKind, StoreKey};

/// What a stamp was made for. A root's lifecycle (bind, release, rebind)
/// is stamped only by a person's grant (`Admission::admit_bind` and its
/// siblings), never by a command's admission, so no command stamp, an
/// agent's included, can release or move a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// An admitted command's effects.
    Command,
    /// A store root's bind, release or rebind.
    RootLifecycle,
    /// One line appended to one of a project's journals: the stamp
    /// `Admission::admit_journal` alone makes, which no command row gives
    /// and which issues no other effect (round 13 of the IO grant series).
    JournalAppend,
    /// A read of one journal of one project: the stamp
    /// `Admission::admit_journal_read` alone makes, which no command row
    /// gives and which issues no other effect (IO grant series S5a).
    JournalRead,
    /// The write of the one file a person picked in a save dialog: the
    /// stamp `Admission::admit_picked_file` alone makes, which no command
    /// row gives and which issues that write, held or by path, and no other
    /// effect.
    PickedFile,
    /// The read of the one file a person picked: the stamp
    /// `Admission::admit_picked_read` alone makes, for the person in the
    /// window only, which no command row gives and which issues no other
    /// effect.
    PickedRead,
    /// The files of one export into the folder a person picked: the stamp
    /// `Admission::admit_picked_folder` alone makes, which no command row
    /// gives and which issues that write, held or by path, and no other
    /// effect.
    PickedFolder,
    /// The files of one command's export into a folder outside every open
    /// project: the stamp `Admission::admit_command_folder` alone makes,
    /// which issues the writes by path, of one file or of several, and no
    /// other effect.
    CommandFolder,
    /// The listing of the one folder an export goes into: the stamp
    /// `Admission::admit_picked_folder_listing` and
    /// `Admission::admit_command_folder_listing` alone make, for whoever may
    /// make that export, which issues the folder's listing by path and no
    /// other effect.
    FolderListing,
    /// One delete in one project: the stamp `Admission::admit_delete` alone
    /// makes, for the person in the window only, which no command row gives
    /// and which issues a removal and no other effect.
    Delete,
    /// The files of earlier runs one Export Job clears from its folder: the
    /// stamp `ClearGrant::for_files` alone makes, for whoever asked for that
    /// run, which issues the deletion of exactly those files and no other
    /// effect.
    ClearOutputs,
    /// One commit in one project's history: the stamp
    /// `Admission::admit_version_record` alone makes, which no command row
    /// gives and which issues the commit, the read of when its document was
    /// last committed, and no other effect.
    VersionRecord,
    /// A look at one document's history: the stamp
    /// `Admission::admit_history_view` alone makes, for the person in the
    /// window only, which no command row gives and which issues the history
    /// questions about that document and no other effect.
    HistoryView,
    /// One git write a person starts in one repository: the stamp
    /// `Admission::admit_repository_write` alone makes, for the person in
    /// the window only, which no command row gives and which issues the
    /// repository's changes, the branch switch, what a switch reads first,
    /// and no other effect.
    RepositoryWrite,
    /// The person's own record of one kind for one project, kept outside
    /// it: the stamp `Admission::admit_result_record_read` and
    /// `Admission::admit_result_record_save` alone make, which no command
    /// row gives and which issues that record's read and, for a save, its
    /// write, and no other effect.
    PersonalRecord,
    /// The recovery copies of the documents one job names, or of the whole
    /// store at the start: the stamp `Admission::admit_recovery_check`,
    /// `Admission::admit_recovery_copies` and
    /// `Admission::admit_recovery_store` alone make, which no command row
    /// gives and which issues recovery effects and no other effect.
    RecoveryCopy,
    /// One library outside every open project: the stamp
    /// `Admission::admit_library_read` and `Admission::admit_library_save`
    /// alone make, which issues that library's requests and, for a save, its
    /// price refresh, and no other effect.
    Library,
    /// The edit lock of a row an editor has open in one library: the stamp
    /// `Admission::admit_row_lock` alone makes, which issues the asks that
    /// take, keep and give up such a lock, and no other effect.
    RowLock,
    /// A key test or a sign-in with a distributor: the stamp
    /// `Admission::admit_distributor` alone makes, for a person only, which
    /// reaches no store and issues no other effect.
    Distributor,
    /// One converter run: the stamp `Admission::admit_converter` alone
    /// makes, for a person only, which issues that run and no other effect.
    Converter,
    /// A change to the person's stored credentials: the stamp
    /// `Admission::admit_credentials` alone makes, for a person only, which
    /// reaches no store and issues no other effect.
    Credentials,
}

/// The keys an admitted command's effects may touch: its operation's own
/// target, never the whole confine its scope reaches. The count of effects
/// is not bounded; their keys are. The target is checked on the key text
/// only; the store checks the confine on disk (links, junctions) when the
/// effect runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EffectTarget {
    /// The one key of the operation, such as the document a read opens.
    Exact(StoreKey),
    /// Any key under one folder, such as a package run's outputs.
    Under(StoreKey),
    /// Any key under `folder`, and the one key `file` beside it, such as a
    /// run's outputs and its zip. Nothing under `file` is held.
    UnderAnd { folder: StoreKey, file: StoreKey },
}

impl EffectTarget {
    /// Whether `key` lies within this target.
    pub(crate) fn holds(&self, key: &StoreKey) -> bool {
        match self {
            Self::Exact(exact) => key == exact,
            Self::Under(folder) => key.starts_with(folder),
            Self::UnderAnd { folder, file } => key.starts_with(folder) || key == file,
        }
    }
}

/// What the stamp grants: a command's effects on its target, a root's
/// lifecycle on the roots its scope names, a journal line in the project
/// at one root, a read of one journal of one project, the write or the read
/// of one picked file, one export's files under one folder, picked or named by a
/// command, the listing of that one folder, one delete or one commit of files
/// below a project's root, the deletion of the named files one run clears, a
/// look at one document's history, a write to one repository, the person's own
/// record of one kind for one project, the recovery copies of the named
/// documents, one library, the row locks of one library, one converter's
/// output folder, or the person's account with a distributor or the
/// credential vault.
#[derive(Debug, PartialEq, Eq)]
enum Grant {
    Command(EffectTarget),
    RootLifecycle,
    JournalAppend { project: StoreKey },
    JournalRead(JournalRead),
    PickedFile(StoreKey),
    PickedRead(StoreKey),
    PickedFolder(StoreKey),
    CommandFolder(StoreKey),
    FolderListing(StoreKey),
    Delete { project: StoreKey },
    ClearOutputs(BTreeSet<StoreKey>),
    VersionRecord { project: StoreKey },
    HistoryView(StoreKey),
    RepositoryWrite(StoreKey),
    PersonalRecord(PersonalItem),
    RecoveryCopy(BTreeSet<StoreKey>),
    Library(StoreKey),
    RowLock(StoreKey),
    Distributor,
    Converter(StoreKey),
    Credentials,
}

/// The scope, the row capability and the target admission stamped for one
/// command. `perform` takes the scope from here and `Effect::issue` checks
/// the capability, the purpose and every key the effect names, so an effect
/// runs only within what was admitted. A stamp cannot be copied
/// (`configure/mod.rs` pins it), so a job given one cannot keep a second.
#[derive(Debug, PartialEq, Eq)]
pub struct Admitted {
    scope: EffectScope,
    capability: Capability,
    grant: Grant,
}

impl Admitted {
    /// Admission's stamp of a command whose effects touch `target` only;
    /// nothing outside `admission` calls it.
    pub(super) fn stamp(scope: EffectScope, capability: Capability, target: EffectTarget) -> Self {
        Self {
            scope,
            capability,
            grant: Grant::Command(target),
        }
    }

    /// Admission's stamp of a person's root grant: it reads nothing and
    /// writes nothing, and only a root effect on a root its scope names
    /// issues under it.
    pub(super) fn stamp_root_lifecycle(scope: EffectScope) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            grant: Grant::RootLifecycle,
        }
    }

    /// Admission's stamp of one journal line in the project at `project`:
    /// an append to one of its three journals, and nothing else. Its
    /// capability is `Save`, so no row's read reaches past it either.
    pub(super) fn stamp_journal_append(scope: EffectScope, project: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::JournalAppend { project },
        }
    }

    /// Admission's stamp of a read of `read`'s journal: that read, and
    /// nothing else. Its capability is `Read`, so no write is within it
    /// either.
    pub(super) fn stamp_journal_read(scope: EffectScope, read: JournalRead) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            grant: Grant::JournalRead(read),
        }
    }

    /// Admission's stamp of the write of the picked `file`, and nothing
    /// else.
    pub(super) fn stamp_picked_file(scope: EffectScope, file: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Export,
            grant: Grant::PickedFile(file),
        }
    }

    /// Admission's stamp of the read of the picked `file`, and nothing else.
    pub(super) fn stamp_picked_read(scope: EffectScope, file: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            grant: Grant::PickedRead(file),
        }
    }

    /// Admission's stamp of one export's files under the picked `folder`,
    /// and nothing else.
    pub(super) fn stamp_picked_folder(scope: EffectScope, folder: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Export,
            grant: Grant::PickedFolder(folder),
        }
    }

    /// Admission's stamp of one command's files under `folder`, outside
    /// every open project, and nothing else.
    pub(super) fn stamp_command_folder(
        scope: EffectScope,
        capability: Capability,
        folder: StoreKey,
    ) -> Self {
        Self {
            scope,
            capability,
            grant: Grant::CommandFolder(folder),
        }
    }

    /// Admission's stamp of the listing of the one `folder` an export goes
    /// into, and nothing else.
    pub(super) fn stamp_folder_listing(scope: EffectScope, folder: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            grant: Grant::FolderListing(folder),
        }
    }

    /// Admission's stamp of one delete below the root of the project at
    /// `project`, and nothing else.
    pub(super) fn stamp_delete(scope: EffectScope, project: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Delete,
            grant: Grant::Delete { project },
        }
    }

    /// Admission's stamp of the deletion of `files`, which one run clears,
    /// and nothing else.
    pub(super) fn stamp_clear_outputs(scope: EffectScope, files: BTreeSet<StoreKey>) -> Self {
        Self {
            scope,
            capability: Capability::Delete,
            grant: Grant::ClearOutputs(files),
        }
    }

    /// Admission's stamp of one commit of files below the root of the
    /// project at `project`, and nothing else.
    pub(super) fn stamp_version_record(scope: EffectScope, project: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::VersionRecord { project },
        }
    }

    /// Admission's stamp of a look at the history of `document`, and nothing
    /// else.
    pub(super) fn stamp_history_view(scope: EffectScope, document: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            grant: Grant::HistoryView(document),
        }
    }

    /// Admission's stamp of a write to the repository at `folder`, and
    /// nothing else.
    pub(super) fn stamp_repository_write(scope: EffectScope, folder: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::RepositoryWrite(folder),
        }
    }

    /// Admission's stamp of the read of the personal record `at`, and
    /// nothing else.
    pub(super) fn stamp_personal_read(scope: EffectScope, at: PersonalItem) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            grant: Grant::PersonalRecord(at),
        }
    }

    /// Admission's stamp of the read and the write of the personal record
    /// `at`, and nothing else.
    pub(super) fn stamp_personal_save(scope: EffectScope, at: PersonalItem) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::PersonalRecord(at),
        }
    }

    /// Admission's stamp of the recovery copies of `documents`, and nothing
    /// else.
    pub(super) fn stamp_recovery_copy(scope: EffectScope, documents: BTreeSet<StoreKey>) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::RecoveryCopy(documents),
        }
    }

    /// Admission's stamp of the reads of `library`, and nothing else.
    pub(super) fn stamp_library_read(scope: EffectScope, library: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Read,
            grant: Grant::Library(library),
        }
    }

    /// Admission's stamp of the reads and the writes of `library`, and
    /// nothing else.
    pub(super) fn stamp_library_save(scope: EffectScope, library: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::Library(library),
        }
    }

    /// Admission's stamp of the edit locks of `library`'s rows, and nothing
    /// else. Its capability is `Save`, which the asks need; its grant keeps
    /// every write of the library out.
    pub(super) fn stamp_row_lock(scope: EffectScope, library: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::RowLock(library),
        }
    }

    /// Admission's stamp of the person's account with the distributors, and
    /// nothing else.
    pub(super) fn stamp_distributor(scope: EffectScope) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::Distributor,
        }
    }

    /// Admission's stamp of one converter run into `output`, and nothing
    /// else.
    pub(super) fn stamp_converter(scope: EffectScope, output: StoreKey) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::Converter(output),
        }
    }

    /// Admission's stamp of the person's credential changes, and nothing
    /// else.
    pub(super) fn stamp_credentials(scope: EffectScope) -> Self {
        Self {
            scope,
            capability: Capability::Save,
            grant: Grant::Credentials,
        }
    }

    /// The kind of personal record a stamp was made for; `None` for any
    /// other stamp, which the purpose check keeps from the record. The
    /// project is checked as a key ([`Self::holds`]).
    pub(crate) fn personal_kind(&self) -> Option<&PersonalKind> {
        if let Grant::PersonalRecord(at) = &self.grant {
            Some(&at.kind)
        } else {
            None
        }
    }

    /// The journal a read stamp was made for; `None` for any other stamp,
    /// which the purpose check keeps from reading a journal at all. The
    /// project is checked as a key ([`Self::holds`]).
    pub(crate) fn journal_read_kind(&self) -> Option<JournalKind> {
        match &self.grant {
            Grant::JournalRead(read) => Some(read.kind),
            Grant::Command(_)
            | Grant::RootLifecycle
            | Grant::JournalAppend { .. }
            | Grant::PickedFile(_)
            | Grant::PickedRead(_)
            | Grant::PickedFolder(_)
            | Grant::CommandFolder(_)
            | Grant::FolderListing(_)
            | Grant::Delete { .. }
            | Grant::ClearOutputs(_)
            | Grant::VersionRecord { .. }
            | Grant::HistoryView(_)
            | Grant::RepositoryWrite(_)
            | Grant::PersonalRecord(_)
            | Grant::RecoveryCopy(_)
            | Grant::Library(_)
            | Grant::RowLock(_)
            | Grant::Distributor
            | Grant::Converter(_)
            | Grant::Credentials => None,
        }
    }

    pub(crate) fn scope(&self) -> &EffectScope {
        &self.scope
    }

    /// The capability of the admitted command's row (ADR-0008 D7).
    pub(crate) fn capability(&self) -> Capability {
        self.capability
    }

    /// The folder a picked or command folder grant names; `None` for every
    /// other grant.
    pub(crate) fn granted_folder(&self) -> Option<&StoreKey> {
        match &self.grant {
            Grant::PickedFolder(folder) | Grant::CommandFolder(folder) => Some(folder),
            _ => None,
        }
    }

    pub(crate) fn purpose(&self) -> Purpose {
        match self.grant {
            Grant::Command(_) => Purpose::Command,
            Grant::RootLifecycle => Purpose::RootLifecycle,
            Grant::JournalAppend { .. } => Purpose::JournalAppend,
            Grant::JournalRead(_) => Purpose::JournalRead,
            Grant::PickedFile(_) => Purpose::PickedFile,
            Grant::PickedRead(_) => Purpose::PickedRead,
            Grant::PickedFolder(_) => Purpose::PickedFolder,
            Grant::CommandFolder(_) => Purpose::CommandFolder,
            Grant::FolderListing(_) => Purpose::FolderListing,
            Grant::Delete { .. } => Purpose::Delete,
            Grant::ClearOutputs(_) => Purpose::ClearOutputs,
            Grant::VersionRecord { .. } => Purpose::VersionRecord,
            Grant::HistoryView(_) => Purpose::HistoryView,
            Grant::RepositoryWrite(_) => Purpose::RepositoryWrite,
            Grant::PersonalRecord(_) => Purpose::PersonalRecord,
            Grant::RecoveryCopy(_) => Purpose::RecoveryCopy,
            Grant::Library(_) => Purpose::Library,
            Grant::RowLock(_) => Purpose::RowLock,
            Grant::Distributor => Purpose::Distributor,
            Grant::Converter(_) => Purpose::Converter,
            Grant::Credentials => Purpose::Credentials,
        }
    }

    /// Whether an effect under this stamp may touch `key`: a command's
    /// within its target, a root grant's only at a root its scope names, a
    /// journal stamp's (append or read) and a personal record's only at its
    /// project's root, a
    /// picked file's, a folder listing's, a history look's and a repository
    /// write's only at that file or folder, a picked folder's and a command
    /// folder's only under it, a clear's only at the files it names, a
    /// recovery job's only at the documents it names, a
    /// delete's and a commit's only below its project's root, never the root
    /// itself, a library's, a row lock's and a converter's only at the library
    /// or the output folder, an account's none.
    pub(crate) fn holds(&self, key: &StoreKey) -> bool {
        match &self.grant {
            Grant::PickedFile(own)
            | Grant::PickedRead(own)
            | Grant::FolderListing(own)
            | Grant::HistoryView(own)
            | Grant::RepositoryWrite(own)
            | Grant::Library(own)
            | Grant::RowLock(own)
            | Grant::Converter(own) => key == own,
            Grant::Distributor | Grant::Credentials => false,
            Grant::PickedFolder(folder) | Grant::CommandFolder(folder) => key.starts_with(folder),
            Grant::ClearOutputs(own) | Grant::RecoveryCopy(own) => own.contains(key),
            Grant::Command(target) => target.holds(key),
            Grant::RootLifecycle => self.scope.confine().read().contains(key),
            Grant::JournalAppend { project } => key == project,
            Grant::JournalRead(read) => key == &read.project,
            Grant::PersonalRecord(at) => key == &at.item,
            Grant::Delete { project } | Grant::VersionRecord { project } => {
                key != project && key.starts_with(project)
            }
        }
    }

    /// A command stamp for the effect tests, which test `perform` apart
    /// from admission.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub(crate) fn for_effect_tests(
        scope: EffectScope,
        capability: Capability,
        target: EffectTarget,
    ) -> Self {
        Self::stamp(scope, capability, target)
    }

    /// A journal read stamp over any `scope`, for the tests that show the
    /// read stays read-only whatever its scope reaches.
    #[cfg(test)]
    pub(crate) fn journal_read_for_tests(scope: EffectScope, read: JournalRead) -> Self {
        Self::stamp_journal_read(scope, read)
    }

    /// A root-lifecycle stamp for the effect tests.
    #[cfg(test)]
    pub(crate) fn root_lifecycle_for_tests(scope: EffectScope) -> Self {
        Self::stamp_root_lifecycle(scope)
    }
}
