//! `place_linear_dimension` and `place_aligned_dimension` (#2836, mockup row
//! 157): `start=x,y end=x,y at=x,y [direction=..] [units=..] [precision=..]
//! [arrows=..] [text=..] [document=..]`. `start`, `end` and `at` stand for the
//! tool's three clicks: the two measured points, then a point the dimension
//! line runs through. What is left out takes the default style, never the
//! person's form. See docs/CLI.md, "Dimensions".

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    DIMENSION_MAX_PRECISION, DimensionArrows, DimensionDirection, DimensionUnits, Point,
    SchDimension, SchDrawing,
};
use uuid::Uuid;

use super::curves::drawing_plan;
use super::edit_sheet::plan_on_edit_sheet;
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// How a dimension is placed and written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SheetDimensionStyle {
    pub units: DimensionUnits,
    pub precision: u8,
    pub arrows: DimensionArrows,
    /// `None` follows the [`DimensionKind`] and the measured points.
    pub direction: Option<DimensionDirection>,
    /// Written instead of the measured value.
    pub override_text: Option<String>,
    /// The line runs on the other side of the measured points.
    pub flipped: bool,
}

impl Default for SheetDimensionStyle {
    fn default() -> Self {
        Self {
            units: DimensionUnits::Mm,
            precision: 2,
            arrows: DimensionArrows::FilledInside,
            direction: None,
            override_text: None,
            flipped: false,
        }
    }
}

impl SheetDimensionStyle {
    /// The override the dimension is placed with; blank means the measured
    /// value.
    pub(crate) fn placed_override(&self) -> Option<String> {
        self.override_text
            .clone()
            .filter(|text| !text.trim().is_empty())
    }
}

/// What a dimension measures unless its style names a direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DimensionKind {
    /// Horizontal or vertical, by the axis the points are further apart along.
    Linear,
    /// The straight distance.
    Aligned,
}

impl DocumentState {
    pub(super) fn plan_place_linear_dimension(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_dimension(call, operands, DimensionKind::Linear)
    }

    pub(super) fn plan_place_aligned_dimension(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_dimension(call, operands, DimensionKind::Aligned)
    }

    fn plan_dimension(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        kind: DimensionKind,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let style = style(operands)?;
            let from = self.grid_point(call, sheet, operands, "start")?;
            let to = self.grid_point(call, sheet, operands, "end")?;
            let at = self.grid_point(call, sheet, operands, "at")?;
            let id = (&call.ids).next_id();
            let dimension = dimension_through(id, kind, [from, to, at], style);
            // The click places nothing here; an operand caller is told why.
            if dimension.measured_mm() <= 0.0 {
                return Err(PlanRefusal::Text(format!(
                    "`start` and `end` measure nothing along a {} dimension",
                    word_of(&dimension.direction)
                )));
            }
            let answer = answer(&dimension);
            Ok(drawing_plan(sheet, dimension_command(dimension), answer))
        })
    }
}

/// The dimension `id` of `from` to `to`, its line through `at`.
pub(crate) fn dimension_through(
    id: Uuid,
    kind: DimensionKind,
    [from, to, at]: [Point; 3],
    style: SheetDimensionStyle,
) -> SchDimension {
    let direction = style.direction.unwrap_or_else(|| match kind {
        DimensionKind::Aligned => DimensionDirection::Aligned,
        DimensionKind::Linear => SchDimension::linear_direction(from, to),
    });
    let mut dimension = SchDimension::new(id, from, to, 0.0, direction);
    dimension.offset = dimension.offset_on_side(at, style.flipped);
    dimension.units = style.units;
    dimension.precision = style.precision.min(DIMENSION_MAX_PRECISION);
    dimension.arrows = style.arrows;
    dimension.override_text = style.placed_override();
    dimension
}

/// The command that places `dimension`.
pub(crate) fn dimension_command(dimension: SchDimension) -> Command {
    Command::PlaceSchDrawing {
        drawing: SchDrawing::Dimension(dimension),
    }
}

/// The style the operands give; the default for the rest.
fn style(operands: &OperandValues) -> Result<SheetDimensionStyle, String> {
    let defaults = SheetDimensionStyle::default();
    Ok(SheetDimensionStyle {
        units: choice(operands, "units", &DimensionUnits::ALL)?.unwrap_or(defaults.units),
        precision: precision(operands)?.unwrap_or(defaults.precision),
        arrows: choice(operands, "arrows", &DimensionArrows::ALL)?.unwrap_or(defaults.arrows),
        direction: choice(operands, "direction", &DimensionDirection::ALL)?,
        override_text: match operands.get("text") {
            Some(OperandValue::Text(text)) => Some(text.clone()),
            _ => None,
        },
        flipped: false,
    })
}

/// The text operand `name`, trimmed; `None` when absent or blank.
fn filled<'a>(operands: &'a OperandValues, name: &str) -> Option<&'a str> {
    match operands.get(name) {
        Some(OperandValue::Text(text)) => Some(text.trim()).filter(|text| !text.is_empty()),
        _ => None,
    }
}

/// The text operand `name` as one of `all`, by the word the sheet file
/// stores it under (`horizontal`, `mil`, `filled_inside`); `None` when
/// absent or blank.
pub(super) fn choice<T: Serialize + DeserializeOwned>(
    operands: &OperandValues,
    name: &str,
    all: &[T],
) -> Result<Option<T>, String> {
    let Some(text) = filled(operands, name) else {
        return Ok(None);
    };
    serde_json::from_value(Value::String(text.to_ascii_lowercase()))
        .map(Some)
        .map_err(|_| {
            let words: Vec<String> = all.iter().map(word_of::<T>).collect();
            format!("`{name}`: `{text}` is not one of {}", words.join(", "))
        })
}

/// The word the sheet file stores `value` under.
fn word_of<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(word)) => word,
        _ => String::new(),
    }
}

/// The `precision` operand, the decimals written; `None` when absent or blank.
fn precision(operands: &OperandValues) -> Result<Option<u8>, String> {
    let Some(text) = filled(operands, "precision") else {
        return Ok(None);
    };
    text.parse::<u8>()
        .ok()
        .filter(|decimals| *decimals <= DIMENSION_MAX_PRECISION)
        .map(Some)
        .ok_or_else(|| {
            format!(
                "`precision`: `{text}` is not a number of decimals from 0 to {DIMENSION_MAX_PRECISION}"
            )
        })
}

/// What a dimension command answers: the dimension as placed, its text and
/// its measured length.
fn answer(dimension: &SchDimension) -> Value {
    json!({
        "id": dimension.uuid.to_string(),
        "kind": "dimension",
        "label": dimension.label(),
        "measured_mm": dimension.measured_mm(),
        "dimension": serde_json::to_value(dimension).unwrap_or(Value::Null),
    })
}
