//! Binding a timing lane to a net (#3522 W6, mockup #m231 "Lanes and
//! nets", Q-S4): a pick from the lane's net list, `bind_timing_lane`, and
//! Keep for <new name>. Each is one `UpdateSchDrawing`, one undo step. A
//! binding is keyed by the lane's index and its name when bound; picking a
//! net again or Keep for records the lane's name now, at the same index.
//! Picking "auto" or "no net" removes the binding.

use serde_json::{Value, json};
use signex_types::schematic::{LaneBinding, SchDrawing, SchTimingDiagram};
use uuid::Uuid;

use super::lanes::lanes_of;
use super::scale::timing_diagram_in;
use crate::app::Signex;
use crate::app::mutation_gateway::MutationOutcome;

/// What happened in Properties ▸ Lanes and nets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimingLaneMsg {
    /// The net list of `lane` was opened, or closed when it was open.
    PickToggled { diagram: Uuid, lane: u32 },
    /// The open net list was closed without a pick.
    PickClosed,
    /// A net was picked for `lane`; `None` is "auto" / "no net", which
    /// removes the binding.
    NetPicked {
        diagram: Uuid,
        lane: u32,
        net: Option<String>,
    },
    /// Keep for <new name>: the stale binding of `lane` records the lane's
    /// name now.
    NameKept { diagram: Uuid, lane: u32 },
}

/// `bindings` with `lane` bound to `net` under `name`, or unbound for
/// `None`; `None` when nothing changes.
pub(crate) fn rebound(
    bindings: &[LaneBinding],
    lane: u32,
    name: &str,
    net: Option<&str>,
) -> Option<Vec<LaneBinding>> {
    let mut out: Vec<LaneBinding> = bindings.to_vec();
    let at = out.iter().position(|b| b.lane == lane);
    match (net.map(str::trim).filter(|n| !n.is_empty()), at) {
        (None, None) => return None,
        (None, Some(i)) => {
            out.remove(i);
        }
        (Some(net), Some(i)) => {
            let b = &mut out[i];
            if b.net == net && b.lane_name == name {
                return None;
            }
            b.net = net.to_string();
            b.lane_name = name.to_string();
        }
        (Some(net), None) => {
            out.push(LaneBinding {
                lane,
                lane_name: name.to_string(),
                net: net.to_string(),
                unknown: Default::default(),
            });
            out.sort_by_key(|b| b.lane);
        }
    }
    Some(out)
}

impl Signex {
    /// Route a Lanes and nets message.
    pub(crate) fn timing_lane_msg(&mut self, msg: TimingLaneMsg) {
        timing_lane_msg(self, msg)
    }

    /// The lanes of the diagram `id` on the sheet the edit acts on.
    fn edit_target_diagram(
        &self,
        id: Uuid,
    ) -> Result<(SchTimingDiagram, Vec<(u32, String)>), String> {
        edit_target_diagram(self, id)
    }

    /// Bind lane `lane` of the diagram `id` to `net`, or unbind it for
    /// `None` or an empty name: one edit, answered with the bindings.
    pub(crate) fn bind_timing_lane(
        &mut self,
        id: Uuid,
        lane: u32,
        net: Option<&str>,
    ) -> Result<Value, String> {
        bind_timing_lane(self, id, lane, net)
    }

    /// Keep for <new name>: the binding of `lane` records the lane's name
    /// now, on the same net.
    pub(crate) fn keep_timing_lane_name(&mut self, id: Uuid, lane: u32) -> Result<Value, String> {
        keep_timing_lane_name(self, id, lane)
    }

    fn commit_bindings(
        &mut self,
        diagram: &SchTimingDiagram,
        bindings: Vec<LaneBinding>,
    ) -> Result<Value, String> {
        commit_bindings(self, diagram, bindings)
    }
}

