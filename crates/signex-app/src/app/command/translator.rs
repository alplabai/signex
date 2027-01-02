//! The GUI translator (ADR-0006, slice 6): a person's command leaves its
//! document and targets implicit, the board in view and its selection. The
//! GUI handler reads them, and this fills them in as the `document` and
//! `ids` operands (uuids, never a designator, which a board may share) and
//! runs the same operand handler an agent or the CLI runs, so one command id
//! has one behaviour on every surface.
//!
//! Operands stay private to the `command` module (`args.rs`): a GUI module
//! hands plain values to [`run`] and never builds a `CommandArgs` itself.

use std::collections::BTreeMap;
use std::path::Path;

use iced::Task;
use signex_i18n::{Translatable, ids};

use super::args::{InvocationContext, Operands};
use super::request::right_to_run;
use super::{CommandArgs, CommandOutcome, OperandValue, run_operands};
use crate::app::Signex;
use crate::app::document_ids::DocumentTarget;
use crate::keymap::AppCommandId;

use super::Ran;

/// The ids whose GUI route translates: the handler of the message it sends
/// reads the selection and calls [`run`]. The parity table names a bridge
/// row of one `translator`. `arrange_in_box` translates too, but on its
/// second board click (`pcb_arrange_box_clicked`); its bridge arm only arms
/// the box, so that row stays `bridge`. `place_board_reuse_block` has no
/// bridge row: a context-menu row carries the block name. `move_board_origin`
/// has none either and is not listed: Edit ▸ Origin ▸ Set and Snap, ids of
/// their own, run it with the point they found (#4418). Each id's GUI
/// route test checks [`ran`], so a route that calls the engine itself
/// fails it. `delete_selection` on a footprint editor tab is the one GUI
/// half that does not translate: the editor deletes on its own until slice
/// S-L (a declared exception, `parity/owners.rs`). `change_footprint`
/// translates the footprint picker's Swap: the selection as `ids`, the
/// picked footprint as `footprint`, `unmatched=keep` (#2937).
#[cfg(test)]
pub(crate) const TRANSLATED: &[&str] = &[
    "align_bottom",
    "align_horizontal_centers",
    "align_left",
    "align_right",
    "align_to_grid",
    "align_top",
    "align_vertical_centers",
    "arrange_in_room",
    "auto_place",
    "board_shape_from_selection",
    "bring_drawings_forward",
    "bring_drawings_to_front",
    "bring_to_front",
    "change_footprint",
    "delete_selection",
    "distribute_horizontally",
    "distribute_vertically",
    "flip_selected_x",
    "flip_selected_y",
    "flip_selection",
    "generate_block_diagram",
    "gloss_selected_routes",
    "keepout_from_selection",
    "mirror_x",
    "mirror_y",
    "move_to_front",
    "place_board_reuse_block",
    "regenerate_block_diagram",
    "rotate_clockwise",
    "rotate_counterclockwise",
    "rotate_selection",
    "rotate_selection_cw",
    "save_board_reuse_block",
    "save_snippet",
    "send_drawings_backward",
    "send_drawings_to_back",
    "send_to_back",
    "swap_gates",
    "swap_pins",
    "swap_schematic_gates",
    "swap_schematic_pins",
    "tune_diff_pair",
    "tune_net_length",
];

/// The translated ids a headless run without operands still runs on the
/// session's own selection, as before they took operands (#2326 decision 2:
/// the CLI keeps its own selection): their bridge arm translates it.
const ON_THE_SESSION_SELECTION: &[&str] = &[
    "align_bottom",
    "align_horizontal_centers",
    "align_left",
    "align_right",
    "align_to_grid",
    "align_top",
    "align_vertical_centers",
    "bring_drawings_forward",
    "bring_drawings_to_front",
    "bring_to_front",
    "delete_selection",
    "distribute_horizontally",
    "distribute_vertically",
    "flip_selected_x",
    "flip_selected_y",
    "flip_selection",
    "mirror_x",
    "mirror_y",
    "move_to_front",
    "rotate_clockwise",
    "rotate_counterclockwise",
    "rotate_selection",
    "rotate_selection_cw",
    "send_drawings_backward",
    "send_drawings_to_back",
    "send_to_back",
];

/// Whether a headless run of `id` without operands acts on the session's
/// selection rather than asking for them.
pub(crate) fn runs_on_the_session_selection(id: &str) -> bool {
    ON_THE_SESSION_SELECTION.contains(&id)
}

