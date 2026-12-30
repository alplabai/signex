//! Library mutations off the UI thread (#893): `update` snapshots the
//! inputs, [`write_task`] / [`row_edit_task`] run the adapter call on the
//! blocking pool, and the result returns as
//! [`LibraryMessage::WriteFinished`]. Design, ordering and the rebase rule:
//! `docs/architecture/library-writes.md`.

mod datasheet_pin;
pub mod gate;
mod lock;
#[cfg(test)]
pub(crate) mod lock_server_tests;
#[cfg(test)]
mod lock_tests;
mod part_version;
#[cfg(test)]
mod port_write_tests;
#[cfg(test)]
mod read_failure_tests;
mod sim_model;
#[cfg(test)]
pub(crate) mod test_support;

pub use gate::{IdleWaiter, LibraryWrites, OwnRevisions, Turn, WriteGate};
pub(crate) use lock::label as row_label;
pub use sim_model::{
    CascadedElsewhere, ModelDebt, ModelSave, ModelWrite, MovedRows, OtherLibrariesCascade,
};

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_library::{ComponentRow, LibraryError, PrimitiveKind, RowId, SimModel};
use uuid::Uuid;

#[cfg(test)]
use super::access::LibraryAsker;
use super::access::{CommitState, LibraryAccess};
use super::messages::LibraryMessage;
use super::state::{EditorAddress, LibraryState};
use crate::app::Message;
use crate::persist::SaveClaim;

/// How long quit waits for the writes still running.
pub const QUIT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// What the completion handler does once the write is over.
#[derive(Debug, Clone)]
pub enum WriteKind {
    /// Browser: a confirmed Delete Row.
    RowDeleted { table: String, row_id: RowId },
    /// A draft row appended to a table.
    RowCreated {
        table: String,
        row_id: RowId,
        internal_pn: String,
        /// "symbol" / "footprint" the new row has nothing bound for.
        unbound: Vec<String>,
        then: AfterRowCreated,
    },
    /// Browser: the Edit Component Details modal's Save.
    ModalRowSaved { address: EditorAddress },
    /// Browser: an inline cell edit.
    CellSaved {
        table: String,
        row_id: RowId,
        column: String,
        /// What was typed into the cell.
        typed: String,
        /// The row that was written.
        saved: Box<ComponentRow>,
    },
    /// A library row command's edit of a row (#2944).
    RowCommand {
        table: String,
        row_id: RowId,
        /// The row with the edit applied, as the command built it.
        saved: Box<ComponentRow>,
    },
    /// Browser: `+ Add Table`.
    TableCreated { name: String },
    /// Browser: rename a table.
    TableRenamed { old: String, new: String },
    /// Browser: delete an empty table.
    TableDeleted { name: String },
    /// A primitive bound to a row picked in the browser.
    BrowserRowBound {
        address: EditorAddress,
        kind: PrimitiveKind,
    },
    /// A primitive bound to the row of an open Component Preview.
    PreviewRowBound {
        address: EditorAddress,
        kind: PrimitiveKind,
    },
    /// A Component Preview's Save.
    PreviewRowSaved {
        address: EditorAddress,
        /// The editor's save generation, so a result for an editor closed
        /// and reopened meanwhile settles nothing.
        generation: u64,
        /// The Save All this save belongs to, whose settle step needs its
        /// outcome.
        batch: Option<u64>,
        saved: Box<PreviewRowSave>,
    },
}

/// What a created row does for the user afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterRowCreated {
    /// Select it in the browser tab that added it.
    SelectInBrowser,
    /// Open its Component Preview.
    OpenPreview,
    /// Only read the rows again: a command added it (#2944).
    Stay,
}

/// What a Component Preview's Save wrote, for settling the editor.
#[derive(Debug, Clone)]
pub struct PreviewRowSave {
    /// The row as written.
    pub row: ComponentRow,
    /// Hashes of the staged PDFs the row pins; spent once it is stored.
    pub saved_hashes: Vec<String>,
    /// The SPICE model written with the row, if it was edited.
    pub sim: Option<SimModel>,
    /// What the model's cascade into the other open libraries did (#3271);
    /// filled from the write's result when it lands.
    pub cascaded_elsewhere: CascadedElsewhere,
}

/// Why a write failed, in a form a message can carry.
#[derive(Debug, Clone)]
pub struct WriteFailure {
    pub reason: String,
    /// The row, or the SPICE model saved with it (#3259), changed since the
    /// caller read it: a reload is offered.
    pub row_changed: bool,
}

