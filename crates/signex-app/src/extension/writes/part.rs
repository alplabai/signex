//! A new part an extension adds to a project library (#4126): a symbol
//! file, a footprint file and the row that binds both, written as one
//! library write through the library's write queue, under the
//! `library-write` capability. The adapter writes the three in one commit
//! and takes back what it wrote when any step fails, so a refused or failed
//! part leaves no file. See `docs/EXTENSION_API.md`, "Adding a part to a
//! library".

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use iced::Task;
use signex_commands::capability::Capability;
use signex_library::adapters::local_git::{NewPartFiles, part_primitives};
use signex_library::{
    CommitOutcome, ComponentClass, ComponentRow, FootprintFile, LibraryError, PrimitiveRef, RowId,
    SymbolFile,
};
use uuid::Uuid;

use super::{Asker, WriteRefused};
use crate::app::engine_ids::next_app_id;
use crate::app::{Message, Signex};
use crate::extension::{EditKind, ExtensionId, ExtensionMsg};
use crate::library::access::LibraryAccess;
use crate::library::commands::{NewComponentRow, RowStamp, build_stamped_row};
use crate::library::edit_row_modal::pn_conflict;
use crate::library::messages::LibraryMessage;
use crate::library::writes::{AfterRowCreated, WriteDone, WriteKind, write_task};

/// A new part for an open, writable project library.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPartRequest {
    /// The `.snxlib` file of the open library the part goes into.
    pub library: PathBuf,
    /// The table the row goes into; the library already has it.
    pub table: String,
    /// The part number of the new row; no row of the library may hold it.
    pub part_number: String,
    /// The row's component class; empty is `generic`.
    pub class: String,
    /// The row's one-line description; may be empty.
    pub description: String,
    /// The part's symbol: a `.snxsym` file holding exactly one symbol.
    pub symbol: SymbolFile,
    /// The part's footprint: a `.snxfpt` file holding exactly one footprint.
    pub footprint: FootprintFile,
}

/// What a landed part wrote.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct NewPart {
    /// The table the row went into.
    pub table: String,
    /// The new row.
    pub row: RowId,
    /// The new row's part number.
    pub part_number: String,
    /// The symbol file written.
    pub symbol_file: PathBuf,
    /// The footprint file written.
    pub footprint_file: PathBuf,
    /// The revision a later write of the row is checked against, when the
    /// library reports one.
    pub revision: Option<u64>,
    /// What the write's one commit did (#4193). The part has landed
    /// whatever it says.
    pub commit: PartCommit,
}

/// What the commit of a landed part did (#4193).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PartCommit {
    /// The part's files and row are in one commit.
    Committed,
    /// The part has landed but its commit failed: its files stay listed as
    /// uncommitted changes until a later commit takes them.
    NotCommitted {
        /// Why the commit failed.
        reason: String,
    },
    /// The library has no repository of its own (it may sit inside a
    /// project's), so the adapter commits nothing. Not a failure.
    NoVersionHistory,
}

impl From<CommitOutcome> for PartCommit {
    /// A new part always changes the library's tree, so nothing to commit
    /// means the library keeps no version history.
    fn from(outcome: CommitOutcome) -> Self {
        match outcome {
            CommitOutcome::Committed => Self::Committed,
            CommitOutcome::NotCommitted { reason } => Self::NotCommitted { reason },
            CommitOutcome::NothingToCommit => Self::NoVersionHistory,
        }
    }
}

/// The reply to [`add_library_part`], sent when the write has finished or
/// was refused.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LibraryPartAdded {
    /// The library the request named.
    pub library: PathBuf,
    /// The part number the request named, trimmed.
    pub part_number: String,
    /// The part, or why nothing was written.
    pub result: Result<NewPart, WriteRefused>,
}

/// The message that adds `request`'s part to its library as one write.
/// Refused, naming the reason, for a part number the library already holds,
/// the stock library, a read-only library and a request let in for less
/// than a library write. A refused or failed write leaves no file. The
/// owner's `update` receives a [`LibraryPartAdded`].
pub fn add_library_part(owner: &ExtensionId, request: NewPartRequest) -> Message {
    let ask = PartAsk(Box::new(request));
    Message::Extension(ExtensionMsg::new(owner.clone(), ask))
}

/// The ask [`add_library_part`] makes. Not public: an extension makes it
/// only through that function.
#[derive(Debug, Clone)]
pub(crate) struct PartAsk(Box<NewPartRequest>);

/// Run the part write `message` asks for, if it is one.
pub(super) fn run(app: &mut Signex, message: &ExtensionMsg) -> Option<Task<Message>> {
    let PartAsk(request) = message.payload::<PartAsk>()?;
    let request = (**request).clone();
    let requester =
        crate::extension::requester::effective(message.requester(), app.extensions.agent_origin);
    let asker = Asker {
        owner: message.extension().clone(),
        requester,
    };
    Some(add(app, &asker, request))
}

