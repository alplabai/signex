//! The library row commands (#2944): `library_add_row`, `library_set_row`,
//! `library_remove_row`, `library_set_state` and `library_set_part`.
//!
//! Each writes through the path the browser's own edits take, so a command
//! and a click have one behaviour and the app never writes a library file
//! itself: `row_edit_task` and `write_task` (the library's write turn, the
//! adapter's base-revision check, the cache and the re-read that follow).
//! The command is answered when the write lands, with the row it left.
//! Operands: `app::command::library_row_operands`. Shape and rules:
//! `docs/CLI.md`, "Library rows".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::Value;
use signex_i18n::{Translatable, ids};
use signex_library::{
    ComponentClass, ComponentRow, InternalPn, LifecycleState, ManufacturerPart, ParamValue,
    PrimitiveRef, RowId,
};

use super::browser::param_commit;
use crate::app::agent::{AgentMsg, QueryAnswered, WaitingCommand};
use crate::app::command::queries::{library_json, row_json, rows_answer};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::commands::build_component_row;
use crate::library::edit_row_modal::pn_conflict;
use crate::library::messages::LibraryMessage;
use crate::library::refresh::RefreshFollowUp;
use crate::library::state::EditorAddress;
use crate::library::writes::{
    AfterRowCreated, RowEdit, RowPatch, RowStart, WriteDone, WriteFailure, WriteKind, WritePermit,
    row_edit_task, write_task,
};

type Ran = (CommandOutcome, Task<Message>);

/// What a row command asks of the library.
pub(crate) enum RowRequest {
    /// A new row in an existing table.
    Add {
        part: String,
        class: Option<String>,
        description: Option<String>,
        manufacturer: Option<String>,
        mpn: Option<String>,
        /// The symbol and footprint of the same library it links (#4044).
        symbol: Option<PrimitiveRef>,
        footprint: Option<PrimitiveRef>,
    },
    /// One field of the row, as a cell commit sets it, and the symbol or
    /// footprint of the same library it links (#4044); at least one given.
    SetField {
        field: Option<(String, String)>,
        symbol: Option<PrimitiveRef>,
        footprint: Option<PrimitiveRef>,
    },
    /// The row's lifecycle state.
    SetState(LifecycleState),
    /// The row's primary manufacturer part; a side left out keeps its value.
    SetPart {
        manufacturer: Option<String>,
        mpn: Option<String>,
    },
    /// The row goes.
    Remove,
}

/// A row command, its operands resolved against the open libraries.
pub(crate) struct RowCommand {
    /// The `.snxlib` of the open library.
    pub library: PathBuf,
    /// The row's table; for an add, the table it goes into.
    pub table: String,
    /// The row; for an add, the id the new row is minted with.
    pub row_id: RowId,
    /// The part as the caller named it, for the refusals.
    pub part: String,
    /// The base revision the caller read; `None` takes the row as the app
    /// holds it, as the browser does.
    pub revision: Option<u64>,
    pub request: RowRequest,
}

/// What one edit does to a row.
#[derive(Clone)]
enum Change {
    PartNumber(String),
    Class(String),
    Description(String),
    Manufacturer(String),
    Mpn(String),
    Parameter(String, ParamValue),
    State(LifecycleState),
    Part {
        manufacturer: Option<String>,
        mpn: Option<String>,
    },
    /// The default symbol; a new one is left unpinned, as on a new row.
    Symbol(PrimitiveRef),
    /// The default footprint; a new one is left unpinned, as on a new row.
    Footprint(PrimitiveRef),
}

impl Change {
    fn apply(&self, row: &mut ComponentRow) {
        match self {
            Self::Symbol(symbol) => {
                if row.symbol_ref != *symbol {
                    row.bind_default_symbol(*symbol);
                    row.symbol_version.clear();
                }
            }
            Self::Footprint(footprint) => {
                if row.footprint_ref != Some(*footprint) {
                    row.footprint_ref = Some(*footprint);
                    row.footprint_version.clear();
                }
            }
            Self::PartNumber(pn) => row.internal_pn = InternalPn::new(pn.as_str()),
            Self::Class(class) => row.class = ComponentClass::new(class.as_str()),
            Self::Description(text) => row.description.clone_from(text),
            Self::Manufacturer(name) => row.primary_mpn.manufacturer.clone_from(name),
            Self::Mpn(mpn) => row.primary_mpn.mpn.clone_from(mpn),
            Self::Parameter(key, value) => {
                row.parameters.insert(key.clone(), value.clone());
            }
            Self::State(state) => row.state = *state,
            Self::Part { manufacturer, mpn } => {
                if let Some(name) = manufacturer {
                    row.primary_mpn.manufacturer.clone_from(name);
                }
                if let Some(mpn) = mpn {
                    row.primary_mpn.mpn.clone_from(mpn);
                }
            }
        }
    }
}