impl WriteFailure {
    pub fn of(error: &LibraryError) -> Self {
        let reason = match error {
            // Only a row save's SPICE model reaches a row write this way, and
            // its editor offers a reload, not the save-as the adapter text
            // suggests.
            LibraryError::PrimitiveChanged { subject, .. } => format!(
                "{subject} was changed in the library since this editor read it; reload to see it"
            ),
            LibraryError::Locked { holder, .. } => {
                format!("this row is being edited by {holder}")
            }
            other => other.to_string(),
        };
        Self {
            reason,
            row_changed: matches!(
                error,
                LibraryError::RowChanged { .. } | LibraryError::PrimitiveChanged { .. }
            ),
        }
    }

    fn other(reason: String) -> Self {
        Self {
            reason,
            row_changed: false,
        }
    }
}

/// Leave to write a library: `Signex::admit_library_write` checked it for
/// `asked_by`. For a library of an open project it holds the claim, which
/// keeps admission's stamp, counts the write as saving and gives its worker
/// the library's order slot; it is released when the write's completion was
/// handled.
#[derive(Debug, Clone)]
#[must_use = "the write is not counted once its permit is dropped"]
pub struct WritePermit {
    pub(crate) asked_by: Subject,
    pub(crate) claim: Option<SaveClaim>,
    /// The way to the open library, as `asked_by`; `None` when none is open
    /// there.
    pub(crate) library: Option<Arc<LibraryAccess>>,
}

#[cfg(test)]
impl WritePermit {
    /// The person's, of the library open at `root` of no open project.
    pub(crate) fn for_tests(state: &LibraryState, root: &Path) -> Self {
        let (admission, person) = crate::app::desktop_admission();
        let asked_by = Subject::person(person);
        let asker = LibraryAsker::new(&admission, &[], asked_by.clone());
        let library = state.access_to_write(root, &asker, None).map(Arc::new);
        Self {
            asked_by,
            claim: None,
            library,
        }
    }
}

/// The result of one library write: the new row revision, when the write
/// was a row save that reports one.
pub type WriteOutcome = Result<Option<u64>, WriteFailure>;

/// A finished write.
#[derive(Debug, Clone)]
pub struct WriteDone {
    pub library_path: PathBuf,
    pub kind: WriteKind,
    pub outcome: WriteOutcome,
    /// The row a row edit wrote, as stored (after any rebase), carrying the
    /// revision the write produced.
    pub row: Option<Box<ComponentRow>>,
    /// What the cascade of the SPICE model saved with a row did in the
    /// other open libraries (#3271).
    pub cascaded_elsewhere: CascadedElsewhere,
    /// What no commit of the libraries it wrote holds once it was over, also
    /// when it failed.
    pub commits: Vec<(Uuid, CommitState)>,
    /// Counts the write as saving until this completion was handled.
    pub claim: Option<SaveClaim>,
}

/// What a write hands back besides its outcome.
struct Written {
    revision: Option<u64>,
    row: Option<ComponentRow>,
}

/// Run `write` against the library at `root` on the blocking pool, after
/// every earlier write of that library, and report as
/// [`LibraryMessage::WriteFinished`]. `permit` is what
/// `Signex::admit_library_write` gave for it.
///
/// A library that is not mounted reports its failure at once.
pub fn write_task<F>(
    state: &mut LibraryState,
    root: &Path,
    permit: WritePermit,
    kind: WriteKind,
    write: F,
) -> Task<Message>
where
    F: FnOnce(&LibraryAccess) -> Result<Option<u64>, LibraryError> + Send + 'static,
{
    let run = move |library: &LibraryAccess, turn: &Turn, _: &mut CascadedElsewhere| {
        turn.hold(|| write(library)).map(|revision| Written {
            revision,
            row: None,
        })
    };
    spawn(state, root, permit, kind, None, run)
}

/// A change to one field group of a row, applied to whatever copy of the
/// row the write finds stored.
pub type RowPatch = Box<dyn FnOnce(&mut ComponentRow) + Send>;

/// Where a row edit starts from.
pub enum RowStart {
    /// The row as the user's copy has it, with the change applied: written
    /// as it is when nothing of this app's own wrote the row meanwhile.
    Full(Box<ComponentRow>),
    /// [`Self::Full`] for a Component Preview's Save: when the only write
    /// since the copy was read is a primitive-save cascade of this app, the
    /// copy keeps its edits and takes the cascade's pins and revision
    /// instead of being refused as stale (#1840). Any other change to the
    /// row is still refused by the adapter (#1072).
    FullOverCascade(Box<ComponentRow>),
    /// The stored row, with `patch` applied and the base revision the
    /// user's copy was read at.
    FromStored { base_revision: Option<u64> },
}

/// A row edit that survives this app's own earlier writes to the row.
pub struct RowEdit {
    pub table: String,
    pub row_id: RowId,
    pub start: RowStart,
    /// Just the change. When an earlier write of this app moved the row on
    /// since the user's copy was read, it is applied on top of the row that
    /// write produced. `None` for an edit that replaces the whole row.
    pub patch: Option<RowPatch>,
    /// Library-relative paths of pinned PDFs committed with the row.
    pub assets: Vec<String>,
    /// The SPICE model the row points at, written before the row (#3259),
    /// or the cascade its earlier save still owes (#3271).
    pub sim: Option<ModelSave>,
    pub message: &'static str,
}

