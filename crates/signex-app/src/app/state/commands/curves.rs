//! The curve drawings (#1267): `draw_ellipse center=x,y radius_x=..
//! radius_y=..`, `draw_elliptical_arc center=x,y radius_x=.. radius_y=..
//! start_angle=.. end_angle=..` and `draw_round_rectangle start=x,y end=x,y
//! [corner_radius=..]`. A point is refused off the grid as for any placement;
//! radii and angles are taken as given. Width and fill come from the project
//! defaults, never the pre-placement form (#2326).

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{CurveShape, FillType, SchCurve, SchDrawing};
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::{AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_draw_ellipse(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_curve(call, operands, |sheet| {
            Ok(CurveShape::Ellipse {
                center: self.grid_point(call, sheet, operands, "center")?,
                radius_x: length(operands, "radius_x")?,
                radius_y: length(operands, "radius_y")?,
            })
        })
    }

    /// Counter-clockwise from the start angle.
    pub(super) fn plan_draw_elliptical_arc(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_curve(call, operands, |sheet| {
            Ok(CurveShape::EllipticalArc {
                center: self.grid_point(call, sheet, operands, "center")?,
                radius_x: length(operands, "radius_x")?,
                radius_y: length(operands, "radius_y")?,
                start_deg: angle(operands, "start_angle")?,
                end_deg: angle(operands, "end_angle")?,
            })
        })
    }

    pub(super) fn plan_draw_round_rectangle(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_curve(call, operands, |sheet| {
            let start = self.grid_point(call, sheet, operands, "start")?;
            let end = self.grid_point(call, sheet, operands, "end")?;
            let mut shape = CurveShape::round_rect(start, end);
            if let Some(OperandValue::Length(asked)) = operands.get("corner_radius") {
                if let CurveShape::RoundRect { corner_radius, .. } = &mut shape {
                    *corner_radius = *asked;
                }
                shape.clamp_corner_radius();
            }
            Ok(shape)
        })
    }

    /// Place the curve `shape` reads from the operands with the project's
    /// shape width and fill, answering its id and kind; refused when it has
    /// no visible size or no sweep.
    fn plan_curve(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        shape: impl FnOnce(&Path) -> Result<CurveShape, String>,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let shape = shape(sheet)?;
            if shape.is_degenerate() {
                return Err(PlanRefusal::Text(format!(
                    "the {} has no visible size or sweeps no angle",
                    shape.kind_name().replace('_', " ")
                )));
            }
            let defaults = self.schematic_defaults_for(sheet);
            let id = (&call.ids).next_id();
            let width = defaults.shape_stroke_mm(0.0);
            Ok(drawing_plan(
                sheet,
                curve_command(id, shape, width, defaults.shape_fill),
                json!({ "id": id.to_string(), "kind": shape.kind_name() }),
            ))
        })
    }
}

/// The command that places `shape` as the drawing `id`. An open arc takes no
/// fill.
pub(crate) fn curve_command(id: Uuid, shape: CurveShape, width: f64, fill: FillType) -> Command {
    let mut curve = SchCurve::new(id, shape, width);
    if shape.is_closed() {
        curve.fill = fill;
    }
    Command::PlaceSchDrawing {
        drawing: SchDrawing::Curve(curve),
    }
}

/// `command` places one drawing on the sheet at `sheet`, answered `answer`.
pub(super) fn drawing_plan(sheet: &Path, command: Command, answer: Value) -> SheetPlan {
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands: vec![command],
        answer: SheetAnswer::Planned(answer),
        shown: RunShown::PLACED,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

fn length(operands: &OperandValues, name: &str) -> Result<f64, String> {
    match operands.get(name) {
        Some(OperandValue::Length(mm)) => Ok(*mm),
        _ => Err(format!("operand `{name}` is missing")),
    }
}

/// An angle operand kept in `[0, 360)`.
fn angle(operands: &OperandValues, name: &str) -> Result<f64, String> {
    match operands.get(name) {
        Some(OperandValue::Angle(degrees)) => Ok(degrees.rem_euclid(360.0) + 0.0),
        _ => Err(format!("operand `{name}` is missing")),
    }
}