/// What the answer of a command is made from, once its write has landed.
#[derive(Clone)]
enum Shape {
    /// The row as stored after the edit (its own revision).
    Edited {
        table: String,
        saved: Box<ComponentRow>,
    },
    /// The row as inserted.
    Added {
        table: String,
        row: Box<ComponentRow>,
    },
    /// The row as it was before it was removed.
    Removed {
        table: String,
        row: Box<ComponentRow>,
    },
}

/// What answering a row command needs, captured when it was started.
#[derive(Clone)]
struct Reply {
    command: String,
    part: String,
    library_name: String,
    /// [`library_json`] of the library.
    library: Value,
    shape: Shape,
}

impl Reply {
    /// The answer once `done` landed: the row after the edit in the shape
    /// `query_library` answers, or why nothing was written.
    fn answer(&self, done: &WriteDone) -> Result<Value, Translatable> {
        let revision = match &done.outcome {
            Ok(revision) => *revision,
            Err(failure) => return Err(self.refusal(failure)),
        };
        Ok(match &self.shape {
            Shape::Edited { table, saved } => {
                let mut row = done
                    .row
                    .as_deref()
                    .cloned()
                    .unwrap_or_else(|| (**saved).clone());
                row.server_revision = revision;
                rows_answer(self.library.clone(), vec![row_json(table, &row)])
            }
            Shape::Added { table, row } => {
                let mut row = (**row).clone();
                row.server_revision = revision;
                rows_answer(self.library.clone(), vec![row_json(table, &row)])
            }
            Shape::Removed { table, row } => {
                let mut answer = rows_answer(self.library.clone(), Vec::new());
                answer["removed"] = row_json(table, row);
                answer
            }
        })
    }

    fn refusal(&self, failure: &WriteFailure) -> Translatable {
        if failure.row_changed {
            Translatable::new(ids::LIBRARY_COMMAND_ROW_STALE)
                .arg("part", self.part.clone())
                .arg("library", self.library_name.clone())
        } else {
            Translatable::new(ids::LIBRARY_COMMAND_ROW_FAILED)
                .arg("command", self.command.clone())
                .arg("reason", failure.reason.clone())
        }
    }
}

