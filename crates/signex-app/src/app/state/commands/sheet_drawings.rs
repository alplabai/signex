//! `add_sheet_drawing document=.. kind=arc|circle|polygon|bezier ..
//! [width=mm] [fill=..]` (#4418): the drawings the Arc, Circle, Polyline
//! and Bezier tools place, and their builders, which the clicks and the
//! previews use too. Width and fill come from the project defaults when left
//! out, never the pre-placement form.

use std::path::Path;

use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{FillType, Point, SchBezier, SchDrawing};
use uuid::Uuid;

use super::added_objects::{Added, added_plan};
use super::dimensions::choice;
use super::edit_sheet::plan_on_edit_sheet;
use super::properties::length_mm;
use super::{CommandCall, CommandPlan, PlanRefusal, RunShown, text};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::mm_points;
use crate::app::state::DocumentState;

/// Below this a circle has no visible size and is not placed.
const MIN_CIRCLE_RADIUS_MM: f64 = 0.01;

/// The operands every kind reads.
const COMMON: [&str; 3] = ["kind", "width", "document"];

const FILLS: [FillType; 3] = [FillType::None, FillType::Outline, FillType::Background];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DrawingKind {
    Arc,
    Circle,
    Polygon,
    Bezier,
}

impl DrawingKind {
    const ALL: [Self; 4] = [Self::Arc, Self::Circle, Self::Polygon, Self::Bezier];

    fn word(self) -> &'static str {
        match self {
            Self::Arc => "arc",
            Self::Circle => "circle",
            Self::Polygon => "polygon",
            Self::Bezier => "bezier",
        }
    }

    /// The operands this kind reads besides [`COMMON`].
    fn reads(self) -> &'static [&'static str] {
        match self {
            Self::Arc => &["start", "middle", "end", "fill"],
            Self::Circle => &["center", "radius", "fill"],
            Self::Polygon => &["points", "fill"],
            Self::Bezier => &["start", "control_1", "control_2", "end"],
        }
    }

    /// The kind `operands` names, refused when an operand of another kind is
    /// given with it.
    fn of(operands: &OperandValues) -> Result<Self, String> {
        let word = text(operands, "kind")?.trim();
        let kind = (Self::ALL.into_iter())
            .find(|kind| kind.word().eq_ignore_ascii_case(word))
            .ok_or_else(|| {
                let words = Self::ALL.map(Self::word).join(", ");
                format!("`kind` is one of {words}, not `{word}`")
            })?;
        let unread = (operands.keys()).find(|name| {
            !COMMON.contains(&name.as_str()) && !kind.reads().contains(&name.as_str())
        });
        match unread {
            Some(name) => Err(format!(
                "kind={} does not take `{name}`; it takes {}",
                kind.word(),
                kind.reads().join(", ")
            )),
            None => Ok(kind),
        }
    }
}

impl DocumentState {
    pub(super) fn plan_add_sheet_drawing(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let kind = DrawingKind::of(operands)?;
            let defaults = self.schematic_defaults_for(sheet);
            let width = match operands.get("width") {
                Some(_) => length_mm(text(operands, "width")?, "width")?,
                None => defaults.shape_stroke_mm(0.0),
            };
            let fill = choice(operands, "fill", &FILLS)?.unwrap_or(defaults.shape_fill);
            let id = (&call.ids).next_id();
            let point = |name: &str| self.grid_point(call, sheet, operands, name);
            let drawing = match kind {
                DrawingKind::Arc => {
                    let through = [point("start")?, point("middle")?, point("end")?];
                    arc_drawing(id, through, width, fill)
                }
                DrawingKind::Circle => {
                    let radius = radius(operands)?;
                    circle_drawing(id, point("center")?, radius, width, fill).ok_or_else(|| {
                        format!("a circle of radius {radius} mm is too small to see")
                    })?
                }
                DrawingKind::Polygon => {
                    polyline_drawing(id, self.polygon_points(sheet, operands)?, width, fill)
                }
                DrawingKind::Bezier => {
                    let points = [
                        point("start")?,
                        point("control_1")?,
                        point("control_2")?,
                        point("end")?,
                    ];
                    SchDrawing::Bezier(bezier_from_clicks(id, points, width))
                }
            };
            let commands = vec![drawing_command(drawing)];
            added_plan(
                sheet,
                commands,
                RunShown::PLACED,
                Added::one(kind.word(), id),
            )
        })
    }

    /// The `points` operand, at least two, each where a click lands.
    fn polygon_points(&self, sheet: &Path, operands: &OperandValues) -> Result<Vec<Point>, String> {
        let raw = text(operands, "points")?;
        let points = mm_points(raw)
            .filter(|points| points.len() >= 2)
            .ok_or_else(|| {
                format!("`points` is at least two points <x>,<y>;<x>,<y>;.. in mm, not `{raw}`")
            })?;
        (points.iter().enumerate())
            .map(|(i, p)| {
                self.coordinate_on_grid(sheet, &format!("points[{i}]"), Point::new(p.x, p.y))
            })
            .collect()
    }
}

fn radius(operands: &OperandValues) -> Result<f64, String> {
    match operands.get("radius") {
        Some(OperandValue::Length(mm)) => Ok(*mm),
        _ => Err("operand `radius` is missing".to_string()),
    }
}

/// The command that places `drawing`.
pub(crate) fn drawing_command(drawing: SchDrawing) -> Command {
    Command::PlaceSchDrawing { drawing }
}

/// The polyline the Polyline tool places through `points`; the tool's
/// preview draws the same value (#4142). Each builder takes the new item's
/// id: a click passes one from the app's id source, a command the call's, a
/// preview the nil id.
pub(crate) fn polyline_drawing(
    uuid: Uuid,
    points: Vec<Point>,
    width: f64,
    fill: FillType,
) -> SchDrawing {
    SchDrawing::Polyline {
        uuid,
        points,
        width,
        fill,
        stroke_color: None,
        locked: false,
    }
}

/// The circle the Circle tool places; `None` when `radius` is too small to
/// see (or not a number), which places nothing.
pub(crate) fn circle_drawing(
    uuid: Uuid,
    center: Point,
    radius: f64,
    width: f64,
    fill: FillType,
) -> Option<SchDrawing> {
    if radius.is_nan() || radius <= MIN_CIRCLE_RADIUS_MM {
        return None;
    }
    Some(SchDrawing::Circle {
        uuid,
        center,
        radius,
        width,
        fill,
        stroke_color: None,
        locked: false,
    })
}

/// The arc the Arc tool places through its three clicks.
pub(crate) fn arc_drawing(
    uuid: Uuid,
    [start, mid, end]: [Point; 3],
    width: f64,
    fill: FillType,
) -> SchDrawing {
    SchDrawing::Arc {
        uuid,
        start,
        mid,
        end,
        width,
        fill,
        stroke_color: None,
        locked: false,
    }
}

/// The curve the four clicks `[start, c1, c2, end]` draw, at `width` mm. It
/// takes the sheet's drawing colour (DECISIONS 2026-11-19).
pub(crate) fn bezier_from_clicks(uuid: Uuid, points: [Point; 4], width: f64) -> SchBezier {
    let [start, c1, c2, end] = points;
    let mut b = SchBezier::new(uuid, start, c1, c2, end);
    b.width = width;
    b
}
