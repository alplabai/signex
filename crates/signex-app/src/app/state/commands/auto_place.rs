//! Auto Place in Rooms (#2941): each room's unlocked
//! parts placed inside it by the weighted priorities
//! (`signex_engine::pcb::rooms::auto_place`), as one undo step, or only
//! reported with `dry_run=true`. Placement only: nothing is routed. See
//! `docs/CLI.md`, "Rooms and placement".
//!
//! Known debt (#665): the placer runs synchronously in `update`, here and
//! from the palette (`rooms/tool.rs`). Moving it to a worker as `fix_drc`
//! does means answering the palette run when the plan lands; see
//! `docs/DECISIONS.md`, 2026-11-26, "Auto Place in Rooms runs in update".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::rooms::auto_place::{
    self as placer, AutoPlaceOptions, AutoPlacePlan, NotPlacedReason, PartRoles, Priority, Scores,
    Weights,
};
use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::board_rooms::{document_of, named_room, refused_why, room_step, text};
use super::footprints::footprint_by_designator;
use super::room_answer::point;
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::queries::flag;

/// `U3:hot,U5:quiet`: the roles each named part plays in this run, in the
/// words of the `Placement` property (`quiet` is `sensitive`). A part named
/// twice plays both. The board's properties are not read or written.
fn marks_of(
    docs: &DocumentState,
    path: &Path,
    list: &str,
) -> Result<Vec<(Uuid, PartRoles)>, Translatable> {
    let bad = |why: String| Translatable::new(ids::ROOMS_BAD_MARKS).arg("why", why);
    let mut marks: Vec<(Uuid, PartRoles)> = Vec::new();
    for part in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((name, word)) = part.split_once(':') else {
            return Err(bad(format!("`{part}` is not <designator>:<role>")));
        };
        let word = word.trim().to_ascii_lowercase();
        let role = if word == "quiet" {
            "sensitive"
        } else {
            word.as_str()
        };
        let id = footprint_by_designator(docs, path, name.trim()).map_err(bad)?;
        let at = marks.iter().position(|(marked, _)| *marked == id);
        let at = at.unwrap_or_else(|| {
            marks.push((id, PartRoles::default()));
            marks.len() - 1
        });
        if !marks[at].1.set(role) {
            return Err(bad(format!(
                "`{word}` is not a role (hot, heat_sensitive, noisy, sensitive or quiet, connector)"
            )));
        }
    }
    Ok(marks)
}

/// The roles of a mark by their `Placement` words.
fn role_words(roles: &PartRoles) -> Vec<&'static str> {
    let flags = [
        (roles.hot, "hot"),
        (roles.heat_sensitive, "heat_sensitive"),
        (roles.noisy, "noisy"),
        (roles.sensitive, "sensitive"),
        (roles.connector, "connector"),
    ];
    flags
        .into_iter()
        .filter_map(|(on, word)| on.then_some(word))
        .collect()
}

/// The options the operands give, over the defaults.
fn options_of(
    docs: &DocumentState,
    path: &Path,
    board: &PcbBoard,
    operands: &OperandValues,
) -> Result<AutoPlaceOptions, Translatable> {
    let mut options = AutoPlaceOptions::default();
    if board.rooms.is_empty() {
        return Err(Translatable::new(ids::ROOMS_NO_ROOMS));
    }
    if let Some(list) = text(operands, "rooms") {
        options.rooms = list
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| named_room(board, name).map(|r| r.uuid))
            .collect::<Result<Vec<Uuid>, _>>()?;
    }
    if let Some(weights) = text(operands, "weights") {
        options.weights = Weights::parse(weights)
            .map_err(|why| Translatable::new(ids::ROOMS_BAD_WEIGHTS).arg("why", why))?;
    }
    if let Some(OperandValue::Length(mm)) = operands.get("thermal_gap") {
        options.gaps.thermal_mm = *mm;
    }
    if let Some(OperandValue::Length(mm)) = operands.get("separation_gap") {
        options.gaps.separation_mm = *mm;
    }
    if let Some(list) = text(operands, "marks") {
        options.marks = marks_of(docs, path, list)?;
    }
    Ok(options)
}

fn per_priority(of: impl Fn(Priority) -> f64) -> Value {
    let map: serde_json::Map<String, Value> = Priority::ALL
        .into_iter()
        .map(|p| (p.token().to_string(), json!(of(p))))
        .collect();
    Value::Object(map)
}

fn scores(s: &Scores) -> Value {
    per_priority(|p| s.of(p))
}

/// The plan as the command answers it.
fn answer_of(
    board: &PcbBoard,
    plan: &AutoPlacePlan,
    options: &AutoPlaceOptions,
    dry_run: bool,
) -> Value {
    let moved: Vec<Value> = plan
        .moves
        .iter()
        .map(|m| {
            json!({
                "id": m.footprint.to_string(),
                "designator": m.designator,
                "room": m.room,
                "from": point(board, m.from),
                "to": point(board, m.to),
                "rotation": m.rotation,
                "side": if m.bottom { "bottom" } else { "top" },
            })
        })
        .collect();
    let not_placed: Vec<Value> = plan
        .not_placed
        .iter()
        .map(|n| {
            let reason = match n.reason {
                NotPlacedReason::NoSpace => "no_space",
                NotPlacedReason::Unreadable => "unreadable",
            };
            json!({
                "id": n.footprint.to_string(),
                "designator": n.designator,
                "room": n.room,
                "reason": reason,
            })
        })
        .collect();
    let marks: Vec<Value> = options
        .marks
        .iter()
        .filter_map(|(id, roles)| {
            let fp = board.footprints.iter().find(|fp| fp.uuid == *id)?;
            Some(json!({
                "id": id.to_string(),
                "designator": fp.reference,
                "roles": role_words(roles),
            }))
        })
        .collect();
    json!({
        "dry_run": dry_run,
        "rooms": plan.rooms,
        "weights": per_priority(|p| options.weights.of(p)),
        "marks": marks,
        "gaps_mm": {
            "thermal": options.gaps.thermal_mm,
            "separation": options.gaps.separation_mm,
        },
        "moved": moved,
        "not_placed": not_placed,
        "score": {"before": scores(&plan.before), "after": scores(&plan.after)},
    })
}

impl DocumentState {
    /// `auto_place document=.. rooms=? weights=? thermal_gap=?
    /// separation_gap=? marks=? dry_run=?`: the placement as one undo step,
    /// answered with each part moved, the parts that stayed and the score per
    /// priority before and after. With `dry_run=true` nothing changes.
    /// `marks` name parts' roles for this run only; no part's properties are
    /// written.
    pub(super) fn plan_auto_place(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands).map_err(refused_why)?;
        let options = options_of(self, &path, board, operands).map_err(PlanRefusal::Named)?;
        let dry_run = flag(operands, "dry_run").unwrap_or(false);
        let plan = placer::auto_place(board, &options);
        let mut answer = answer_of(board, &plan, &options, dry_run);
        answer["document"] = json!(document_of(&path));
        let commands = if dry_run || plan.moves.is_empty() {
            Vec::new()
        } else {
            plan.commands()
        };
        Ok(room_step(
            path,
            commands,
            ids::ROOMS_UNDO_AUTO_PLACE,
            answer,
        ))
    }
}
