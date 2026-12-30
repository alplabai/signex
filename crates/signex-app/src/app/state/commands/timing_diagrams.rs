//! The operand forms of the sheet timing diagram commands (#3522 W5,
//! mockup #m231), for a CLI or an agent:
//!
//! - `place_timing_diagram at=x,y [template=<id> | source=<WaveJSON>]
//!   [scale=<percent>] [name=..] [document=..]`: one diagram with its
//!   top-left corner on `at` (refused off the grid, as any placement),
//!   holding the timing skeleton without `template` or `source`; one undo
//!   step, the size stored from the drawing.
//! - `set_timing_diagram id=.. [source=.. | template=..] [scale=..]
//!   [rotation=0|90|180|270] [name=..] [document=..]`: what Properties sets,
//!   as one undo step. The Properties rows, the scale grip and a typed Source
//!   draft plan the same edit (`timing/edit.rs`).
//!
//! A source that does not read is placed or set all the same (the text is
//! the caller's) and the answer carries its `error`. The router writes a
//! typed Source draft on the sheet first, as its own undo step
//! (`command/timing_operands.rs`), so the edit is what the sheet keeps. See
//! docs/CLI.md, "Timing diagrams".

use std::path::Path;

use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{SchDrawing, TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT};
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::timing_lanes::diagram_id;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::schematic::timing_diagrams::{
    SHEET_TIMING_SKELETON, TimingEdit, edited, new_diagram, template_named, timing_answer,
    timing_diagram_in, unknown_template,
};
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_place_timing_diagram(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let source =
                source_operand(operands)?.unwrap_or_else(|| SHEET_TIMING_SKELETON.to_string());
            let scale = scale_operand(operands)?;
            let name = optional_text(operands, "name")?;
            let id = (&call.ids).next_id();
            let mut diagram = new_diagram(id, at, source, self.timing_text_mm(sheet));
            if let Some(scale) = scale {
                diagram.scale_percent = scale;
            }
            if let Some(name) = name {
                diagram.name = name.trim().to_string();
            }
            let answer = timing_answer(&diagram, true);
            let command = Command::PlaceSchDrawing {
                drawing: SchDrawing::TimingDiagram(diagram),
            };
            Ok(on_sheet(sheet, vec![command], answer))
        })
    }

    pub(super) fn plan_set_timing_diagram(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let id = diagram_id(operands)?;
            let edit = TimingEdit {
                source: source_operand(operands)?,
                scale_percent: scale_operand(operands)?,
                rotation: rotation_operand(operands)?,
                name: optional_text(operands, "name")?,
                position: None,
            };
            if edit.is_empty() {
                return Err(
                    "`set_timing_diagram` needs `source`, `template`, `scale`, `rotation` or `name`"
                        .to_string()
                        .into(),
                );
            }
            Ok(self.plan_timing_edit(sheet, id, &edit)?)
        })
    }

    /// The command that makes `edit` to the timing diagram `id` on the sheet
    /// at `sheet`: one `UpdateSchDrawing`, none when it changes nothing. A
    /// locked diagram refuses it.
    pub(crate) fn plan_timing_edit(
        &self,
        sheet: &Path,
        id: Uuid,
        edit: &TimingEdit,
    ) -> Result<SheetPlan, String> {
        let engine = self.engines.get(sheet).ok_or("no schematic is open")?;
        let diagram = timing_diagram_in(engine.document(), id)
            .ok_or_else(|| format!("no timing diagram {id} on this sheet"))?;
        let next = edited(diagram, edit, self.timing_text_mm(sheet));
        if next == *diagram {
            return Ok(on_sheet(sheet, Vec::new(), timing_answer(&next, false)));
        }
        let answer = timing_answer(&next, true);
        let command = Command::UpdateSchDrawing {
            drawing: SchDrawing::TimingDiagram(next),
        };
        if let Some(reason) = engine.lock_refusal(&command) {
            return Err(reason);
        }
        Ok(on_sheet(sheet, vec![command], answer))
    }

    /// The text em diagrams on `sheet` are drawn with at 100 %.
    pub(crate) fn timing_text_mm(&self, sheet: &Path) -> f64 {
        self.schematic_defaults_for(sheet).placed_text_mm()
    }
}

/// The run of `commands` on `sheet`, answered with `answer`.
fn on_sheet(sheet: &Path, commands: Vec<Command>, answer: serde_json::Value) -> SheetPlan {
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands,
        answer: SheetAnswer::Planned(answer),
        shown: RunShown::COMMAND,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

/// The optional text operand `name`.
fn optional_text(operands: &OperandValues, name: &str) -> Result<Option<String>, String> {
    match operands.get(name) {
        None => Ok(None),
        Some(_) => text(operands, name).map(|value| Some(value.to_string())),
    }
}

/// The source the operands name: `source`, the `template` of that id, or
/// none; both is refused.
fn source_operand(operands: &OperandValues) -> Result<Option<String>, String> {
    let source = optional_text(operands, "source")?;
    let template = optional_text(operands, "template")?;
    match (source, template) {
        (Some(_), Some(_)) => Err("give `source` or `template`, not both".to_string()),
        (Some(source), None) => Ok(Some(source)),
        (None, Some(id)) => template_named(id.trim())
            .map(|template| Some(template.source.to_string()))
            .ok_or_else(|| unknown_template(id.trim())),
        (None, None) => Ok(None),
    }
}

/// The optional `scale` operand: whole percent, 10 to 1000.
fn scale_operand(operands: &OperandValues) -> Result<Option<u16>, String> {
    let Some(raw) = optional_text(operands, "scale")? else {
        return Ok(None);
    };
    let value = raw.trim().trim_end_matches('%').trim();
    let scale: u16 = value
        .parse()
        .map_err(|_| format!("`scale` must be a whole percent, got `{raw}`"))?;
    if !(TIMING_SCALE_MIN_PERCENT..=TIMING_SCALE_MAX_PERCENT).contains(&scale) {
        return Err(format!("`scale` must be 10 to 1000 percent, got `{raw}`"));
    }
    Ok(Some(scale))
}

/// The optional `rotation` operand: 0, 90, 180 or 270 degrees, as quarter
/// turns clockwise.
fn rotation_operand(operands: &OperandValues) -> Result<Option<u8>, String> {
    match operands.get("rotation") {
        None => Ok(None),
        Some(OperandValue::Angle(degrees)) => {
            let turns = degrees.rem_euclid(360.0) / 90.0;
            if (turns - turns.round()).abs() > 1e-9 {
                return Err(format!(
                    "`rotation` must be 0, 90, 180 or 270, got {degrees}"
                ));
            }
            Ok(Some((turns.round() as u8) % 4))
        }
        Some(_) => Err("`rotation` must be an angle in degrees".to_string()),
    }
}

#[cfg(test)]
#[path = "timing_diagrams_tests.rs"]
mod tests;