fn refusal(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// `task`, with the command answered once the library write in it lands.
/// The write's own message still runs first, for the caches and the log.
fn answered_when_written(
    task: Task<Message>,
    waiting: WaitingCommand,
    library: PathBuf,
    reply: Reply,
) -> Task<Message> {
    task.then(move |message| {
        let answer = match &message {
            Message::Library(LibraryMessage::WriteFinished(done)) => Some(reply.answer(done)),
            _ => None,
        };
        let Some(answer) = answer else {
            return Task::done(message);
        };
        let answered = QueryAnswered {
            waiting: waiting.clone(),
            document: library.clone(),
            answer,
        };
        let answered = Message::Agent(AgentMsg::QueryAnswered(Box::new(answered)));
        Task::batch([Task::done(message), Task::done(answered)])
    })
}

impl Signex {
    /// Why a write to a row of `table` must wait: the table is being
    /// renamed, which the write would name the old table of (#3260). The
    /// browser's own text.
    pub(crate) fn table_renaming_refusal(
        &self,
        library: &Path,
        table: &str,
        row_id: RowId,
    ) -> Option<String> {
        table_renaming_refusal(self, library, table, row_id)
    }

    /// Run a row command: refuse it with data, or start its write and answer
    /// when it lands. A headless run settles the write before the next
    /// command.
    pub(crate) fn run_library_row_command(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        run: RowCommand,
    ) -> Ran {
        run_library_row_command(self, command, args, run)
    }

    /// The row `run` names, as the library cache holds it.
    fn cached_row(&self, run: &RowCommand) -> Option<ComponentRow> {
        cached_row(self, run)
    }

    /// `library_add_row`: the row the New Component flow builds, with the
    /// fields given, inserted in the table the write names.
    fn add_row_task(&mut self, run: &RowCommand) -> Result<(Task<Message>, Shape), Translatable> {
        add_row_task(self, run)
    }

    /// `library_remove_row`: the confirmed Delete Row of the browser.
    fn remove_row_task(
        &mut self,
        run: &RowCommand,
    ) -> Result<(Task<Message>, Shape), Translatable> {
        remove_row_task(self, run)
    }

    /// `library_set_row`, `library_set_state` and `library_set_part`: one
    /// change to the row, written as a cell commit is.
    fn edit_row_task(&mut self, run: &RowCommand) -> Result<(Task<Message>, Shape), Translatable> {
        edit_row_task(self, run)
    }

    /// What `run` changes in `row`, or why it cannot.
    fn row_change(
        &self,
        run: &RowCommand,
        row: &ComponentRow,
    ) -> Result<Vec<Change>, Translatable> {
        row_change(self, run, row)
    }

    /// A library row command's write landed: show the row it stored ahead
    /// of the re-read, as a cell commit does, or say why nothing was written.
    pub(super) fn row_command_saved(
        &mut self,
        library_path: PathBuf,
        table: String,
        row_id: RowId,
        saved: Box<ComponentRow>,
        written: Option<Box<ComponentRow>>,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        row_command_saved(self, library_path, table, row_id, saved, written, outcome)
    }
}

fn table_renaming_refusal(
    app: &Signex,
    library: &Path,
    table: &str,
    row_id: RowId,
) -> Option<String> {
    let address = EditorAddress::new(library.to_path_buf(), table.to_string(), row_id);
    app.refuse_while_table_renames(&address)
        .err()
        .map(|reason| reason.to_string())
}

fn run_library_row_command(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    run: RowCommand,
) -> Ran {
    let Some(open) = app.library.library_at(&run.library) else {
        return refusal(
            Translatable::new(ids::LIBRARY_COMMAND_LIBRARY_UNKNOWN)
                .arg("library", run.library.display().to_string()),
        );
    };
    let library_name = open.display_name.clone();
    let library = library_json(open);
    if app.library.is_read_only(&run.library) {
        return refusal(
            Translatable::new(ids::LIBRARY_COMMAND_ROW_READ_ONLY).arg("library", library_name),
        );
    }
    let root = run.library.clone();
    let part = run.part.clone();
    let started = match run.request {
        RowRequest::Add { .. } => app.add_row_task(&run),
        RowRequest::Remove => app.remove_row_task(&run),
        _ => app.edit_row_task(&run),
    };
    let (task, shape) = match started {
        Ok(started) => started,
        Err(reason) => return refusal(reason),
    };
    let reply = Reply {
        command: command.as_str().to_string(),
        part,
        library_name,
        library,
        shape,
    };
    let waiting = app.wait_for_command(command, args);
    let ticket = waiting.ticket;
    let task = answered_when_written(task, waiting, root, reply);
    (CommandOutcome::Deferred { ticket }, task)
}

fn cached_row(app: &Signex, run: &RowCommand) -> Option<ComponentRow> {
    app.library
        .library_at(&run.library)?
        .tables
        .get(&run.table)?
        .iter()
        .find(|row| row.row_id == run.row_id.as_uuid())
        .cloned()
}

fn add_row_task(
    app: &mut Signex,
    run: &RowCommand,
) -> Result<(Task<Message>, Shape), Translatable> {
    let RowRequest::Add {
        part,
        class,
        description,
        manufacturer,
        mpn,
        symbol,
        footprint,
    } = &run.request
    else {
        return Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_EMPTY).arg("operand", "part"));
    };
    let part = part.trim();
    if part.is_empty() {
        return Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_EMPTY).arg("operand", "part"));
    }
    let table = run.table.trim().to_string();
    let index = app
        .library
        .open_libraries
        .iter()
        .position(|lib| lib.root == run.library);
    let Some((index, open)) = index.map(|i| (i, &app.library.open_libraries[i])) else {
        return Err(Translatable::new(ids::LIBRARY_COMMAND_LIBRARY_UNKNOWN)
            .arg("library", run.library.display().to_string()));
    };
    if !open.tables.contains_key(&table) {
        let mut tables: Vec<&str> = open.tables.keys().map(String::as_str).collect();
        tables.sort_unstable();
        return Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_TABLE)
            .arg("library", open.display_name.clone())
            .arg("table", table)
            .arg("tables", tables.join(", ")));
    }
    if let Some(taken) = pn_conflict(open, part, run.row_id) {
        return Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_PN_TAKEN)
            .arg("part", part.to_string())
            .arg("table", taken));
    }
    let class = class
        .as_deref()
        .map(str::trim)
        .filter(|class| !class.is_empty())
        .map_or_else(ComponentClass::generic, ComponentClass::new);
    let built = build_component_row(&app.library, index, &table, part, class, None, None).map_err(
        |error| {
            Translatable::new(ids::LIBRARY_COMMAND_ROW_FAILED)
                .arg("command", "library_add_row")
                .arg("reason", error.to_string())
        },
    )?;
    let mut row = built.row;
    if let Some(symbol) = symbol {
        row.bind_default_symbol(*symbol);
    }
    if let Some(footprint) = footprint {
        row.footprint_ref = Some(*footprint);
    }
    let unbound = unbound_links(&row);
    if let Some(text) = description {
        row.description.clone_from(text);
    }
    row.primary_mpn = ManufacturerPart::draft(
        manufacturer.clone().unwrap_or_default(),
        mpn.clone().unwrap_or_default(),
    );
    row.content_hash = signex_library::hash_row_content(&row).map_err(|error| {
        Translatable::new(ids::LIBRARY_COMMAND_ROW_FAILED)
            .arg("command", "library_add_row")
            .arg("reason", error.to_string())
    })?;
    let permit = row_permit(app, &built.library_root, "library_add_row")?;
    let kind = WriteKind::RowCreated {
        table: built.table.clone(),
        row_id: built.row_id,
        internal_pn: row.internal_pn.as_str().to_string(),
        unbound,
        then: AfterRowCreated::Stay,
    };
    let shape = Shape::Added {
        table: built.table.clone(),
        row: Box::new(row.clone()),
    };
    let (write_table, row_id, message) = (built.table, built.row_id, built.commit_message);
    let task = write_task(
        &mut app.library,
        &built.library_root,
        permit,
        kind,
        move |adapter| {
            adapter.insert_row(&write_table, row, &message)?;
            // The revision the next edit of the row is checked against.
            Ok(adapter.read_row(&write_table, row_id)?.server_revision)
        },
    );
    Ok((task, shape))
}