/// Whether the bridge arm of the command `id` is a translator.
#[cfg(test)]
pub(crate) fn is_translated(id: &str) -> bool {
    TRANSLATED.contains(&id)
}

#[cfg(test)]
thread_local! {
    /// The ids [`run`] ran on this thread, so a test can tell a GUI route
    /// that translates from one that calls the engine itself.
    static RAN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether [`run`] ran `id` on this thread.
#[cfg(test)]
pub(crate) fn ran(id: &str) -> bool {
    RAN.with(|ran| ran.borrow().iter().any(|r| r == id))
}

/// Run a GUI command again with the operands [`run`] first built for it, as
/// the person's command (#3756): Save as Snippet once the reuse listing it
/// waited for has landed. Admission is asked again, as for any work that
/// waited (ADR-0008 D9). Only a command run from the view waits so; an
/// agent's or the CLI's listing goes back to its own caller.
pub(crate) fn rerun(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    let mut args = args.clone();
    args.context.from_view = true;
    let serving = std::mem::replace(&mut app.agent.serving, false);
    let ran = run_admitted(app, command, &args);
    app.agent.serving = serving;
    ran
}

/// Run `command` on the right of whoever it runs for: the one its request
/// handed over, or one asked for here when a gesture or a listing that landed
/// brought it.
fn run_admitted(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    match right_to_run(app, command, args) {
        Ok(right) => run_operands(app, right, command, args),
        Err(reason) => (CommandOutcome::Disabled { reason }, Task::none()),
    }
}

/// Run `id`'s operand handler on the document at `document` with
/// `operands`, filled in by a GUI handler from what the person has in view,
/// through `run_operands`, the entry an agent or the CLI takes. The outcome
/// is `Answered`, `Disabled` or `Deferred`; anything else is turned into a
/// refusal. `every_translated_id_has_an_operand_handler` keeps an id
/// without a handler out.
pub(crate) fn run(
    app: &mut Signex,
    id: &str,
    document: &Path,
    operands: Vec<(&'static str, OperandValue)>,
) -> Ran {
    #[cfg(test)]
    RAN.with(|ran| ran.borrow_mut().push(id.to_string()));
    let Ok(command) = AppCommandId::new(id) else {
        return (not_available(), Task::none());
    };
    // The person's command, not an agent's: every open document is in
    // reach (`document_entries`) and no agent undo step wraps it.
    let serving = std::mem::replace(&mut app.agent.serving, false);
    let ran = match document_target(app, document) {
        Some(target) => {
            let mut values =
                BTreeMap::from([("document".to_string(), OperandValue::Document(target))]);
            values.extend(operands.into_iter().map(|(n, v)| (n.to_string(), v)));
            let args = CommandArgs {
                context: InvocationContext {
                    from_view: true,
                    ..Default::default()
                },
                operands: Operands {
                    values,
                    texts: BTreeMap::new(),
                },
                ..CommandArgs::none()
            };
            run_admitted(app, &command, &args)
        }
        None => (not_available(), Task::none()),
    };
    app.agent.serving = serving;
    let (outcome, task) = ran;
    let outcome = match outcome {
        CommandOutcome::Answered(_)
        | CommandOutcome::Disabled { .. }
        | CommandOutcome::Deferred { .. } => outcome,
        _ => not_available(),
    };
    (outcome, task)
}

/// `document` as a target: its path, or its document id when the path is
/// not Unicode, which no text path can name. `None` for a non-Unicode path
/// of a document without an id.
pub(super) fn document_target(app: &Signex, document: &Path) -> Option<DocumentTarget> {
    if let Some(text) = document.to_str() {
        return Some(DocumentTarget::Path(text.to_string()));
    }
    app.document_entries()
        .into_iter()
        .find(|entry| entry.path.as_deref() == Some(document))
        .and_then(|entry| entry.id)
        .map(DocumentTarget::Id)
}

fn not_available() -> CommandOutcome {
    CommandOutcome::Disabled {
        reason: Translatable::new(ids::NOTICE_NOT_AVAILABLE),
    }
}

#[cfg(test)]
mod tests {
    use super::super::operand_handlers;
    use super::*;

    #[test]
    fn every_translated_id_has_an_operand_handler() {
        let commands =
            operand_handlers::built_in_commands().expect("no built-in id is registered twice");
        for id in TRANSLATED {
            let command = AppCommandId::new(*id).expect("catalog id");
            assert!(
                operand_handlers::operand_route(&commands, &command).is_some(),
                "{id}"
            );
        }
    }
}
