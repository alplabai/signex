//! The placements of one object from operands (#2155, #2326): labels, power
//! ports, no-connects, junctions, No-ERC flags, texts, lines and rectangles.
//! A click builds the same object (`objects`). Points are not snapped: one
//! off the edited sheet's grid is refused (#2874), and `at` may be a pin
//! reference (#2199). What the operands do not name comes from the project
//! defaults, never from the person's form. Rules: `docs/CLI.md`, "Labels,
//! power ports, junctions and no-connects".

use std::path::Path;

use signex_engine::Command;
use signex_i18n_ids::{Translatable, ids};
use signex_types::object_id::IdSource;
use signex_types::schematic::{FillType, LabelType, NoErcDirective, Point, SchDrawing};
use uuid::Uuid;

use super::drawing::erc_rule_ids;
use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

mod objects;

pub(crate) use objects::{
    GLOBAL_PORT_SHAPE, LabelSpec, default_shape, junction_at, junction_command, junction_on,
    label_command, line_drawing, no_connect_at, no_connect_command, no_erc_command, power_commands,
    rect_drawing,
};

impl DocumentState {
    /// `place_net_label` / `place_local_net_label at=x,y text=.. [rotation=..]`.
    pub(super) fn plan_place_net_label(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_label(call, operands, LabelType::Net, "")
    }

    /// `place_global_label at=x,y text=.. [rotation=..]`: a bidirectional port.
    pub(super) fn plan_place_global_label(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_label(call, operands, LabelType::Global, GLOBAL_PORT_SHAPE)
    }

    /// `place_hierarchical_label at=x,y text=.. [rotation=..]`.
    pub(super) fn plan_place_hierarchical_label(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_label(call, operands, LabelType::Hierarchical, "")
    }

    fn plan_label(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        kind: LabelType,
        shape: &str,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let label = text(operands, "text")?.to_string();
            let mut spec =
                self.label_spec_from_defaults(Some(sheet), kind, shape.to_string(), label);
            if let Some(OperandValue::Angle(degrees)) = operands.get("rotation") {
                spec.rotation = *degrees;
            }
            let commands = vec![label_command((&call.ids).next_id(), at, spec)];
            self.check_placement(call, sheet, operands, at, &commands, "label")?;
            Ok(placed(sheet, RunShown::PLACED, commands))
        })
    }

    /// `place_power_symbol at=x,y net_name=.. lib_id=..`.
    pub(super) fn plan_place_power_symbol(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let lib_id = text(operands, "lib_id")?;
            // A click only picks a `power:` style; any other id would turn
            // a real part's library entry into a power port.
            if !lib_id.starts_with("power:") {
                return Err(format!(
                    "`lib_id` must name a power port style, `power:<name>` (e.g. power:GND, power:VCC), not {lib_id}"
                )
                .into());
            }
            let net_name = text(operands, "net_name")?;
            self.refuse_unconnected_pin(sheet, operands, at, "power port")?;
            // A power flag never names a net, so the check finds no rename.
            let commands = power_commands(at, net_name, lib_id, &mut &call.ids);
            self.check_placement(call, sheet, operands, at, &commands, "power port")?;
            Ok(placed(sheet, RunShown::PLACED_BATCH, commands))
        })
    }

    /// `place_no_connect at=x,y`.
    pub(super) fn plan_place_no_connect(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let commands = vec![no_connect_command((&call.ids).next_id(), at)];
            self.check_placement(call, sheet, operands, at, &commands, "no-connect")?;
            Ok(placed(sheet, RunShown::PLACED, commands))
        })
    }

    /// `place_junction at=x,y`. On a junction that is there it runs without a
    /// change and answers that junction's id with `added: false`, so an edit
    /// list keeps its other items (#4059). A junction it adds only runs.
    pub(super) fn plan_place_junction(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let there =
                (self.engines.get(sheet)).and_then(|engine| junction_on(engine.document(), at));
            if let Some(id) = there {
                return Ok(SheetPlan {
                    answer: SheetAnswer::Planned(junction_already_there(id)),
                    notices: vec![already_there(id, at)],
                    ..placed(sheet, RunShown::PLACED, Vec::new())
                });
            }
            let commands = vec![junction_command((&call.ids).next_id(), at)];
            self.check_placement(call, sheet, operands, at, &commands, "junction")?;
            Ok(placed(sheet, RunShown::PLACED, commands))
        })
    }

    /// `place_no_erc at=x,y [rules=id,id]`: `rules` names the ERC rules it
    /// silences; left out or empty, every rule (#1699).
    pub(super) fn plan_place_no_erc(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let rules = match operands.get("rules") {
                Some(OperandValue::Text(listed)) => erc_rule_ids("rules", listed)?,
                _ => Vec::new(),
            };
            let directive = NoErcDirective {
                rules,
                ..NoErcDirective::new((&call.ids).next_id(), at)
            };
            let commands = vec![no_erc_command(directive)];
            Ok(placed(sheet, RunShown::PLACED, commands))
        })
    }

    /// `place_text` / `place_text_string at=x,y text=..`.
    pub(super) fn plan_place_text(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let words = text(operands, "text")?.to_string();
            let text_note =
                self.text_note_from_defaults(Some(sheet), (&call.ids).next_id(), at, words);
            let commands = vec![Command::PlaceTextNote { text_note }];
            Ok(placed(sheet, RunShown::PLACED, commands))
        })
    }

    /// `draw_line` / `draw_graphic_line start=x,y end=x,y`.
    pub(super) fn plan_draw_line(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_two_point_drawing(call, operands, |id, [start, end], (width, _)| {
            line_drawing(id, start, end, width)
        })
    }

    /// `draw_rectangle start=x,y end=x,y`: the two opposite corners.
    pub(super) fn plan_draw_rectangle(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_two_point_drawing(call, operands, |id, [start, end], (width, fill)| {
            rect_drawing(id, start, end, width, fill)
        })
    }

    fn plan_two_point_drawing(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        draw: impl FnOnce(Uuid, [Point; 2], (f64, FillType)) -> SchDrawing,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let start = self.grid_point(call, sheet, operands, "start")?;
            let end = self.grid_point(call, sheet, operands, "end")?;
            if start == end {
                return Err("`start` and `end` are the same point".to_string().into());
            }
            let drawing = draw(
                (&call.ids).next_id(),
                [start, end],
                default_shape(&self.schematic_defaults_for(sheet)),
            );
            let commands = vec![Command::PlaceSchDrawing { drawing }];
            Ok(placed(sheet, RunShown::PLACED, commands))
        })
    }
}

/// The run of `commands` on `sheet`; the answer is only that it ran.
fn placed(sheet: &Path, shown: RunShown, commands: Vec<Command>) -> SheetPlan {
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands,
        answer: SheetAnswer::Ran,
        shown,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

/// The answer of a junction asked for where `id` already is: that junction,
/// and that nothing was added. `changed` is filled in by the run.
fn junction_already_there(id: Uuid) -> serde_json::Value {
    serde_json::json!({
        "id": id.to_string(),
        "kind": "junction",
        "added": false,
        "changed": false,
    })
}

/// The Messages line of a junction asked for where `id` already is.
fn already_there(id: Uuid, at: Point) -> Notice {
    Notice::new(
        NoticeLevel::Info,
        Translatable::new(ids::NOTICE_EDIT_JUNCTION_ALREADY_THERE)
            .arg("id", id.to_string())
            .arg("x", at.x.to_string())
            .arg("y", at.y.to_string()),
    )
}