/// Leave for `command` to write the library at `library`, for the subject
/// that asked; a refusal is the command's answer.
fn row_permit(
    app: &Signex,
    library: &Path,
    command: &'static str,
) -> Result<WritePermit, Translatable> {
    app.admit_library_write(library, app.library_write_asker())
        .map_err(|error| {
            Translatable::new(ids::LIBRARY_COMMAND_ROW_FAILED)
                .arg("command", command)
                .arg("reason", format!("{error:#}"))
        })
}

/// The links a new row still lacks, for the Messages panel.
fn unbound_links(row: &ComponentRow) -> Vec<String> {
    let mut unbound = Vec::new();
    if row.is_symbol_unbound() {
        unbound.push("symbol".to_string());
    }
    if row.is_footprint_unbound() {
        unbound.push("footprint".to_string());
    }
    unbound
}

fn remove_row_task(
    app: &mut Signex,
    run: &RowCommand,
) -> Result<(Task<Message>, Shape), Translatable> {
    let Some(row) = app.cached_row(run) else {
        return Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_FAILED)
            .arg("command", "library_remove_row")
            .arg("reason", run.part.clone()));
    };
    let permit = row_permit(app, &run.library, "library_remove_row")?;
    let base = run.revision.or(row.server_revision);
    let (table, row_id) = (run.table.clone(), run.row_id);
    let kind = WriteKind::RowDeleted {
        table: table.clone(),
        row_id,
    };
    let shape = Shape::Removed {
        table: table.clone(),
        row: Box::new(row),
    };
    let task = write_task(
        &mut app.library,
        &run.library,
        permit,
        kind,
        move |adapter| {
            adapter
                .delete_row(&table, row_id, base, "delete row")
                .map(|()| None)
        },
    );
    Ok((task, shape))
}

fn edit_row_task(
    app: &mut Signex,
    run: &RowCommand,
) -> Result<(Task<Message>, Shape), Translatable> {
    let Some(mut row) = app.cached_row(run) else {
        return Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_FAILED)
            .arg("command", "library_set_row")
            .arg("reason", run.part.clone()));
    };
    let changes = app.row_change(run, &row)?;
    changes.iter().for_each(|change| change.apply(&mut row));
    row.content_hash = signex_library::hash_row_content(&row).map_err(|error| {
        Translatable::new(ids::LIBRARY_COMMAND_ROW_FAILED)
            .arg("command", "library_set_row")
            .arg("reason", error.to_string())
    })?;
    let permit = row_permit(app, &run.library, "library_set_row")?;
    let patch: RowPatch = Box::new(move |stored| {
        changes.iter().for_each(|change| change.apply(stored));
    });
    // A revision the caller read is the edit's base, so a row that moved
    // on since, even by this app's own write, is refused as stale; left
    // out, the edit is the browser's: built from the row the app holds.
    let start = match run.revision {
        Some(revision) => RowStart::FromStored {
            base_revision: Some(revision),
        },
        None => RowStart::Full(Box::new(row.clone())),
    };
    let kind = WriteKind::RowCommand {
        table: run.table.clone(),
        row_id: run.row_id,
        saved: Box::new(row.clone()),
    };
    let edit = RowEdit {
        table: run.table.clone(),
        row_id: run.row_id,
        start,
        patch: Some(patch),
        assets: Vec::new(),
        sim: None,
        message: "edit row",
    };
    let shape = Shape::Edited {
        table: run.table.clone(),
        saved: Box::new(row),
    };
    Ok((
        row_edit_task(&mut app.library, &run.library, permit, kind, edit),
        shape,
    ))
}