/// [`write_task`] for a row edit; see [`RowEdit`]. Every row write of this
/// app goes through here, so the ledger of own revisions stays complete.
pub fn row_edit_task(
    state: &mut LibraryState,
    root: &Path,
    permit: WritePermit,
    kind: WriteKind,
    edit: RowEdit,
) -> Task<Message> {
    let model_library = edit.sim.as_ref().and_then(ModelSave::other_library);
    let run = move |adapter: &LibraryAccess,
                    turn: &Turn,
                    cascade: &mut CascadedElsewhere|
          -> Result<Written, LibraryError> {
        let own = turn.own_revisions();
        let RowEdit {
            table,
            row_id,
            start,
            patch,
            assets,
            sim,
            message,
        } = edit;
        // A row adding a pin to a PDF the library lacks writes nothing, not
        // even its model (#3262); the row as finally written is checked
        // again below, where its warnings are kept.
        if sim.is_some()
            && let RowStart::Full(row) | RowStart::FullOverCascade(row) = &start
        {
            let stored = adapter.read_row(&table, row_id).ok();
            datasheet_pin::refuse_missing_datasheet(adapter, stored.as_ref(), row)?;
        }
        // The model goes first, so the row never points at a model not stored.
        let base = match &start {
            RowStart::Full(row) | RowStart::FullOverCascade(row) => row.server_revision,
            RowStart::FromStored { base_revision } => *base_revision,
        };
        let saver = (table.as_str(), row_id, base);
        // The cascade is reported whether or not the row lands: a refused
        // row after a stored model still leaves a skipped library owed.
        let model = match sim {
            Some(ModelSave::Edited(model)) => {
                let (uuid, name) = (model.sim.uuid, model.sim.name.clone());
                let stored = sim_model::store_before_row(adapter, turn, *model, saver, message)?;
                *cascade = stored.moved_elsewhere;
                Some((uuid, name, stored.version))
            }
            Some(ModelSave::Owed(debt)) => {
                *cascade = sim_model::pay_debt(adapter, turn, debt, saver);
                None
            }
            None => None,
        };
        let own_revision = own.of(row_id);
        // One read serves the version bump and every branch below. A row
        // that is not there yet is a plain first write; any other failure
        // would write with no bump and no word of it, so the edit is refused.
        let (before, missing) = match adapter.read_row(&table, row_id) {
            Ok(row) => (Some(row), None),
            Err(error @ LibraryError::NotFound(_)) => (None, Some(error)),
            Err(error) => {
                return Err(LibraryError::Backend(format!(
                    "edit refused: the stored row could not be read to check whether its \
                     footprint, Manufacturer or MPN changed ({error})"
                )));
            }
        };
        let hash = |row: &mut ComponentRow| -> Result<(), LibraryError> {
            row.content_hash = signex_library::hash_row_content(row)
                .map_err(|e| LibraryError::Backend(format!("hash row content: {e}")))?;
            Ok(())
        };
        let to_write = match start {
            RowStart::FullOverCascade(row) => {
                let mut to_write = *row;
                if let Some(stored) = &before
                    && own.only_cascaded_since(
                        row_id,
                        to_write.server_revision,
                        stored.server_revision,
                    )
                {
                    crate::library::preview_rebase::rebase_onto_cascade(&mut to_write, stored);
                    hash(&mut to_write)?;
                    crate::diagnostics::log_info(format!(
                        "Row {row_id} was moved by a symbol, footprint or SPICE model save of \
                         this session; \
                         your edit was saved on top of it."
                    ));
                }
                to_write
            }
            RowStart::Full(row) => {
                let mut to_write = *row;
                if let Some(patch) = patch
                    && let Some(own_revision) = own_revision
                    && let Some(mut stored) = before.clone()
                    && stored.server_revision == own_revision
                    && stored.server_revision != to_write.server_revision
                {
                    // The row is exactly as this app last wrote it: nobody
                    // else has touched it, so the edit goes on top of that
                    // copy.
                    patch(&mut stored);
                    hash(&mut stored)?;
                    to_write = stored;
                }
                to_write
            }
            RowStart::FromStored { base_revision } => {
                let Some(mut stored) = before.clone() else {
                    return Err(
                        missing.unwrap_or_else(|| LibraryError::NotFound(format!("row {row_id}")))
                    );
                };
                if let Some(patch) = patch {
                    patch(&mut stored);
                }
                // The edit keeps the base the user's copy had, so a row
                // that moved on (even by this app's own write, which the
                // copy does not hold) is refused as stale.
                stored.server_revision = base_revision;
                hash(&mut stored)?;
                stored
            }
        };
        let mut to_write = to_write;
        if let Some(before) = &before {
            part_version::bump_on_part_change(before, &mut to_write);
        }
        if let Some((uuid, _, version)) = &model
            && to_write.sim_ref.is_some_and(|r| r.uuid == *uuid)
            && to_write.sim_version != *version
        {
            // The row pins the model version just saved.
            to_write.sim_version.clone_from(version);
            hash(&mut to_write)?;
        }
        sim_model::refuse_missing_model(adapter, before.as_ref(), &to_write)?;
        let kept_missing =
            datasheet_pin::refuse_missing_datasheet(adapter, before.as_ref(), &to_write)?;
        let revision = turn
            .hold(|| adapter.update_row_with_assets(&table, to_write.clone(), message, &assets))
            .inspect_err(|e| {
                if let Some((_, name, _)) = &model {
                    crate::diagnostics::log_warning(format!(
                        "The SPICE model \"{name}\" was saved, but the component that uses it \
                         was not ({e})."
                    ));
                }
            })?;
        own.record(row_id, revision);
        // A pin the stored row already had is saved as it was, and named.
        for warning in kept_missing {
            crate::diagnostics::log_warning(warning);
        }
        let mut written = to_write;
        written.server_revision = revision;
        Ok(Written {
            revision,
            row: Some(written),
        })
    };
    spawn(state, root, permit, kind, model_library, run)
}

