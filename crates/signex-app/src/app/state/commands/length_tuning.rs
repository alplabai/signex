//! Length tuning on a named board (#2389): `tune_net_length` brings nets to
//! a target length, by default the longest of them; `tune_diff_pair`
//! lengthens the shorter net of a pair to the other's length. The nets are
//! the one `net` names, or those of the tracks `ids` names; a front end
//! with a selection fills `ids` in. The accordions are
//! `signex_engine::pcb::route::{tune_nets, tune_pair}`, kept clear of other
//! nets by the board's rules, and land as one undo step.

use std::collections::HashSet;
use std::path::Path;

use pcb_geom::{CopperItem, net_routed_length_mm, nm_to_mm};
use serde_json::Value;
use signex_commands::reply::{LengthTuningReply, TunedNet, UntunedNet, reply_data};
use signex_drc::DrcRules;
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::route::{
    Meander, PairNets, TuneRefusal, diff_pair_of, tune_nets, tune_pair,
};
use signex_i18n_ids::{MessageId, Translatable, command_ids, ids};
use signex_types::measure::is_comma_decimal;
use signex_types::object_id::IdSource as _;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit, refuse_read_only};
use super::board_rooms::text;
use super::board_tools::refuse_unknown;
use super::{CommandCall, CommandPlan, PlanRefusal, targets};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// The refusal of a call that names both a net and tracks.
pub(super) const NET_AND_TRACKS: &str =
    "name the nets with `net` or their tracks with `ids`, not both";
pub(super) const NOT_ONE_PAIR: &str = "the tracks are not the tracks of one differential pair";

/// The commands of a tuning, the nets they lengthen, the length those
/// reach, and each net left as it was with the reason.
struct Tuning {
    commands: Vec<BoardCommand>,
    nets: Vec<u32>,
    length_mm: f64,
    skipped: Vec<(u32, TuneRefusal)>,
}

impl DocumentState {
    /// `tune_net_length document=.. (net=? | ids=<tracks>) value=?`.
    pub(super) fn plan_tune_net_length(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let target = text(operands, "value").map(target_length).transpose()?;
        let nets = named_nets(board, operands)?;
        if nets.is_empty() {
            let reason = "name a net with `net`, or select a track of each net";
            return Err(reason.to_string().into());
        }
        refuse_read_only(board)?;
        let (rules, _) = self.board_design_rules(&path, board)?;
        let tuning = tuned_nets(board, &rules, &nets, target, || (&call.ids).next_id())
            .map_err(|why| why.to_string())?;
        let label = command_ids::CMD_MENU_TUNE_NET_LENGTH;
        plan_tuning(&path, board, tuning, label)
    }

    /// `tune_diff_pair document=.. (net=? | ids=<tracks>)`: the pair the
    /// named net, or every named track, belongs to.
    pub(super) fn plan_tune_diff_pair(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let nets = named_nets(board, operands)?;
        let Some(&net) = nets.first() else {
            let reason = "name a net of the pair with `net`, or select one of its tracks";
            return Err(reason.to_string().into());
        };
        refuse_read_only(board)?;
        let (rules, classes) = self.board_design_rules(&path, board)?;
        let pair = diff_pair_of(board, &classes, net).ok_or_else(|| no_pair(board, net))?;
        if nets.iter().any(|net| !pair.nets().contains(net)) {
            return Err(NOT_ONE_PAIR.to_string().into());
        }
        let tuning = tuned_pair(board, &rules, pair, || (&call.ids).next_id())
            .map_err(|why| why.to_string())?;
        let label = command_ids::CMD_MENU_TUNE_DIFF_PAIR;
        plan_tuning(&path, board, tuning, label)
    }
}

/// `value` as a length in mm: a positive finite number, `mm` optional. A
/// comma is refused with its own reason (#2182).
fn target_length(raw: &str) -> Result<f64, PlanRefusal> {
    if is_comma_decimal(raw) {
        let reason = Translatable::new(ids::COMMAND_OPERAND_COMMA_DECIMAL)
            .arg("operand", "value".to_string())
            .arg("got", raw.to_string());
        return Err(PlanRefusal::Named(reason));
    }
    (raw.trim_end_matches("mm").trim().parse::<f64>().ok())
        .filter(|mm| mm.is_finite() && *mm > 0.0)
        .ok_or_else(|| format!("`value` is a length in mm above zero, not `{raw}`").into())
}

/// The nets the call names, each once: the one called `net`, or those of
/// the tracks in `ids`, in board order. Empty when it names neither.
fn named_nets(board: &PcbBoard, operands: &OperandValues) -> Result<Vec<u32>, PlanRefusal> {
    let tracks = targets(operands);
    match text(operands, "net") {
        Some(_) if !tracks.is_empty() => Err(NET_AND_TRACKS.to_string().into()),
        Some(name) => Ok(vec![net_called(board, name)?]),
        None => nets_of_tracks(board, tracks),
    }
}

pub(super) fn net_called(board: &PcbBoard, name: &str) -> Result<u32, String> {
    (board.nets.iter())
        .find(|net| net.name == name && net.number != 0)
        .map(|net| net.number)
        .ok_or_else(|| format!("the board has no net called `{name}`"))
}

