//! `bind_timing_lane document=<sheet> id=<diagram> lane=<index> [net=..]`
//! (#3522 W6): lane `lane` of the timing diagram bound to `net`, or its
//! binding removed when `net` is missing or empty. Properties ▸ Lanes and
//! nets plans the same edit (`timing/bind.rs`). See docs/CLI.md, "Timing
//! diagrams".

use std::path::Path;

use signex_engine::Command;
use signex_i18n_ids::{Translatable, ids};
use signex_types::schematic::{SchDrawing, SchTimingDiagram};
use uuid::Uuid;

use super::{AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetPlan, named, text};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::schematic::lane_bindings::{LaneChange, answer, rebound, source_lanes};
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_bind_timing_lane(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        // Without `document`, the sheet edits go to takes it.
        let sheet = match operands.get("document") {
            Some(_) => named(call)?.sheet("a placement")?,
            None => (self.edit_path()).ok_or_else(|| "no schematic is open".to_string())?,
        };
        match self.bind_on_sheet(sheet, operands) {
            Ok(plan) => Ok(CommandPlan::Sheet(plan)),
            Err(reason) => Err(PlanRefusal::OnSheet {
                sheet: sheet.to_path_buf(),
                reason: Box::new(reason),
            }),
        }
    }

    fn bind_on_sheet(
        &self,
        sheet: &Path,
        operands: &OperandValues,
    ) -> Result<SheetPlan, PlanRefusal> {
        let id = diagram_id(operands)?;
        let lane = lane_index(operands)?;
        let change = match operands.get("net") {
            Some(_) => LaneChange::Bind(text(operands, "net")?),
            None => LaneChange::Unbind,
        };
        if let LaneChange::Bind(net) = change
            && let Some(refusal) = self.unknown_net(sheet, net.trim())
        {
            return Err(PlanRefusal::Named(refusal));
        }
        Ok(self.plan_lane_binding(sheet, id, lane, change)?)
    }

    /// The edit that makes `change` to lane `lane` of the diagram `id` on
    /// the sheet at `sheet`: one `UpdateSchDrawing`.
    pub(crate) fn plan_lane_binding(
        &self,
        sheet: &Path,
        id: Uuid,
        lane: u32,
        change: LaneChange<'_>,
    ) -> Result<SheetPlan, String> {
        let plan = |commands, answer| SheetPlan {
            sheet: sheet.to_path_buf(),
            commands,
            answer,
            shown: RunShown::COMMAND,
            asked: AskedAs::Operands,
        };
        let engine = self.engines.get(sheet).ok_or("no schematic is open")?;
        let diagram = (engine.document().timing_diagrams())
            .find(|diagram| diagram.uuid == id)
            .ok_or_else(|| format!("no timing diagram {id} on this sheet"))?;
        // The source itself, not a drawing that may not have landed yet.
        let lanes = source_lanes(&diagram.source)
            .filter(|lanes| !lanes.is_empty())
            .ok_or_else(|| format!("timing diagram {id} has no lanes: its source does not read"))?;
        let (_, name) = (lanes.iter())
            .find(|(index, _)| *index == lane)
            .ok_or_else(|| format!("the diagram has no lane {lane}"))?;
        let bound = diagram.bindings.iter().find(|b| b.lane == lane);
        let net = match change {
            LaneChange::Bind(net) => Some(net),
            LaneChange::Unbind => None,
            LaneChange::KeepNet => {
                let bound = bound.ok_or_else(|| format!("lane {lane} is not bound"))?;
                Some(bound.net.as_str())
            }
        };
        let Some(bindings) = rebound(&diagram.bindings, lane, name, net) else {
            return Ok(plan(Vec::new(), answer(&diagram.bindings, false)));
        };
        // The run cannot leave the sheet as it was: `rebound` answers only a
        // difference, and a locked drawing is refused below.
        let answer = answer(&bindings, true);
        let command = Command::UpdateSchDrawing {
            drawing: SchDrawing::TimingDiagram(SchTimingDiagram {
                bindings,
                ..diagram.clone()
            }),
        };
        if let Some(reason) = engine.lock_refusal(&command) {
            return Err(reason);
        }
        Ok(plan(vec![command], answer))
    }

    /// The refusal of a net no name in scope of `sheet` holds
    /// ([`Self::lane_net_names`]): bound, the lane would stand for no net.
    /// Only once every closed sheet of the project is read, as one not read
    /// yet may name it (#3575 S4, #3626). `None` for an empty `net`, which
    /// unbinds.
    fn unknown_net(&self, sheet: &Path, net: &str) -> Option<Translatable> {
        if net.is_empty() {
            return None;
        }
        let names = self.lane_net_names(sheet);
        if names.contains(net) || !names.is_complete() {
            return None;
        }
        Some(Translatable::new(ids::TIMING_LANES_NET_UNKNOWN).arg("net", net.to_string()))
    }
}

/// The `id` operand as a diagram id.
fn diagram_id(operands: &OperandValues) -> Result<Uuid, String> {
    let id = text(operands, "id")?;
    Uuid::parse_str(id.trim())
        .map_err(|_| format!("`id` must be a timing diagram id (a uuid), got `{id}`"))
}

/// The `lane` operand: a lane index from 0, spacers counted.
fn lane_index(operands: &OperandValues) -> Result<u32, String> {
    let raw = text(operands, "lane")?;
    raw.trim()
        .parse()
        .map_err(|_| format!("`lane` must be a lane index from 0, got `{raw}`"))
}