/// Runs a write on its turn; the last argument of `run` takes what the
/// write's cascade into other libraries did, which is reported on failure
/// too. `model_library` is the other library the write saves a model in.
fn spawn<F>(
    state: &mut LibraryState,
    root: &Path,
    mut permit: WritePermit,
    kind: WriteKind,
    model_library: Option<Arc<LibraryAccess>>,
    run: F,
) -> Task<Message>
where
    F: FnOnce(&LibraryAccess, &Turn, &mut CascadedElsewhere) -> Result<Written, LibraryError>
        + Send
        + 'static,
{
    let path = root.to_path_buf();
    // The library the permit was given for, if it is still the one open here.
    let open = state.library_at(root).map(|lib| lib.library_id);
    let library = (permit.library.take()).filter(|library| open == Some(library.library_id()));
    // The completion holds the claim too, until it was handled.
    let claim = permit.claim.clone();
    let Some(library) = library else {
        let error = LibraryError::NotFound(root.display().to_string());
        let failed = Landed::failed(WriteFailure::of(&error));
        return Task::done(finished(path, kind, claim, failed));
    };
    let turn = state.writes.library_write_turn(root, permit);
    // A library-server row write runs under the row's edit lock (`lock.rs`).
    let row = lock::row_of(&kind);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                turn.wait();
                let mut cascaded_elsewhere = CascadedElsewhere::default();
                let written = lock::run_guarded(&library, row.as_ref(), || {
                    run(&library, &turn, &mut cascaded_elsewhere)
                });
                let (outcome, row) = match written {
                    Ok(written) => (Ok(written.revision), written.row.map(Box::new)),
                    Err(e) => (Err(lock::failure(&e, &library, row.as_ref())), None),
                };
                Landed {
                    outcome,
                    row,
                    cascaded_elsewhere,
                    commits: std::iter::once(&library)
                        .chain(&model_library)
                        .filter_map(|library| library.noted_commits())
                        .collect(),
                }
            })
            .await
            .unwrap_or_else(|join_error| {
                Landed::failed(WriteFailure::other(format!(
                    "the library write task failed: {join_error}"
                )))
            })
        },
        move |landed| finished(path, kind, claim, landed),
    )
}

/// What a finished write reports: its outcome, the row it wrote, what the
/// cascade of a SPICE model saved with it did elsewhere, and what no commit
/// of the libraries it wrote holds.
struct Landed {
    outcome: WriteOutcome,
    row: Option<Box<ComponentRow>>,
    cascaded_elsewhere: CascadedElsewhere,
    commits: Vec<(Uuid, CommitState)>,
}

impl Landed {
    fn failed(why: WriteFailure) -> Self {
        Self {
            outcome: Err(why),
            row: None,
            cascaded_elsewhere: CascadedElsewhere::default(),
            commits: Vec::new(),
        }
    }
}

fn finished(
    library_path: PathBuf,
    kind: WriteKind,
    claim: Option<SaveClaim>,
    landed: Landed,
) -> Message {
    let Landed {
        outcome,
        row,
        cascaded_elsewhere,
        commits,
    } = landed;
    Message::Library(LibraryMessage::WriteFinished(Box::new(WriteDone {
        library_path,
        kind,
        outcome,
        row,
        cascaded_elsewhere,
        commits,
        claim,
    })))
}