fn timing_lane_msg(app: &mut Signex, msg: TimingLaneMsg) {
    // The list is open on the sheet in view: a copied sheet holds the
    // same diagram ids.
    let sheet = app.document_state.active_path.clone();
    let timing = &mut app.ui_state.timing;
    match msg {
        TimingLaneMsg::PickToggled { diagram, lane } => {
            let open = sheet.map(|sheet| (sheet, diagram, lane));
            timing.lane_pick = if timing.lane_pick == open { None } else { open };
        }
        TimingLaneMsg::PickClosed => timing.lane_pick = None,
        TimingLaneMsg::NetPicked { diagram, lane, net } => {
            timing.lane_pick = None;
            report(app.bind_timing_lane(diagram, lane, net.as_deref()));
        }
        TimingLaneMsg::NameKept { diagram, lane } => {
            report(app.keep_timing_lane_name(diagram, lane));
        }
    }
}

fn edit_target_diagram(
    app: &Signex,
    id: Uuid,
) -> Result<(SchTimingDiagram, Vec<(u32, String)>), String> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?;
    let diagram = timing_diagram_in(engine.document(), id)
        .ok_or_else(|| format!("no timing diagram {id} on this sheet"))?
        .clone();
    // The source itself, not a drawing that may not have landed yet.
    let lanes = lanes_of(&diagram, None);
    if lanes.is_empty() {
        return Err(format!(
            "timing diagram {id} has no lanes: its source does not read"
        ));
    }
    Ok((diagram, lanes))
}

fn bind_timing_lane(
    app: &mut Signex,
    id: Uuid,
    lane: u32,
    net: Option<&str>,
) -> Result<Value, String> {
    let (diagram, lanes) = app.edit_target_diagram(id)?;
    let name = lane_name(&lanes, lane)?;
    let Some(bindings) = rebound(&diagram.bindings, lane, &name, net) else {
        return Ok(answer(&diagram.bindings, false));
    };
    app.commit_bindings(&diagram, bindings)
}

fn keep_timing_lane_name(app: &mut Signex, id: Uuid, lane: u32) -> Result<Value, String> {
    let (diagram, lanes) = app.edit_target_diagram(id)?;
    let name = lane_name(&lanes, lane)?;
    let net = diagram
        .bindings
        .iter()
        .find(|b| b.lane == lane)
        .map(|b| b.net.clone())
        .ok_or_else(|| format!("lane {lane} is not bound"))?;
    match rebound(&diagram.bindings, lane, &name, Some(&net)) {
        Some(bindings) => app.commit_bindings(&diagram, bindings),
        None => Ok(answer(&diagram.bindings, false)),
    }
}

fn commit_bindings(
    app: &mut Signex,
    diagram: &SchTimingDiagram,
    bindings: Vec<LaneBinding>,
) -> Result<Value, String> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?;
    let command = signex_engine::Command::UpdateSchDrawing {
        drawing: SchDrawing::TimingDiagram(SchTimingDiagram {
            bindings: bindings.clone(),
            ..diagram.clone()
        }),
    };
    if let Some(reason) = engine.lock_refusal(&command) {
        return Err(reason);
    }
    let (outcome, reason) = app.apply_engine_commands_reporting(vec![command], true, true);
    match outcome {
        MutationOutcome::Changed => Ok(answer(&bindings, true)),
        MutationOutcome::Unchanged => Ok(answer(&bindings, false)),
        MutationOutcome::Failed => {
            Err(reason.unwrap_or_else(|| "the engine refused the edit".to_string()))
        }
    }
}

/// A refused edit is said in Messages.
fn report(outcome: Result<Value, String>) {
    if let Err(reason) = outcome {
        crate::diagnostics::log_warning(reason);
    }
}

/// The name of lane `lane`; a lane the diagram does not have is refused.
fn lane_name(lanes: &[(u32, String)], lane: u32) -> Result<String, String> {
    lanes
        .iter()
        .find(|(index, _)| *index == lane)
        .map(|(_, name)| name.clone())
        .ok_or_else(|| format!("the diagram has no lane {lane}"))
}

/// The answer of `bind_timing_lane`: the bindings after it, and whether
/// the sheet changed.
fn answer(bindings: &[LaneBinding], changed: bool) -> Value {
    json!({
        "changed": changed,
        "bindings": bindings
            .iter()
            .map(|b| json!({ "lane": b.lane, "lane_name": b.lane_name, "net": b.net }))
            .collect::<Vec<_>>(),
    })
}
