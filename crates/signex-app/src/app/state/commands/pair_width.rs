//! `set_diff_pair_width` on a named board (#2585): the tracks of a
//! differential pair take one width, as one undo step. They are every track
//! of the pair `net` belongs to, or the tracks `ids` names and the tracks
//! coupled to them; a front end with a selection fills `ids` in. The Track
//! panel's Width reaches the same tracks ([`pair_reach`]).

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::primitive_edit::{TrackEdit, track_edit_command};
use signex_engine::pcb::route::{PairNets, diff_pair_of, pair_name, shared_gap_mm, with_partners};
use signex_i18n_ids::ids;
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Segment};
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit, refuse_read_only};
use super::board_rooms::text;
use super::board_tools::{is_track, refuse_unknown};
use super::length_tuning::{NET_AND_TRACKS, NOT_ONE_PAIR, net_called, net_name};
use super::{CommandCall, CommandPlan, PlanRefusal, targets};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    /// `set_diff_pair_width document=.. (net=? | ids=<tracks>) width=<mm>`.
    /// The answer names the pair, its nets, the width, the tracks it
    /// reached and the gap now.
    pub(super) fn plan_set_diff_pair_width(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let width = width_mm(operands)?;
        let classes = self.net_classes_of_board(&path);
        let tracks = named_tracks(board, classes, operands)?;
        if tracks.is_empty() {
            let reason = "name a net of the pair with `net`, or select its tracks";
            return Err(reason.to_string().into());
        }
        let (pair, reach) =
            pair_reach(board, classes, &tracks).ok_or_else(|| NOT_ONE_PAIR.to_string())?;
        refuse_read_only(board)?;
        let command = track_edit_command(board, &reach, TrackEdit::Width(width))
            .map_err(|refusal| refusal.to_string())?;
        let answer = BoardAnswer::read(move |path, engine, _| {
            widened_json(path, engine.board(), pair, &reach, width)
        });
        labelled_edit(&path, board, command, ids::PCB_PRIM_WIDTH, answer)
    }
}

/// `width` as a length in mm: a positive finite number, `mm` optional.
fn width_mm(operands: &OperandValues) -> Result<f64, String> {
    let raw = text(operands, "width").ok_or("name the width in mm with `width`")?;
    (raw.trim_end_matches("mm").trim().parse::<f64>().ok())
        .filter(|mm| mm.is_finite() && *mm > 0.0)
        .ok_or_else(|| format!("`width` is a length in mm above zero, not `{raw}`"))
}

/// The tracks the call names: every one of the pair of `net`, or those of
/// `ids`. Empty when it names neither.
fn named_tracks(
    board: &PcbBoard,
    classes: &[NetClass],
    operands: &OperandValues,
) -> Result<Vec<Uuid>, PlanRefusal> {
    let tracks = targets(operands);
    match text(operands, "net") {
        Some(_) if !tracks.is_empty() => Err(NET_AND_TRACKS.to_string().into()),
        Some(name) => {
            let pair = diff_pair_of(board, classes, net_called(board, name)?)
                .ok_or_else(|| format!("`{name}` is in no differential pair"))?;
            let of_pair = (board.segments.iter()).filter(|s| pair.nets().contains(&s.net));
            Ok(of_pair.map(|s| s.uuid).collect())
        }
        None => {
            refuse_unknown(tracks, |id| is_track(board, id))?;
            Ok(tracks.to_vec())
        }
    }
}

/// The pair every one of `tracks` belongs to; `None` when one is on no
/// pair's net or they span two pairs.
pub(crate) fn pair_of_tracks(
    board: &PcbBoard,
    classes: &[NetClass],
    tracks: &[&Segment],
) -> Option<PairNets> {
    let first = tracks.first()?;
    let pair = diff_pair_of(board, classes, first.net)?;
    tracks
        .iter()
        .all(|s| pair.nets().contains(&s.net))
        .then_some(pair)
}

/// The pair of `tracks` and the tracks an edit of them reaches (theirs and
/// their partners).
pub(crate) fn pair_reach(
    board: &PcbBoard,
    classes: &[NetClass],
    tracks: &[Uuid],
) -> Option<(PairNets, Vec<Uuid>)> {
    let segments: Vec<&Segment> = (board.segments.iter())
        .filter(|s| tracks.contains(&s.uuid))
        .collect();
    let pair = pair_of_tracks(board, classes, &segments)?;
    Some((pair, with_partners(board, pair, tracks)))
}

/// The names of the positive and the negative net of `pair`.
pub(crate) fn pair_net_names(board: &PcbBoard, pair: PairNets) -> (String, String) {
    (
        net_name(board, pair.positive),
        net_name(board, pair.negative),
    )
}

fn widened_json(
    path: &Path,
    board: &PcbBoard,
    pair: PairNets,
    tracks: &[Uuid],
    width_mm: f64,
) -> Value {
    let (positive, negative) = pair_net_names(board, pair);
    json!({
        "document": path.display().to_string(),
        "pair": pair_name(&positive, &negative),
        "positive": positive,
        "negative": negative,
        "width_mm": width_mm,
        "tracks": tracks.iter().map(Uuid::to_string).collect::<Vec<_>>(),
        "gap_mm": shared_gap_mm(board, pair, tracks),
    })
}
