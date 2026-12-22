//! The commands that act on a document an agent names (#2172): `color_net`,
//! `clear_all_net_colors`, `undo`, `redo`, `save_document`,
//! `save_document_as` and `close_active_document`.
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
use signex_types::theme::Color;

use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document::{DocumentKey, UndoTarget};
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::handlers::canvas::net_color_click::net_elements_in;
use crate::app::state::ProjectId;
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
    let entry = named(app, args)?;
    match entry.key {
        Some(DocumentKey::Schematic(path)) => Ok(path),
        Some(_) => Err(format!(
            "{what} acts on a sheet, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!(
            "{} is referenced by a project but not loaded; open it first",
            entry.name
        )),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// `color_net at=x,y color=#rrggbb document=..`: colour the net whose wire is
/// under the point, on that sheet, as a pen click does on the active one.
pub(super) fn color_net(app: &mut Signex, args: &CommandArgs) -> Ran {
    if matches!(args.operand("at"), Some(OperandValue::PinRef { .. })) {
        return refused("`color_net` takes `at` as a coordinate, not a pin reference");
    }
    let (Some(OperandValue::Point(x, y)), Some(OperandValue::Color(r, g, b))) =
        (args.operand("at"), args.operand("color"))
    else {
        return refused("`color_net` needs the operands `at` and `color`");
    };
    let path = match named_sheet(app, args, "`color_net`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    if let Some(reason) = app.refuse_if_read_only_at(&path) {
        return refused(reason);
    }
    let Some(engine) = app.document_state.engines.get(&path) else {
        return refused(format!("{} is not loaded", path.display()));
    };
    let net = net_elements_in(engine.document(), *x, *y);
    if net.is_empty() {
        return refused(format!("there is no wire at {x},{y}"));
    }
    let color = Color::new(*r, *g, *b, 255);
    let mut colors = engine.document().net_colors.clone();
    colors.extend(net.into_iter().map(|id| (id, color)));
    match app.execute_on_sheet(&path, signex_engine::Command::SetNetColors { colors }) {
        Ok(true) => ran(Task::none()),
        Ok(false) => refused("the net already has that colour"),
        Err(reason) => refused(reason),
    }
}

/// `clear_all_net_colors document=..`: clear the net colours of that sheet.
pub(super) fn clear_all_net_colors(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_sheet(app, args, "`clear_all_net_colors`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    if let Some(reason) = app.refuse_if_read_only_at(&path) {
        return refused(format!(
            "the sheet is read-only: its net colours were kept ({reason})"
        ));
    }
    let painted = app.document_state.engines.get(&path).is_some_and(|engine| {
        let sheet = engine.document();
        sheet
            .wires
            .iter()
            .map(|w| w.uuid)
            .chain(sheet.junctions.iter().map(|j| j.uuid))
            .any(|id| sheet.net_colors.contains_key(&id))
    });
    if !painted {
        return refused("there are no net colours to clear");
    }
    let cleared = signex_engine::Command::SetNetColors {
        colors: Default::default(),
    };
    match app.execute_on_sheet(&path, cleared) {
        Ok(true) => {
            crate::diagnostics::log_info(format!(
                "Cleared net-color overrides on {}",
                file_name(&path)
            ));
            ran(Task::none())
        }
        Ok(false) => refused("there are no net colours to clear"),
        Err(reason) => refused(reason),
    }
}

/// `undo document=..` / `redo document=..`: one step of that document's own
/// history.
fn step(app: &mut Signex, args: &CommandArgs, undo: bool) -> Ran {
    let entry = match named(app, args) {
        Ok(entry) => entry,
        Err(reason) => return refused(reason),
    };
    if let (DocumentKind::BlockDiagram, Some(path)) = (entry.kind, entry.path.as_deref()) {
        return crate::app::block_diagram::step_by_command(app, path, undo);
    }
    let Some(key) = entry.key else {
        return refused(format!("{} is not loaded", entry.name));
    };
    if let DocumentKey::Pcb(path) = &key
        && !app.document_state.has_pcb_tab(path)
    {
        return refused(format!(
            "{} is closed with unsaved edits kept for saving; reopen it to undo",
            entry.name
        ));
    }
    if let DocumentKey::Project(id) = &key {
        return step_project(app, *id, undo);
    }
    // A board is asked of its own history, the one stepped below: an open
    // board sketch's history would answer "Nothing to undo" before the
    // sketch's refusal is heard.
    let (can_undo, can_redo) = match &key {
        DocumentKey::Pcb(path) => app.document_state.board_history_available(path),
        _ => app.undo_availability(&UndoTarget::Document(key.clone())),
    };
    if !(if undo { can_undo } else { can_redo }) {
        return refused(if undo {
            "Nothing to undo"
        } else {
            "Nothing to redo"
        });
    }
    // What the person draws, types into or has armed on the sheet, in any
    // window, is anchored to what is there; stepping the sheet under it would
    // leave it on an undone segment (#1831). It is not the caller's to cancel;
    // `revert` waits on the same check (#2548). The reason names the sheet,
    // so the caller knows which file holds it. A board waits the same way,
    // on the decision `revert` and `restore_revisions` ask (an open board
    // sketch included), and so does what a grouped board step moves.
    let busy = match &key {
        DocumentKey::Schematic(path) => app.person_busy_refusal(path),
        DocumentKey::Pcb(path) => app.board_step_busy_refusal(path, undo),
        _ => None,
    };
    if let Some(busy) = busy {
        return refused(busy);
    }
    match &key {
        DocumentKey::Schematic(path) => match app.step_sheet_on(path, undo) {
            Ok(true) => ran(Task::none()),
            Ok(false) => refused(if undo {
                "Nothing to undo"
            } else {
                "Nothing to redo"
            }),
            Err(reason) => refused(reason),
        },
        DocumentKey::Pcb(path) => {
            if app.step_board_history(path, undo) {
                ran(Task::none())
            } else {
                refused(if undo {
                    "Nothing to undo"
                } else {
                    "Nothing to redo"
                })
            }
        }
        // #2817: a symbol file's own history, as Undo on its tab steps it;
        // `edit_symbol_pins` is one step of it.
        DocumentKey::Symbol(_) => {
            if app.step_undo_target(&UndoTarget::Document(key.clone()), undo) {
                ran(Task::none())
            } else {
                refused(if undo {
                    "Nothing to undo"
                } else {
                    "Nothing to redo"
                })
            }
        }
        _ => refused(format!(
            "{} is a {}: undo by document is not available for that kind yet",
            entry.name,
            entry.kind.as_str()
        )),
    }
}

/// A project's step: its rule history (the Rules tab, `rules_*`, the ERC
/// dialog) or its Project tab's, whichever holds the nearer edit; the
/// other when that one has nothing to step.
fn step_project(app: &mut Signex, id: ProjectId, undo: bool) -> Ran {
    let target = UndoTarget::Document(DocumentKey::Project(id));
    let (can_undo, can_redo) = app.undo_availability(&target);
    if !(if undo { can_undo } else { can_redo }) {
        return refused(if undo {
            "Nothing to undo"
        } else {
            "Nothing to redo"
        });
    }
    // The step would replace what the person typed and has not committed
    // in a place it moves. The reason names the project file; the Rules
    // tab says its own reason unnamed on the project's own tab.
    if let Some(busy) = app.project_step_busy_refusal(id, undo) {
        return refused(busy);
    }
    if !app.project_step_is_rules(id, undo) {
        app.step_project_tab_history(id, undo);
        return ran(Task::none());
    }
    ran(app.step_rules_tab(id, undo))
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
    if let (DocumentKind::BlockDiagram, Some(path)) = (entry.kind, entry.path.as_deref()) {
        return crate::app::block_diagram::save_by_command(app, path);
    }
    let (Some(key), Some(path)) = (entry.key.clone(), entry.path.clone()) else {
        return refused(format!(
            "{} is not loaded, so there is nothing to save",
            entry.name
        ));
    };
    // A board in sketch mode takes its sketch first, as Ctrl+S does; a
    // refused bake holds the save with the same notice (#2543).
    if matches!(key, DocumentKey::Pcb(_)) && !app.settle_board_sketch_of(Some(path.as_path())) {
        return refused(app.board_sketch_held_reason(&path));
    }
    let primitive = matches!(key, DocumentKey::Symbol(_) | DocumentKey::Footprint(_));
    let started = match key {
        DocumentKey::Pcb(_) => app
            .begin_pcb_save(path.clone())
            .map(|task| task.unwrap_or_else(Task::none)),
        DocumentKey::Row(_) => {
            return refused("a component row is saved from its library table");
        }
        _ => app.begin_document_path_save(&path),
    };
    match started {
        // A socket request is answered once the write settled (#4035).
        Ok(task) if primitive => app.answer_primitive_save_when_settled(args, &path, task),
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
/// a new file, which becomes a new document with an id of its own.
pub(super) fn save_as(app: &mut Signex, args: &CommandArgs) -> Ran {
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
    if !overwrite && target.exists() {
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

/// `close_active_document document=..`: close that document's tab, as its
/// close button does. Closing another tab leaves the active one as it was;
/// closing the active one moves the active tab to a neighbour, as that button
/// does (a headless run opens a document and closes it by name). A close the
/// tab survives (a refused board sketch bake) is refused with the reason, and
/// so is an agent's close of a sheet holding the person's title-block,
/// page-settings or timing source draft.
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
        app.close_background_tab_parking_dirty(index)
    } else {
        app.close_tab_parking_dirty(index)
    };
    // A refused board sketch bake keeps the tab open (#2234).
    if tab_of(app).is_some() {
        return refused(app.board_sketch_held_reason(&tab_path));
    }
    ran(task)
}

/// `assign_net_class document=.. net_name=N [class=C]`: put the net in the
/// class (or take it out of its listed one) of the project that sheet belongs
/// to, as the label picker does; the pick lands on that sheet's timeline.
pub(super) fn assign_net_class(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(OperandValue::Text(net)) = args.operand("net_name") else {
        return refused("`assign_net_class` needs the operand `net_name`");
    };
    let path = match named_sheet(app, args, "`assign_net_class`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let class = match args.operand("class") {
        Some(OperandValue::Text(class)) => Some(class.as_str()),
        _ => None,
    };
    match app.assign_net_to_class(Some(&path), net, class) {
        Ok(()) => ran(Task::none()),
        Err(reason) => refused(reason),
    }
}
