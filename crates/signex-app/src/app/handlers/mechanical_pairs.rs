//! `set_mechanical_pair` (#4331): pair two mechanical layers of a named
//! board, or clear a layer's pair, as one board undo step
//! (`signex_engine::pcb::mechanical_pairs`). The pairs are what a footprint's
//! graphics swap between when it changes side (`pcb_geom::flip_footprint`).
//! There is no panel for them yet; this command is their only surface.

use std::path::Path;

use iced::Task;
use serde_json::Value;
use signex_commands::reply::{MechanicalPairPart, MechanicalPairsReply, reply_data};
use signex_engine::pcb::mechanical_pairs;
use signex_i18n::{ids, t};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{MechanicalLayer, PcbLayer};
use signex_types::pcb_mechanical_pairs::MechanicalPairs;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::pcb_tune::{outcome, text_operand};
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, Signex};

/// `set_mechanical_pair document=<board> layer=<n> [partner=<n>]`: pair
/// `layer` with `partner`, or without `partner` clear the pair `layer` is
/// in. A layer already in another pair, or a pair of one layer, is refused
/// with nothing changed. Answers the board's pairs as they are now.
pub(crate) fn set_mechanical_pair(
    app: &mut Signex,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    outcome(set_answer(app, args))
}

fn set_answer(app: &mut Signex, args: &CommandArgs) -> Result<Value, String> {
    let path = app.named_output_board(args)?;
    let layer = mechanical_operand(args, "layer")?.ok_or("name the layer with `layer`")?;
    let partner = mechanical_operand(args, "partner")?;
    let left = app.edit_mechanical_pairs(&path, |pairs| match partner {
        Some(partner) => pairs.with_pair(layer, partner).map_err(|r| r.to_string()),
        None => Ok(pairs.without(layer)),
    })?;
    let pairs = app
        .document_state
        .pcb_board(&path)
        .map(|board| board.options.mechanical_pairs.clone())
        .unwrap_or_default();
    log_parts_left(app, &left);
    let reply = MechanicalPairsReply::new(path.display().to_string(), &pairs);
    reply_data(&reply.with_bottom_parts_left(left))
}

/// One Messages line naming the bottom parts a pair change left alone, so
/// the person sees them as the answer names them; none when there are none.
fn log_parts_left(app: &Signex, left: &[MechanicalPairPart]) {
    if left.is_empty() {
        return;
    }
    let parts: Vec<&str> = left.iter().map(|part| part.reference.as_str()).collect();
    let line = t!(
        app.ui_state.i18n,
        ids::PCB_BOARD_MECHANICAL_PAIRS_LEFT,
        "parts" => parts.join(", ")
    );
    crate::diagnostics::log_worded_warning(line.into_string());
}

/// The mechanical layer the operand `name` gives, as a number (`13`) or a
/// layer name (`Mechanical13`); `None` when it is not given.
fn mechanical_operand(args: &CommandArgs, name: &str) -> Result<Option<MechanicalLayer>, String> {
    let Some(text) = text_operand(args, name) else {
        return Ok(None);
    };
    let by_number = text.parse::<u8>().ok().and_then(MechanicalLayer::new);
    let by_name = || match parse_pcb_layer(text) {
        Some(PcbLayer::Mechanical(layer)) => Some(layer),
        _ => None,
    };
    by_number.or_else(by_name).map(Some).ok_or_else(|| {
        let max = MechanicalLayer::MAX;
        format!("`{name}` is a mechanical layer, 1 to {max} or Mechanical1 to Mechanical{max}, not `{text}`")
    })
}

impl Signex {
    /// The pairs `edit` makes from those of the board at `path`, landed as
    /// one undo step (`signex_engine::pcb::mechanical_pairs`); nothing when
    /// they are the same. Parts already on the bottom are left alone; the
    /// answer names those with a drawing on a layer whose partner changed.
    pub(crate) fn edit_mechanical_pairs(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&MechanicalPairs) -> Result<MechanicalPairs, String>,
    ) -> Result<Vec<MechanicalPairPart>, String> {
        edit_mechanical_pairs(self, path, edit)
    }
}

fn edit_mechanical_pairs(
    app: &mut Signex,
    path: &Path,
    edit: impl FnOnce(&MechanicalPairs) -> Result<MechanicalPairs, String>,
) -> Result<Vec<MechanicalPairPart>, String> {
    let Some(engine) = app.document_state.board_engine(path) else {
        return Err(crate::app::BoardEditError::NotLoaded(path.to_path_buf()).to_string());
    };
    let board = engine.board();
    if board.unknown.newer_minor_source.is_some() {
        return Err(t!(app.ui_state.i18n, ids::PCB_PRIM_READ_ONLY).into_string());
    }
    let pairs = edit(&board.options.mechanical_pairs)?;
    let left = parts_left(board, &pairs);
    let commands = mechanical_pairs::set_mechanical_pairs(board, pairs);
    if commands.is_empty() {
        return Ok(Vec::new());
    }
    let revision = engine.revision();
    let label = t!(app.ui_state.i18n, ids::PCB_BOARD_OPTIONS_UNDO).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: revision,
    };
    app.execute_board_commands(path, commands, Some(step))
        .map(|_| left)
        .map_err(|error| error.to_string())
}

/// The bottom parts of `board` that setting `pairs` leaves on a layer
/// whose partner changed, as the answer names them.
fn parts_left(board: &PcbBoard, pairs: &MechanicalPairs) -> Vec<MechanicalPairPart> {
    (mechanical_pairs::bottom_parts_on_new_pairs(board, pairs).into_iter())
        .map(|footprint| MechanicalPairPart {
            id: footprint.uuid.to_string(),
            reference: footprint.reference.clone(),
        })
        .collect()
}
