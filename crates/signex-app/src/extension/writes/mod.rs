//! What an extension writes (#4043, #4045): engine commands submitted to an
//! open board as one undo step, and a symbol or footprint document opened
//! from content, replaced against a revision and saved through the normal
//! save path. Each ask is a `Message::Extension` the extension's `update`
//! returns; the host runs it under the permissions of the request's
//! [`Requester`] and answers with one reply message to the extension. See
//! `docs/EXTENSION_API.md`, "Writing documents".

mod board;
mod library;
mod probe;
mod save;
// A new part in one library write (#4126).
mod part;
pub use part::{LibraryPartAdded, NewPart, NewPartRequest, PartCommit, add_library_part};

use std::fmt;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::pcb::BoardCommand;
use signex_library::{FootprintFile, SymbolFile};
use signex_types::document_id::DocumentId;

use super::requester::{PermissionClass, Requester};
use super::{ExtensionId, ExtensionMsg};
use crate::app::{BoardEditError, Message, Signex};

/// The content of a library document, in the public format.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum LibraryContent {
    /// A `.snxsym` symbol file.
    Symbol(SymbolFile),
    /// A `.snxfpt` footprint file.
    Footprint(FootprintFile),
}

/// Engine commands for one open board, built from one revision of it.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardCommandsRequest {
    /// The board, by the id `DocumentReader` reads it by.
    pub document: DocumentId,
    /// The commands, applied in order as one undo step.
    pub commands: Vec<BoardCommand>,
    /// The undo step's label.
    pub label: String,
    /// The revision the commands were built from.
    pub expected_revision: u64,
}

/// Why a write was refused. Nothing changed.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum WriteRefused {
    /// The request was let in for less than this write needs: a command
    /// client's request, passed on by the extension.
    NotPermitted {
        /// The class the write needs.
        needed: PermissionClass,
        /// The class the request was let in for.
        admitted: PermissionClass,
    },
    /// The board refused the step, as the app's own board edits report it.
    Board(BoardEditError),
    /// Any other refusal. The text names the path it concerns.
    Refused(String),
}

impl fmt::Display for WriteRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPermitted { needed, admitted } => write!(
                f,
                "the request was let in for {} only; this needs {}",
                class_name(*admitted),
                class_name(*needed)
            ),
            Self::Board(error) => error.fmt(f),
            Self::Refused(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for WriteRefused {}

fn class_name(class: PermissionClass) -> &'static str {
    match class {
        PermissionClass::Read => "reading",
        PermissionClass::Edit => "editing",
        PermissionClass::DiskWrite => "writing to disk",
    }
}

/// The reply to [`submit_board_commands`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BoardCommandsApplied {
    /// The board the request named.
    pub document: DocumentId,
    /// The request's undo label.
    pub label: String,
    /// The board's new revision, or the refusal.
    pub result: Result<u64, WriteRefused>,
}

/// The reply to [`open_document_from_content`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DocumentOpened {
    /// The path the request named.
    pub path: PathBuf,
    /// The open document's revision, or the refusal.
    pub result: Result<u64, WriteRefused>,
}

/// The reply to [`replace_document_content`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DocumentContentReplaced {
    /// The path the request named.
    pub path: PathBuf,
    /// The document's new revision, or the refusal.
    pub result: Result<u64, WriteRefused>,
}

/// The reply to [`save_document`], sent when the write has finished.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DocumentSaved {
    /// The path the request named.
    pub path: PathBuf,
    /// The file is on disk, or why nothing was written.
    pub result: Result<(), WriteRefused>,
}

/// The message that submits `request` to its board: all its commands apply
/// as one undo step through the app's checked board path (document lease,
/// read-only state, revision), or none do. A command that replaces the
/// whole board is refused. The owner's `update` receives a
/// [`BoardCommandsApplied`].
pub fn submit_board_commands(owner: &ExtensionId, request: BoardCommandsRequest) -> Message {
    ask(owner, WriteAsk::Board(request))
}

/// The message that opens `content` as an unwritten editor tab at `path`,
/// with undo and a revision. Refused, naming the path, for a file that
/// exists, a path another open document holds and the stock library. The
/// owner's `update` receives a [`DocumentOpened`].
pub fn open_document_from_content(
    owner: &ExtensionId,
    path: PathBuf,
    content: LibraryContent,
) -> Message {
    ask(owner, WriteAsk::Open { path, content })
}

/// The message that replaces the content of the document at `path`, one
/// the extension opened, as one undo step. Refused when the document moved
/// past `expected_revision`, so the person's own edits are never
/// overwritten. The owner's `update` receives a
/// [`DocumentContentReplaced`].
pub fn replace_document_content(
    owner: &ExtensionId,
    path: PathBuf,
    content: LibraryContent,
    expected_revision: u64,
) -> Message {
    let ask_replace = WriteAsk::Replace {
        path,
        content,
        expected_revision,
    };
    ask(owner, ask_replace)
}

/// The message that saves the document at `path`, one the extension opened,
/// through the app's normal save path. The owner's `update` receives a
/// [`DocumentSaved`] once the write has finished; a refused save writes no
/// file.
pub fn save_document(owner: &ExtensionId, path: PathBuf) -> Message {
    ask(owner, WriteAsk::Save { path })
}

fn ask(owner: &ExtensionId, ask: WriteAsk) -> Message {
    Message::Extension(ExtensionMsg::new(owner.clone(), ask))
}