/// Refused whole when an id is no track of the board, or a track is on no
/// net.
fn nets_of_tracks(board: &PcbBoard, tracks: &[Uuid]) -> Result<Vec<u32>, PlanRefusal> {
    let on_board: HashSet<Uuid> = board.segments.iter().map(|s| s.uuid).collect();
    refuse_unknown(tracks, |id| on_board.contains(&id))?;
    let named: HashSet<Uuid> = tracks.iter().copied().collect();
    let mut nets = Vec::new();
    for segment in (board.segments.iter()).filter(|s| named.contains(&s.uuid)) {
        if segment.net == 0 {
            return Err(TuneRefusal::NoNet.to_string().into());
        }
        if !nets.contains(&segment.net) {
            nets.push(segment.net);
        }
    }
    Ok(nets)
}

fn no_pair(board: &PcbBoard, net: u32) -> PlanRefusal {
    let reason = Translatable::new(ids::PCB_ROUTE_NO_PAIR).arg("net", net_name(board, net));
    PlanRefusal::Named(reason)
}

/// The name of `net` on `board`, else its number.
pub(super) fn net_name(board: &PcbBoard, net: u32) -> String {
    (board.nets.iter())
        .find(|n| n.number == net)
        .map_or_else(|| net.to_string(), |n| n.name.clone())
}

/// The widest track of `nets`: what their accordion is made for.
fn widest_track_mm(board: &PcbBoard, nets: &[u32]) -> f64 {
    (board.segments.iter())
        .filter(|s| nets.contains(&s.net))
        .map(|s| s.width.abs())
        .fold(0.0, f64::max)
}

/// `nets` brought to `target` mm, else to the longest of them.
fn tuned_nets(
    board: &PcbBoard,
    rules: &DrcRules,
    nets: &[u32],
    target: Option<f64>,
    ids: impl FnMut() -> Uuid,
) -> Result<Tuning, TuneRefusal> {
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let meander = Meander::for_tracks(
        &clearance,
        rules.widest_clearance(),
        widest_track_mm(board, nets),
        nm_to_mm(rules.clearance),
    );
    let length_mm = target.unwrap_or_else(|| {
        (nets.iter())
            .filter_map(|&net| net_routed_length_mm(board, net))
            .fold(0.0, f64::max)
    });
    let done = tune_nets(board, nets, length_mm, &meander, ids)?;
    let left = |net: u32| done.skipped.iter().any(|(n, _)| *n == net);
    Ok(Tuning {
        nets: nets.iter().copied().filter(|net| !left(*net)).collect(),
        commands: done.commands,
        length_mm,
        skipped: done.skipped,
    })
}

/// The shorter net of `pair` brought to the length of the other.
fn tuned_pair(
    board: &PcbBoard,
    rules: &DrcRules,
    pair: PairNets,
    ids: impl FnMut() -> Uuid,
) -> Result<Tuning, TuneRefusal> {
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let meander = Meander::for_tracks(
        &clearance,
        rules.widest_clearance(),
        widest_track_mm(board, &pair.nets()),
        nm_to_mm(rules.clearance),
    );
    let (commands, done) = tune_pair(board, pair, &meander, ids)?;
    Ok(Tuning {
        commands,
        nets: vec![done.net],
        length_mm: done.length_mm,
        skipped: Vec::new(),
    })
}

/// The plan of `tuning` in an undo step named `label`, answered with the
/// lengths the run left.
fn plan_tuning(
    path: &Path,
    board: &PcbBoard,
    tuning: Tuning,
    label: MessageId,
) -> Result<CommandPlan, PlanRefusal> {
    let Tuning {
        commands,
        nets,
        length_mm,
        skipped,
    } = tuning;
    let answer = BoardAnswer::read(move |path, engine, _| {
        let reply = tuning_reply(path, engine.board(), &nets, length_mm, &skipped);
        reply_data(&reply).unwrap_or(Value::Null)
    });
    labelled_edit(path, board, commands, label, answer)
}

fn tuning_reply(
    path: &Path,
    board: &PcbBoard,
    nets: &[u32],
    target_mm: f64,
    skipped: &[(u32, TuneRefusal)],
) -> LengthTuningReply {
    let tuned = |&net: &u32| TunedNet {
        net: (board.nets.iter().find(|n| n.number == net))
            .map(|n| n.name.clone())
            .unwrap_or_default(),
        length_mm: net_routed_length_mm(board, net),
    };
    let untuned = |(net, why): &(u32, TuneRefusal)| UntunedNet {
        net: net_name(board, *net),
        reason: why.to_string(),
        long_enough: matches!(why, TuneRefusal::LongEnough { .. }),
    };
    LengthTuningReply {
        document: path.display().to_string(),
        target_mm,
        nets: nets.iter().map(tuned).collect(),
        skipped: skipped.iter().map(untuned).collect(),
    }
}

#[cfg(test)]
#[path = "length_tuning_tests.rs"]
mod tests;
