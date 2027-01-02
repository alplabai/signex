//! The commands that act on a document an agent names (#2172): `undo`,
//! `redo`, `save_document`, `save_document_as` and `close_active_document`.
//!
//! Run from operands, each needs the `document` operand (an id or a path) and
//! acts on exactly that document, never on the active one: nothing is looked
//! up through the active tab or a window, and none is changed. A person's
//! palette or keybinding call has no operands and keeps the active document
//! as before. A document the command cannot act on (not open, not a sheet,
//! read-only) is refused with the reason; nothing is reported as run that did
//! not run.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids, t};

use super::queries::{branch_changed_since_asked, change_settled_over, may_change_now};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::handlers::document_files::sheets_followed;
use crate::app::state::document_kinds::{
    SettleFor, document_kind_at, not_stepped_by_command, step_histories,
};
use crate::app::state::reads::WholeRead;
use crate::app::state::{HeldSave, NamedSave, named_save};
use crate::app::{Message, Signex};

/// What running one command from its operands did, and any follow-up task.
use super::Ran;

use super::operand_handlers::refused;

fn ran(task: Task<Message>) -> Ran {
    (CommandOutcome::Ran, task)
}

/// The document `args` names, or the refusal.
pub(super) fn named(app: &Signex, args: &CommandArgs) -> Result<DocumentEntry, String> {
    match args.operand("document") {
        Some(OperandValue::Document(target)) => app.resolve_document_target(target),
        _ => Err("the operand `document` is needed".to_string()),
    }
}

/// The path of the loaded sheet `args` names.
pub(super) fn named_sheet(app: &Signex, args: &CommandArgs, what: &str) -> Result<PathBuf, String> {
    named(app, args)?.sheet(what).map(Path::to_path_buf)
}