fn add(app: &mut Signex, asker: &Asker, request: NewPartRequest) -> Task<Message> {
    let library = request.library.clone();
    let part_number = request.part_number.trim().to_string();
    let started = check(app, asker, &request).and_then(|checked| {
        if let Some(line) = app.refuse_if_leased(&library, EditKind::Edit) {
            return Err(WriteRefused::Refused(line));
        }
        start(app, asker, request, checked)
    });
    started.unwrap_or_else(|refused| {
        asker.reply(LibraryPartAdded {
            library,
            part_number,
            result: Err(refused),
        })
    })
}

/// What the checks found, for the write.
struct Checked {
    /// The library's index in the open libraries.
    index: usize,
    library_id: Uuid,
    files: NewPartFiles,
    symbol: (Uuid, String),
    footprint: (Uuid, String),
}

/// Why `request` cannot start, every reason naming the library file.
fn check(app: &Signex, asker: &Asker, request: &NewPartRequest) -> Result<Checked, WriteRefused> {
    asker.permits(Capability::LibraryWrite.permission_class())?;
    let refused = |why: String| {
        let path = request.library.display();
        WriteRefused::Refused(format!("{path}: {why}"))
    };
    let state = &app.library;
    let index = (state.open_libraries.iter()).position(|lib| lib.root == request.library);
    let Some(index) = index else {
        return Err(refused("no open library has this file".into()));
    };
    let open = &state.open_libraries[index];
    if state.is_stock_mount(&open.root) {
        return Err(refused("the stock library takes no new parts".into()));
    }
    if state.is_read_only(&open.root) {
        return Err(refused(format!(
            "the library {} is read-only",
            open.display_name
        )));
    }
    let part = request.part_number.trim();
    if part.is_empty() {
        return Err(refused("the new part needs a part number".into()));
    }
    // A fresh id: no stored row is the one being checked.
    if let Some(table) = pn_conflict(open, part, RowId::from_uuid(next_app_id())) {
        return Err(refused(format!(
            "the part number {part} is already in table {table}"
        )));
    }
    let table = request.table.trim();
    if !open.tables.contains_key(table) {
        return Err(refused(format!("the library has no table {table}")));
    }
    let (symbol, footprint) = part_primitives(&request.symbol, &request.footprint)
        .map_err(|error| refused(error.to_string()))?;
    let Some(root_dir) = open.root_dir() else {
        return Err(refused("the library has no folder".into()));
    };
    Ok(Checked {
        index,
        library_id: open.library_id,
        files: NewPartFiles::in_library(root_dir, symbol.uuid, footprint.uuid),
        symbol: (symbol.uuid, symbol.version.clone()),
        footprint: (footprint.uuid, footprint.version.clone()),
    })
}

/// The draft row of `request`, binding both of its files.
fn part_row(
    app: &Signex,
    request: &NewPartRequest,
    checked: &Checked,
) -> Result<NewComponentRow, WriteRefused> {
    let failed = |reason: String| {
        let path = request.library.display();
        WriteRefused::Refused(format!("{path}: {reason}"))
    };
    let class = match request.class.trim() {
        "" => ComponentClass::generic(),
        class => ComponentClass::new(class),
    };
    let symbol_ref = PrimitiveRef::new(checked.library_id, checked.symbol.0);
    let footprint_ref = PrimitiveRef::new(checked.library_id, checked.footprint.0);
    let (table, part) = (request.table.trim(), request.part_number.trim());
    let stamp = RowStamp {
        row_id: RowId::from_uuid(next_app_id()),
        now: app.ui_state.io.clock.now().with_timezone(&chrono::Utc),
    };
    let mut built = build_stamped_row(
        &app.library,
        checked.index,
        table,
        part,
        class,
        Some(symbol_ref),
        Some(footprint_ref),
        stamp,
    )
    .map_err(|error| failed(error.to_string()))?;
    let row = &mut built.row;
    row.description.clone_from(&request.description);
    row.symbol_version.clone_from(&checked.symbol.1);
    row.footprint_version.clone_from(&checked.footprint.1);
    row.content_hash =
        signex_library::hash_row_content(row).map_err(|error| failed(error.to_string()))?;
    Ok(built)
}

