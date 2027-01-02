//! The edits of an agent that join the sheets of a project do so in one
//! state of it (#4445). One that names no item by its id waits, and starts
//! again, as an export does (`queries/whole_read.rs`). One that names an item
//! by its id is refused instead: the id was read before, and may stand for
//! something else now. One that names a point or a pin waits too, and is
//! refused when a switch changed the branch meanwhile. A list is judged as a
//! whole: one id or one point in it is enough. After the person's Allow the
//! same is asked of every command: one that names an item by its id or a place,
//! or carries another earlier choice, is refused on another branch
//! (`read_before_refusal`).
//! Rules: `docs/AGENT_EDITS.md`, "Edits that read the disk".

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n_ids::Translatable;
use uuid::Uuid;

use super::agent_edits::listed_edits;
use super::document_operands::{named, named_sheet};
use super::edit_reads::EditReads;
use super::queries::{
    Purpose, chosen_reads, edit_of_another_branch, edit_settled, edit_taken_before, read_named,
};
use super::{CommandArgs, CommandOutcome, OperandValue, Ran};
use crate::app::Signex;
use crate::app::handlers::document_files::is_pcb_path;
use crate::app::handlers::paste::rule_in_force;
use crate::app::state::reads::{ProjectReads, ReadRevision, WholeRead};
use crate::keymap::AppCommandId;

/// Operands whose text is no item of a sheet, also when it holds a uuid.
const NAME_NO_ITEM: [&str; 3] = ["library", "part", "text"];

/// Operands whose text is a point or a pin, or a list of them: the points of a
/// line, the corners of an area, the points a track or an arc goes through.
const TEXT_PLACES: [&str; 5] = ["points", "corners", "through", "pins", "pin"];

/// Fields whose `value` is a coordinate, of a footprint's text, of a drawing on
/// a board and of a picture (`bounds`). A length (`width`, `radius`) is none.
const COORDINATE_FIELDS: [&str; 9] = [
    "x", "y", "start_x", "start_y", "end_x", "end_y", "center_x", "center_y", "bounds",
];

/// Whether the edit `id`, whose reads are planned from its operands, also
/// compares its sheet with others of the project. An edit that only a check
/// finds to do so says it later (`DocumentState::edit_project_set`).
pub(super) fn joins_sheets(id: &AppCommandId, args: &CommandArgs) -> bool {
    match id.as_str() {
        "place_component"
        | "place_sheet_symbol"
        | "create_sheet_symbol_from_sheet"
        | "sync_sheet_pins"
        | "sync_sheet_entries" => true,
        "relink_image" => args.operand("file").is_some(),
        _ => false,
    }
}

/// Whether the edit `id` places the parts of a file and, by the rule for
/// pastes in force, gives them numbers no sheet of the project uses.
pub(super) fn numbers_by_project(app: &Signex, id: &AppCommandId) -> bool {
    places_a_block(id) && rule_in_force(app).reads_project()
}

fn places_a_block(id: &AppCommandId) -> bool {
    matches!(id.as_str(), "place_design_block" | "place_snippet")
}

/// Why the parts of a file may not be placed on the sheet `target` now,
/// whatever numbers them: it is being read again, or is of the branch before a
/// switch. The edit names a point, so it does not wait.
fn block_refusal(app: &Signex, target: &Path) -> Option<Translatable> {
    let docs = &app.document_state;
    let taken = docs.project_taken(WholeRead::of_document(target));
    (!taken.still_holds(docs)).then(|| edit_taken_before(docs, &taken, Purpose::Place))
}

/// Run `start`, which reads for the edit `command` of the sheet `target`, now
/// or once the project is of one state.
pub(super) fn start_edit(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    target: &Path,
    start: impl FnOnce(&mut Signex) -> Ran,
) -> Ran {
    // A run that waits stays with this sheet, whatever is in view later.
    let named = match args.operand("document") {
        Some(_) => None,
        None => args.with_document(app.commands.catalog(), command, target),
    };
    let later = named.as_ref().unwrap_or(args);
    let read = (app.document_state).whole_read_of(target, ProjectReads::Sheets);
    let purpose = purpose_of(app, command, args);
    edit_settled(app, (command, later), read, purpose, start)
}