/// The path of the open board `args` names, when it can be edited.
pub(super) fn editable_named_board(app: &Signex, args: &CommandArgs) -> Result<PathBuf, String> {
    let path = app.named_output_board(args)?;
    let engine = app
        .document_state
        .board_engine(&path)
        .ok_or("the board is not open")?;
    if engine.board().unknown.newer_minor_source.is_some() {
        return Err(t!(app.ui_state.i18n, ids::PCB_PRIM_READ_ONLY).into_string());
    }
    Ok(path)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// `undo document=..` / `redo document=..`: one step of that document's own
/// history.
fn step(app: &mut Signex, args: &CommandArgs, undo: bool) -> Ran {
    let entry = match named(app, args) {
        Ok(entry) => entry,
        Err(reason) => return refused(reason),
    };
    // A diagram that is not loaded has no key, and says so itself.
    let key = match (entry.kind, entry.path) {
        (DocumentKind::BlockDiagram, Some(path)) => Some(DocumentKey::BlockDiagram(path)),
        _ => entry.key,
    };
    let Some(key) = key else {
        return refused(format!("{} is not loaded", entry.name));
    };
    step_histories()
        .find_map(|history| history.step_by_command(app, &key, &entry.name, undo))
        .unwrap_or_else(|| not_stepped_by_command(&key, &entry.name))
}

pub(super) fn undo(app: &mut Signex, args: &CommandArgs) -> Ran {
    step(app, args, true)
}

pub(super) fn redo(app: &mut Signex, args: &CommandArgs) -> Ran {
    step(app, args, false)
}

/// `save_document document=..`: write that document's file.
pub(super) fn save(app: &mut Signex, args: &CommandArgs) -> Ran {
    let entry = match named(app, args) {
        Ok(entry) => entry,
        Err(reason) => return refused(reason),
    };
    let (path, by) = match named_save(&entry) {
        NamedSave::Diagram(path) => {
            return crate::app::block_diagram::save_by_command(app, &path);
        }
        NamedSave::NotLoaded => {
            return refused(format!(
                "{} is not loaded, so there is nothing to save",
                entry.name
            ));
        }
        NamedSave::Held { path, by } => (path, by),
    };
    // As Ctrl+S does; a refusal holds the save with the same notice (#2543).
    if let Some(kind) = document_kind_at(app, &path)
        && let Err(reason) = kind.settle(app, &path, SettleFor::Save)
    {
        return refused(reason);
    }
    let started = match by {
        HeldSave::Board => {
            let asked_by = app.command_subject();
            app.begin_pcb_save_asked(path.clone(), asked_by)
                .map(|task| task.unwrap_or_else(Task::none))
        }
        HeldSave::Row => {
            return refused("a component row is saved from its library table");
        }
        HeldSave::Primitive | HeldSave::AtPath => app.begin_document_path_save(&path),
    };
    match started {
        // A socket request is answered once the write settled (#4035).
        Ok(task) if by == HeldSave::Primitive => {
            app.answer_primitive_save_when_settled(args, &path, task)
        }
        Ok(task) => ran(task),
        Err(error) => {
            let reason = format!("{error:#}");
            crate::diagnostics::log_warning(format!(
                "Save of {} was refused: {reason}",
                entry.name
            ));
            refused(reason)
        }
    }
}

/// `save_document_as document=.. path=.. [overwrite=true]`: write that sheet to
/// a new file, which becomes a new document with an id of its own. One that
/// re-points the sheets of its project waits until that is of one state.
pub(super) fn save_as(app: &mut Signex, args: &CommandArgs) -> Ran {
    const ID: &str = "save_document_as";
    // It is sent again after the wait, and writes then.
    if let Some(read) = sheets_waited_for(app, args) {
        return change_settled_over(app, ID, (args, args), read, save_as);
    }
    let Some(OperandValue::Path(target)) = args.operand("path") else {
        return refused("`save_document_as` needs the operand `path`");
    };
    let from = match named_sheet(app, args, "`save_document_as`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    // The completion of a Save As re-keys the document that is the active
    // tab; a document in a background tab is not re-keyed yet.
    if app.document_state.active_path.as_deref() != Some(from.as_path()) {
        return refused(format!(
            "{} is not the active tab; Save As of a background document is not available yet",
            file_name(&from)
        ));
    }
    let target = PathBuf::from(target);
    let overwrite = matches!(args.operand("overwrite"), Some(OperandValue::Bool(true)));
    // The caller agreed to replace the file there was before the wait.
    let agreed_before = overwrite && branch_changed_since_asked(app);
    let overwrite = overwrite && !agreed_before;
    if !overwrite && target.exists() {
        if agreed_before {
            let reason = Translatable::new(ids::COMMAND_NEEDS_SAVE_AS_ASKED_BEFORE);
            let reason = reason.arg("file", file_name(&target));
            return (CommandOutcome::Disabled { reason }, Task::none());
        }
        return refused(format!(
            "{} exists; pass overwrite=true to replace it",
            target.display()
        ));
    }
    match app.save_sheet_as(&from, target) {
        Ok(task) => ran(task),
        Err(error) => {
            let reason = format!("{error:#}");
            crate::diagnostics::log_warning(format!("Save As was refused: {reason}"));
            refused(reason)
        }
    }
}

/// The sheets `save_document_as` re-points, while they are not of one state.
fn sheets_waited_for(app: &Signex, args: &CommandArgs) -> Option<WholeRead> {
    let from = named_sheet(app, args, "`save_document_as`").ok()?;
    let Some(OperandValue::Path(to)) = args.operand("path") else {
        return None;
    };
    let read = sheets_followed(app, &from, Path::new(to))?;
    (!may_change_now(app, &read)).then_some(read)
}

/// `close_active_document document=..`: close that document's tab, as its
/// close button does. Closing another tab leaves the active one as it was;
/// closing the active one moves the active tab to a neighbour, as that button
/// does (a headless run opens a document and closes it by name). A close the
/// tab survives (a refused board sketch bake or text typed in place) is
/// refused with the reason, and so is an agent's close of a sheet holding the
/// person's title-block, page-settings or timing source draft, or text typed
/// in place.
pub(super) fn close(app: &mut Signex, args: &CommandArgs) -> Ran {
    let entry = match named(app, args) {
        Ok(entry) => entry,
        Err(reason) => return refused(reason),
    };
    let Some(key) = entry.key.clone() else {
        return refused(format!("{} is not open in a tab", entry.name));
    };
    let tab_of = |app: &Signex| {
        app.document_state
            .tabs
            .iter()
            .position(|tab| DocumentKey::of(tab).as_ref() == Some(&key))
    };
    let Some(index) = tab_of(app) else {
        return refused(format!("{} is not open in a tab", entry.name));
    };
    let tab_path = app.document_state.tabs[index].path.clone();
    // The person's typed timing source, pending or refused, in any
    // Properties, is theirs to land or drop (#3578).
    if app.agent.serving && app.timing_draft_sheets().contains(&tab_path) {
        return refused(format!(
            "{} holds the person's pending timing source draft on {}; it stays open until they commit or drop it",
            entry.name,
            file_name(&tab_path)
        ));
    }
    // Any other caller lands the sheet's timing drafts; one the sheet
    // refuses keeps it open, said here: a headless run cannot answer the
    // card (#3579).
    app.commit_timing_drafts_where(&|sheet: &std::path::Path| sheet == tab_path);
    let held = app.held_timing_drafts_where(&|sheet: &std::path::Path| sheet == tab_path);
    if let Some(draft) = held.first() {
        return refused(format!(
            "{} holds a timing source draft its sheet refused ({}); it stays open until the draft is written or discarded",
            entry.name, draft.reason
        ));
    }
    // An agent's close of another tab leaves the person's session alone.
    let task = if app.agent.serving && index != app.document_state.active_tab {
        // The person's typed title-block or page-settings text is theirs to
        // commit or drop; the same check as the request gate.
        let drafts = &app.document_view.drafts;
        if drafts.has_sheet(&tab_path) {
            let which = if drafts.title_block_sheets().contains(&tab_path) {
                "title-block draft"
            } else {
                "page-settings draft"
            };
            return refused(format!(
                "{} holds the person's pending {which}; it stays open until they commit or drop it",
                entry.name
            ));
        }
        // So is text typed in place on it (#4571).
        if app.sheet_of_typed_text().as_ref() == Some(&tab_path) {
            return refused(format!(
                "{} holds text the person typed in place; it stays open until they enter or drop it",
                entry.name
            ));
        }
        // Or a rail's new name from there that is still being applied.
        if app.sheets_awaiting_typed_text().contains(&tab_path) {
            return refused(app.typed_text_held_reason(&tab_path));
        }
        app.close_background_tab_parking_dirty(index)
    } else {
        app.close_tab_parking_dirty(index)
    };
    // A refused board sketch bake (#2234) or refused typed text (#4571)
    // keeps the tab open.
    if tab_of(app).is_some() {
        let is_sheet = matches!(key, DocumentKey::Schematic(_));
        return refused(if is_sheet {
            app.typed_text_held_reason(&tab_path)
        } else {
            app.board_sketch_held_reason(&tab_path)
        });
    }
    ran(task)
}
