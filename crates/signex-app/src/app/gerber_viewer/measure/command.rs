//! `measure_gerber`: Measure by id, so the palette, the CLI and the
//! screenshot run reach every state of mockup row 193c. Answered with what
//! the viewer shows, `measure` included.

use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};

use super::state::{MeasureMode, MeasureState, Measurement, Pending};
use crate::app::command::CommandArgs;
use crate::app::gerber_viewer::view_commands::{
    Ran, answered, bool_operand, no_package, refused, text_operand,
};
use crate::app::Signex;

/// What `clear=` drops.
enum Clear {
    All,
    Selected,
}

/// `measure_gerber [on=..] [mode=point|object] [snap=..] [clear=all|selected]`.
/// Without operands Measure turns over, as M does. A `mode` starts
/// measuring unless `on=false`; `snap` sets the switch; `clear` drops every
/// measurement or the selected one, and starts nothing. Refused with
/// nothing open, or for a `mode` or `clear` it does not know.
pub(crate) fn measure_gerber(app: &mut Signex, args: &CommandArgs) -> Ran {
    let on = bool_operand(args, "on");
    let snap = bool_operand(args, "snap");
    let mode = match text_operand(args, "mode") {
        None => None,
        Some("point") => Some(MeasureMode::PointToPoint),
        Some("object") => Some(MeasureMode::ObjectToObject),
        Some(_) => return refused(Translatable::new(ids::GERBER_MEASURE_COMMAND_BAD_MODE)),
    };
    let clear = match text_operand(args, "clear") {
        None => None,
        Some("all") => Some(Clear::All),
        Some("selected") => Some(Clear::Selected),
        Some(_) => return refused(Translatable::new(ids::GERBER_MEASURE_COMMAND_BAD_CLEAR)),
    };
    let Some(open) = app.document_view.gerber_viewer.open.as_mut() else {
        return no_package();
    };
    let measure = &mut open.measure;
    let only_a_turn = mode.is_none() && snap.is_none() && clear.is_none();
    let active = match on {
        Some(on) => on,
        None if only_a_turn => !measure.active,
        None => measure.active || mode.is_some(),
    };
    if let Some(mode) = mode {
        measure.set_mode(mode);
    }
    if let Some(snap) = snap {
        measure.snap = snap;
    }
    match clear {
        Some(Clear::All) => measure.clear_all(),
        Some(Clear::Selected) => {
            measure.delete_selected();
        }
        None => {}
    }
    if active != measure.active {
        measure.set_active(active);
    }
    answered(app)
}

/// How Measure stands, as `view.measure` of the viewer's answer: on or off,
/// the mode, the snap switch, a measurement half made and each result with
/// its ends in mm and its readout.
pub(crate) fn answer(measure: &MeasureState) -> Value {
    let mode = match measure.mode {
        MeasureMode::PointToPoint => "point",
        MeasureMode::ObjectToObject => "object",
    };
    let pending = measure.pending.map(|pending| match pending {
        Pending::Point(_) => "point",
        Pending::Object(_) => "object",
    });
    let items: Vec<Value> = measure.items.iter().map(item_answer).collect();
    json!({
        "active": measure.active,
        "mode": mode,
        "snap": measure.snap,
        "pending": pending,
        "selected": measure.selected,
        "items": items,
    })
}

fn item_answer(item: &Measurement) -> Value {
    const NM_PER_MM: f64 = 1.0e6;
    let (from, to) = item.ends();
    let reading = item.reading();
    let mm = |nm: i64| nm as f64 / NM_PER_MM;
    let mut value = json!({
        "kind": match item {
            Measurement::Points { .. } => "point_to_point",
            Measurement::Objects { .. } => "object_to_object",
        },
        "from": [mm(from.x), mm(from.y)],
        "to": [mm(to.x), mm(to.y)],
        "dx_mm": mm(reading.dx()),
        "dy_mm": mm(reading.dy()),
        "distance_mm": reading.distance() / NM_PER_MM,
        "angle_deg": reading.angle_deg(),
    });
    if let Measurement::Objects { gap, centres, .. } = item {
        value["gap_mm"] = json!(gap.map(|gap| mm(gap.nm)));
        value["centre_distance_mm"] = json!(centres.map(|centres| centres.distance() / NM_PER_MM));
    }
    value
}