/// What becomes of the edit that ended in `ran`, refused by a check because
/// the project is in two states. One that runs on what was read for it does
/// not wait.
pub(super) fn after_two_states(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    ran: Ran,
) -> Ran {
    let sheet = edited_sheet(app, args);
    let behind = (sheet.as_deref().filter(|_| places_a_block(command)))
        .and_then(|sheet| block_refusal(app, sheet));
    if let Some(reason) = behind {
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    let reads = app.document_state.agent_edits.reads.clone();
    if let Some(taken) = reads.as_ref().and_then(|reads| reads.taken.as_ref()) {
        let purpose = purpose_of(app, command, args);
        let reason = edit_taken_before(&app.document_state, taken, purpose);
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    match sheet {
        Some(sheet) => start_edit(app, (command, args), &sheet, |_| ran),
        None => ran,
    }
}

fn edited_sheet(app: &Signex, args: &CommandArgs) -> Option<PathBuf> {
    match args.operand("document") {
        Some(_) => named_sheet(app, args, "the edit").ok(),
        None => app.document_state.edit_path().map(Path::to_path_buf),
    }
}

fn purpose_of(app: &Signex, command: &AppCommandId, args: &CommandArgs) -> Purpose {
    if any_edit(app, (command, args), |_, edit| names_an_item(edit)) {
        Purpose::Choice
    } else if any_edit(app, (command, args), |_, edit| names_a_place(edit)) {
        Purpose::Place
    } else {
        Purpose::Change
    }
}

/// Whether `holds` is true of the edit, or of one edit of the list.
fn any_edit(
    app: &Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    holds: fn(&AppCommandId, &CommandArgs) -> bool,
) -> bool {
    let listed = match command.as_str() {
        "apply_edits" | "preview_edits" => listed_edits(app, args),
        _ => None,
    };
    match listed {
        Some(edits) => edits.iter().any(|(id, edit, _)| holds(id, edit)),
        None => holds(command, args),
    }
}

/// Why the command sent at `asked_at` may not run now, before it read
/// anything: it carries a choice from an earlier answer, or names a point, a
/// pin or an item by its id, and a switch changed the branch since. A place
/// goes first: its refusal says to read the document again.
pub(crate) fn read_before_refusal(
    app: &Signex,
    call: (&AppCommandId, &CommandArgs),
    asked_at: ReadRevision,
) -> Option<Translatable> {
    let docs = &app.document_state;
    if !docs.branch_changed_since(asked_at) {
        return None;
    }
    let purpose = if any_edit(app, call, |id, edit| {
        chosen_reads(id.as_str(), edit).is_some()
    }) {
        Purpose::Choice
    } else if any_edit(app, call, |_, edit| names_a_place(edit)) {
        Purpose::Place
    } else if any_edit(app, call, |_, edit| names_an_item(edit)) {
        Purpose::Choice
    } else {
        return None;
    };
    let read = read_of_call(app, call)?;
    edit_of_another_branch(docs, (&read, asked_at), purpose)
}

/// What the call reads: the project of the document it names, else of the one
/// in view. `None` when that is not open; the command itself refuses it then.
fn read_of_call(app: &Signex, (command, args): (&AppCommandId, &CommandArgs)) -> Option<WholeRead> {
    let docs = &app.document_state;
    let document = match args.operand("document") {
        Some(_) => named(app, args).ok()?.path?,
        // No sheet is in view beside a board.
        None => (docs.edit_path().map(Path::to_path_buf)).or_else(|| app.active_tab_path())?,
    };
    let reads = chosen_reads(command.as_str(), args).unwrap_or(if is_pcb_path(&document) {
        ProjectReads::SheetsAndBoards
    } else {
        ProjectReads::Sheets
    });
    read_named(app, args, reads).or_else(|| Some(docs.whole_read_of(&document, reads)))
}

/// Why the edit whose reads landed may not run on them: it names an item, a
/// point or a pin, and a switch changed the branch while it read (#4445).
pub(super) fn branch_refusal(
    app: &Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    reads: &EditReads,
) -> Option<Translatable> {
    let docs = &app.document_state;
    let taken = reads.taken.as_ref()?;
    if !docs.branch_changed_since(taken.taken_at()) {
        return None;
    }
    let purpose = purpose_of(app, command, args);
    edit_of_another_branch(docs, (&taken.read, taken.taken_at()), purpose)
}

/// Whether an operand of `args` names a point or a pin, or the field of a
/// coordinate.
fn names_a_place(args: &CommandArgs) -> bool {
    args.operand_texts()
        .keys()
        .any(|name| match args.operand(name) {
            Some(OperandValue::Point(..) | OperandValue::PinRef { .. }) => true,
            Some(OperandValue::Text(text)) => {
                TEXT_PLACES.contains(&name.as_str())
                    || (name == "field" && COORDINATE_FIELDS.contains(&text.trim()))
            }
            _ => false,
        })
}

/// Whether an operand of `args` names an item by its id. A document is found
/// again by its id or its path, so it does not count.
fn names_an_item(args: &CommandArgs) -> bool {
    args.operand_texts()
        .keys()
        .filter(|name| !NAME_NO_ITEM.contains(&name.as_str()))
        .any(|name| match args.operand(name) {
            Some(OperandValue::Targets(_) | OperandValue::SheetTargets(_)) => true,
            Some(OperandValue::Text(text)) => holds_an_id(text),
            _ => false,
        })
}

fn holds_an_id(text: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
        .any(|word| Uuid::parse_str(word).is_ok())
}