/// An ask, or a step of one the host runs later. Not public: an extension
/// makes asks only through the functions above, and never a step.
#[derive(Debug, Clone)]
pub(crate) enum WriteAsk {
    Board(BoardCommandsRequest),
    Open {
        path: PathBuf,
        content: LibraryContent,
    },
    Replace {
        path: PathBuf,
        content: LibraryContent,
        expected_revision: u64,
    },
    Save {
        path: PathBuf,
    },
    /// Whether something is at the path an open asked for.
    OpenChecked {
        path: PathBuf,
        content: LibraryContent,
        found: Result<bool, String>,
    },
    /// Whether something is at the path of a save of an unwritten document.
    SaveChecked {
        path: PathBuf,
        found: Result<bool, String>,
    },
    /// The save's write finished.
    SaveFinished {
        path: PathBuf,
        result: Result<(), WriteRefused>,
    },
}

/// Who an ask came from: the extension it answers and the requester whose
/// permissions it runs under.
#[derive(Debug, Clone)]
pub(super) struct Asker {
    pub(super) owner: ExtensionId,
    pub(super) requester: Requester,
}

impl Asker {
    /// `payload` as a message to the owner, carrying the requester.
    pub(super) fn message<T>(&self, payload: T) -> Message
    where
        T: std::any::Any + fmt::Debug + Send + Sync,
    {
        let message = ExtensionMsg::new(self.owner.clone(), payload);
        Message::Extension(message.with_requester(self.requester))
    }

    /// [`Self::message`] as a task.
    pub(super) fn reply<T>(&self, payload: T) -> Task<Message>
    where
        T: std::any::Any + fmt::Debug + Send + Sync,
    {
        Task::done(self.message(payload))
    }

    /// `Err` unless the requester may start a request of class `needed`.
    pub(super) fn permits(&self, needed: PermissionClass) -> Result<(), WriteRefused> {
        match self.requester {
            Requester::CommandClient { admitted } if !self.requester.allows(needed) => {
                Err(WriteRefused::NotPermitted { needed, admitted })
            }
            _ => Ok(()),
        }
    }
}

/// The documents extensions opened from content, by path.
#[derive(Debug, Default)]
pub(crate) struct OpenedDocuments {
    entries: Vec<Opened>,
}

#[derive(Debug)]
struct Opened {
    path: PathBuf,
    owner: ExtensionId,
    /// A save has written it.
    written: bool,
}

impl OpenedDocuments {
    /// `owner` opened an unwritten document at `path`.
    pub(super) fn opened(&mut self, path: &Path, owner: &ExtensionId) {
        self.entries.retain(|entry| entry.path != path);
        self.entries.push(Opened {
            path: path.to_path_buf(),
            owner: owner.clone(),
            written: false,
        });
    }

    /// Did `owner` open the document at `path`?
    pub(super) fn is_owner(&self, path: &Path, owner: &ExtensionId) -> bool {
        (self.entries.iter()).any(|entry| entry.path == path && entry.owner == *owner)
    }

    /// Has a save written the document at `path`?
    pub(super) fn is_written(&self, path: &Path) -> bool {
        (self.entries.iter()).any(|entry| entry.path == path && entry.written)
    }

    /// The last tab of the document at `path` closed: no extension owns
    /// what opens there later, the person's own file included.
    pub(crate) fn forget(&mut self, path: &Path) {
        self.entries.retain(|entry| entry.path != path);
    }

    /// A save wrote the document at `path`.
    pub(super) fn mark_written(&mut self, path: &Path) {
        for entry in self.entries.iter_mut().filter(|entry| entry.path == path) {
            entry.written = true;
        }
    }
}

impl Signex {
    /// Run the write `message` asks for, if it is one (#4043, #4045): the
    /// task that answers the extension, else `None` and the message goes to
    /// its extension as any other.
    pub(crate) fn run_extension_write(&mut self, message: &ExtensionMsg) -> Option<Task<Message>> {
        run_extension_write(self, message)
    }
}

fn run_extension_write(app: &mut Signex, message: &ExtensionMsg) -> Option<Task<Message>> {
    if let Some(task) = part::run(app, message) {
        return Some(task);
    }
    let ask = message.payload::<WriteAsk>()?.clone();
    let requester = super::requester::effective(message.requester(), app.extensions.agent_origin);
    let asker = Asker {
        owner: message.extension().clone(),
        requester,
    };
    Some(match ask {
        WriteAsk::Board(request) => board::submit(app, &asker, request),
        WriteAsk::Open { path, content } => library::open(app, &asker, path, content),
        WriteAsk::Replace {
            path,
            content,
            expected_revision,
        } => library::replace(app, &asker, path, content, expected_revision),
        WriteAsk::Save { path } => save::save(app, &asker, path),
        WriteAsk::OpenChecked {
            path,
            content,
            found,
        } => library::open_checked(app, &asker, path, content, found),
        WriteAsk::SaveChecked { path, found } => save::save_checked(app, &asker, path, found),
        WriteAsk::SaveFinished { path, result } => save::save_finished(app, &asker, path, result),
    })
}

#[cfg(test)]
mod board_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod part_tests;
#[cfg(test)]
mod requester_flow_tests;
#[cfg(test)]
mod save_tests;
#[cfg(test)]
pub(crate) mod test_writer;