/// Build the row that binds both files and queue the one write.
fn start(
    app: &mut Signex,
    asker: &Asker,
    request: NewPartRequest,
    checked: Checked,
) -> Result<Task<Message>, WriteRefused> {
    let built = part_row(app, &request, &checked)?;
    let asked_by = if asker.requester.is_person() {
        app.window_subject()
    } else {
        app.agent_subject()
    };
    let permit = (app.admit_library_write(&built.library_root, asked_by))
        .map_err(|error| WriteRefused::Refused(format!("{error:#}")))?;
    let row = built.row;
    let part = NewPart {
        table: built.table.clone(),
        row: built.row_id,
        part_number: row.internal_pn.as_str().to_string(),
        symbol_file: checked.files.symbol,
        footprint_file: checked.files.footprint,
        revision: None,
        // Set from what the write says, once it lands.
        commit: PartCommit::Committed,
    };
    let commit = CommitSlot::default();
    let kind = WriteKind::RowCreated {
        table: built.table.clone(),
        row_id: built.row_id,
        internal_pn: part.part_number.clone(),
        unbound: Vec::new(),
        then: AfterRowCreated::Stay,
    };
    let NewPartRequest {
        library,
        symbol,
        footprint,
        ..
    } = request;
    let part_write = PartWrite {
        table: built.table,
        row,
        row_id: built.row_id,
        symbol,
        footprint,
        message: built.commit_message,
        commit: CommitSlot::clone(&commit),
    };
    let write = write_task(
        &mut app.library,
        &built.library_root,
        permit,
        kind,
        move |library| part_write.write(library),
    );
    let reply = Reply {
        asker: asker.clone(),
        library,
        part,
        commit,
    };
    Ok(answered_when_written(write, reply))
}

/// Where the write leaves what its commit did, for the reply: the library
/// write queue answers a row write with its revision alone.
pub(super) type CommitSlot = Arc<Mutex<Option<CommitOutcome>>>;

/// The one library write of a new part, run on the write queue.
pub(super) struct PartWrite {
    pub(super) table: String,
    pub(super) row: ComponentRow,
    pub(super) row_id: RowId,
    pub(super) symbol: SymbolFile,
    pub(super) footprint: FootprintFile,
    pub(super) message: String,
    /// Takes what the commit did once the part has landed (#4193).
    pub(super) commit: CommitSlot,
}

impl PartWrite {
    /// Write the part, then read the revision the next edit of its row is
    /// checked against. Once the part has landed the write has succeeded:
    /// a failed read gives no revision, never a refusal, and a failed commit
    /// is told in the reply, never a refusal either.
    pub(super) fn write(self, library: &LibraryAccess) -> Result<Option<u64>, LibraryError> {
        let (table, row_id) = (self.table, self.row_id);
        let committed =
            library.insert_part(&table, self.row, self.symbol, self.footprint, &self.message)?;
        *self.commit.lock().unwrap_or_else(|e| e.into_inner()) = Some(committed);
        Ok(landed_revision(library.read_row(&table, row_id), &table))
    }
}

/// The revision of a row that has landed, from its read-back; `None`, with
/// a warning, when the read failed.
fn landed_revision(read: Result<ComponentRow, LibraryError>, table: &str) -> Option<u64> {
    match read {
        Ok(row) => row.server_revision,
        Err(error) => {
            tracing::warn!("the new part is in table {table}; its revision was not read: {error}");
            None
        }
    }
}

/// What the reply to a part write is made from.
struct Reply {
    asker: Asker,
    library: PathBuf,
    part: NewPart,
    commit: CommitSlot,
}

/// `task`, with the extension answered once the library write in it lands.
/// The write's own message still runs, for the caches and the re-read.
fn answered_when_written(task: Task<Message>, reply: Reply) -> Task<Message> {
    task.then(move |message| {
        let Message::Library(LibraryMessage::WriteFinished(done)) = &message else {
            return Task::done(message);
        };
        let committed = reply
            .commit
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let added = added(&reply.library, &reply.part, done, committed);
        let answer = reply.asker.message(added);
        Task::batch([Task::done(message), Task::done(answer)])
    })
}

/// The reply for the landed write `done`, whose commit did `committed`.
fn added(
    library: &Path,
    part: &NewPart,
    done: &WriteDone,
    committed: Option<CommitOutcome>,
) -> LibraryPartAdded {
    let result = match &done.outcome {
        Ok(revision) => Ok(NewPart {
            revision: *revision,
            commit: committed.map_or_else(unsaid_commit, PartCommit::from),
            ..part.clone()
        }),
        Err(failure) => Err(WriteRefused::Refused(format!(
            "{}: {}",
            library.display(),
            failure.reason
        ))),
    };
    LibraryPartAdded {
        library: library.to_path_buf(),
        part_number: part.part_number.clone(),
        result,
    }
}

/// A landed write that left no word of its commit: told as not committed,
/// never claimed as committed.
fn unsaid_commit() -> PartCommit {
    PartCommit::NotCommitted {
        reason: "the write did not say whether it was committed".into(),
    }
}