fn row_change(
    app: &Signex,
    run: &RowCommand,
    row: &ComponentRow,
) -> Result<Vec<Change>, Translatable> {
    match &run.request {
        RowRequest::SetState(state) => Ok(vec![Change::State(*state)]),
        RowRequest::SetPart { manufacturer, mpn } => Ok(vec![Change::Part {
            manufacturer: manufacturer.clone(),
            mpn: mpn.clone(),
        }]),
        RowRequest::SetField {
            field,
            symbol,
            footprint,
        } => {
            let mut changes = Vec::new();
            if let Some((field, value)) = field {
                changes.push(field_change(app, run, row, field, value)?);
            }
            changes.extend(symbol.map(Change::Symbol));
            changes.extend(footprint.map(Change::Footprint));
            Ok(changes)
        }
        RowRequest::Add { .. } | RowRequest::Remove => {
            Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_FIELD).arg("field", ""))
        }
    }
}

/// What setting `field` to `value` changes in `row`, as a cell commit does.
fn field_change(
    app: &Signex,
    run: &RowCommand,
    row: &ComponentRow,
    field: &str,
    value: &str,
) -> Result<Change, Translatable> {
    let invalid = |field: &str, reason: String| {
        Translatable::new(ids::LIBRARY_COMMAND_ROW_VALUE)
            .arg("field", field.to_string())
            .arg("reason", reason)
    };
    let empty = |operand: &'static str| {
        Translatable::new(ids::LIBRARY_COMMAND_ROW_EMPTY).arg("operand", operand)
    };
    match field {
        "internal_pn" => {
            let pn = value.trim();
            if pn.is_empty() {
                return Err(empty("value"));
            }
            let clash = app
                .library
                .library_at(&run.library)
                .and_then(|open| pn_conflict(open, pn, run.row_id));
            match clash {
                Some(table) => Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_PN_TAKEN)
                    .arg("part", pn.to_string())
                    .arg("table", table)),
                None => Ok(Change::PartNumber(pn.to_string())),
            }
        }
        "class" => match value.trim() {
            "" => Err(empty("value")),
            class => Ok(Change::Class(class.to_string())),
        },
        "description" => Ok(Change::Description(value.to_string())),
        "manufacturer" => Ok(Change::Manufacturer(value.to_string())),
        "mpn" => Ok(Change::Mpn(value.to_string())),
        other => {
            match other.strip_prefix("parameters.") {
                Some(key) if !key.is_empty() => {
                    let template = app.library.row_template(&run.library, row.class.as_str());
                    let in_slot = param_commit::is_measurement_slot(template, key);
                    param_commit::param_value_for_commit(row.parameters.get(key), value, in_slot)
                        .map(|value| Change::Parameter(key.to_string(), value))
                        .map_err(|refusal| {
                            invalid(
                                other,
                                format!(
                                    "it takes {}, and the stored value {} is kept",
                                    refusal.expected, refusal.kept
                                ),
                            )
                        })
                }
                _ => Err(Translatable::new(ids::LIBRARY_COMMAND_ROW_FIELD)
                    .arg("field", other.to_string())),
            }
        }
    }
}

fn row_command_saved(
    app: &mut Signex,
    library_path: PathBuf,
    table: String,
    row_id: RowId,
    saved: Box<ComponentRow>,
    written: Option<Box<ComponentRow>>,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    let revision = match outcome {
        Ok(revision) => revision,
        Err(failure) => {
            crate::diagnostics::log_warning(format!(
                "Row {row_id} was not saved: {} (table {table}, {})",
                failure.reason,
                library_path.display()
            ));
            // The cache holds the revision the refusal was based on:
            // read the rows again so a retry starts from what is stored.
            let refresh = app.refresh_library_task(&library_path, RefreshFollowUp::Nothing);
            app.sync_diagnostics_panel_ctx();
            return refresh;
        }
    };
    match written {
        Some(row) => app.library.replace_cached_row(&library_path, &table, *row),
        None => app
            .library
            .patch_cached_row(&library_path, &table, *saved, revision),
    }
    app.refresh_library_task(&library_path, RefreshFollowUp::CleanEditors(vec![row_id]))
}
