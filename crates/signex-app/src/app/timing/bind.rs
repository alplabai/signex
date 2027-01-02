//! Binding a timing lane to a net (#3522 W6, mockup #m231 "Lanes and
//! nets", Q-S4): a pick from the lane's net list, and Keep for <new name>.
//! The core plans each as it plans `bind_timing_lane`
//! (`state/commands/timing_lanes.rs`): one `UpdateSchDrawing`, one undo
//! step. Picking "auto" or "no net" removes the binding.

use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{Planned, run_from_row};
use crate::app::core::schematic::lane_bindings::LaneChange;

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

impl Signex {
    /// Route a Lanes and nets message.
    pub(crate) fn timing_lane_msg(&mut self, msg: TimingLaneMsg) {
        timing_lane_msg(self, msg)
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
            let change = net.as_deref().map_or(LaneChange::Unbind, LaneChange::Bind);
            report(change_lane(app, diagram, lane, change));
        }
        TimingLaneMsg::NameKept { diagram, lane } => {
            report(change_lane(app, diagram, lane, LaneChange::KeepNet));
        }
    }
}

/// Make `change` to lane `lane` of the diagram `id` on the sheet in view,
/// whose lane list is open. One that changes nothing asks and says nothing.
fn change_lane(
    app: &mut Signex,
    id: Uuid,
    lane: u32,
    change: LaneChange<'_>,
) -> Result<(), String> {
    let state = &app.document_state;
    let sheet = app.sheet_in_view().ok_or("no schematic is open")?;
    let commands = (state.plan_lane_binding(sheet, id, lane, change)?).commands;
    if commands.is_empty() {
        return Ok(());
    }
    let planned = Planned {
        commands,
        kept: (),
        step: None,
    };
    run_from_row(app, planned).map(|_| ())
}

/// A refused edit is said in Messages.
fn report(outcome: Result<(), String>) {
    if let Err(reason) = outcome {
        crate::diagnostics::log_warning(reason);
    }
}
