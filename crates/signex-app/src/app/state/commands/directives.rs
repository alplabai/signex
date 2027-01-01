//! The directive commands (#2420, #1489): `place_blanket`,
//! `place_compile_mask`, `place_diff_pair`, `place_parameter_set` and
//! `edit_blanket`, and the builders a click, a preview and a command share.
//! Each command is one undo step and answers with the directive it left on
//! the sheet, so a later `edit_blanket` can name it.
//! Design note: `docs/SCHEMATIC_DIRECTIVES.md`.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    BlanketPour, DirectiveDisplay, NetRules, Point, SchDirective, SchematicSheet,
};
use signex_types::theme::Color;
use uuid::Uuid;

use super::drawing::erc_rule_ids;
use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, ReadSheet, RunShown, SheetAnswer, SheetPlan,
    text,
};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// Why a Net Parameters flag was not placed: it sits on a wire.
const NET_PARAMETERS_OFF_WIRE: &str =
    "Net Parameters sit on a wire: click on a wire; nothing was placed";

/// Why an edit of a directive changed nothing.
pub(crate) const DIRECTIVE_AS_GIVEN: &str = "the directive is already as given";

/// A Net Blanket with id `uuid` over the region `start`..`end`. Each builder
/// here takes the new directive's id: a click passes one from the app's id
/// source, a command one of its call's, a preview the nil id (#4142).
pub(crate) fn blanket_directive(
    uuid: Uuid,
    start: Point,
    end: Point,
    net_class: Option<String>,
    erc_exclusions: Vec<String>,
) -> SchDirective {
    SchDirective::Blanket {
        uuid,
        start,
        end,
        net_class: net_class.filter(|c| !c.trim().is_empty()),
        erc_exclusions,
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display: DirectiveDisplay::Box,
        color: None,
        fill: None,
        line_style: None,
    }
}

/// A Compile Mask over the region `start`..`end`.
pub(crate) fn compile_mask_directive(uuid: Uuid, start: Point, end: Point) -> SchDirective {
    SchDirective::CompileMask { uuid, start, end }
}

/// A Differential Pair directive at `position`.
pub(crate) fn diff_pair_directive(uuid: Uuid, position: Point) -> SchDirective {
    SchDirective::DiffPair {
        uuid,
        position,
        class: None,
        display: DirectiveDisplay::Box,
        color: None,
    }
}

/// A Net Parameters directive at `position` with nothing set yet.
pub(crate) fn net_parameters_directive(uuid: Uuid, position: Point) -> SchDirective {
    SchDirective::NetParameters {
        uuid,
        position,
        net_class: None,
        diff_pair_class: None,
        rules: NetRules::default(),
        show_on_flag: false,
        display: DirectiveDisplay::Box,
        color: None,
        direction: Default::default(),
    }
}

/// Whether a Net Parameters flag at `at` sits on a wire of `sheet`.
pub(crate) fn is_on_wire(sheet: &SchematicSheet, at: Point) -> bool {
    signex_net::wire_at_point(sheet, &at).is_some()
}

/// A typed length or current: blank is unset, anything else must be a
/// finite number not below zero.
pub(crate) fn parse_value(text: &str) -> Result<Option<f64>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Ok(Some(v)),
        _ => Err(()),
    }
}

impl DocumentState {
    /// `place_blanket start=x,y end=x,y [class=..] [exclude=rule,rule]
    /// [document=..]`.
    pub(super) fn plan_place_blanket(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let (start, end) = self.region_corners(call, sheet, operands)?;
            let class = optional_text(operands, "class");
            let exclusions = exclusions(operands)?.unwrap_or_default();
            let id = (&call.ids).next_id();
            let directive = blanket_directive(id, start, end, class, exclusions);
            Ok(placed(sheet, directive))
        })
    }

    /// `place_compile_mask start=x,y end=x,y [document=..]`.
    pub(super) fn plan_place_compile_mask(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let (start, end) = self.region_corners(call, sheet, operands)?;
            let id = (&call.ids).next_id();
            Ok(placed(sheet, compile_mask_directive(id, start, end)))
        })
    }

    /// `place_diff_pair at=x,y [color=#rrggbb] [document=..]`.
    pub(super) fn plan_place_diff_pair(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let id = (&call.ids).next_id();
            let mut directive = diff_pair_directive(id, at);
            if let SchDirective::DiffPair { color, .. } = &mut directive {
                *color = own_color(operands);
            }
            Ok(placed(sheet, directive))
        })
    }

    /// `place_parameter_set at=x,y [class=..] [diff_pair_class=..] [width=..]
    /// [clearance=..] [via_diameter=..] [via_hole=..] [current=..]
    /// [color=#rrggbb] [document=..]` (#1489): a Net Parameters flag on the
    /// wire under `at`; refused off a wire. Lengths are mm, `current` is A.
    pub(super) fn plan_place_parameter_set(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let mut directive = net_parameters_directive((&call.ids).next_id(), at);
            if let SchDirective::NetParameters {
                net_class,
                diff_pair_class,
                rules,
                color,
                ..
            } = &mut directive
            {
                *color = own_color(operands);
                *net_class = optional_text(operands, "class");
                *diff_pair_class = optional_text(operands, "diff_pair_class");
                rules.width_mm = number(operands, "width")?;
                rules.clearance_mm = number(operands, "clearance")?;
                rules.via_diameter_mm = number(operands, "via_diameter")?;
                rules.via_hole_mm = number(operands, "via_hole")?;
                rules.current_a = number(operands, "current")?;
            }
            let on_wire =
                (self.engines.get(sheet)).is_some_and(|engine| is_on_wire(engine.document(), at));
            if !on_wire {
                return Err(NET_PARAMETERS_OFF_WIRE.to_string().into());
            }
            Ok(placed(sheet, directive))
        })
    }

    /// `edit_blanket id=.. [start=x,y] [end=x,y] [class=..] [exclude=..]
    /// [document=..]`: what is left out keeps its value; an empty `class` or
    /// `exclude` clears it.
    pub(super) fn plan_edit_blanket(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let stored = self.directive_named(sheet, operands)?;
            let edited = self.blanket_as_edited(stored, call, sheet, operands)?;
            // On a channel view the run refuses the edit with that reason.
            if edited == *stored && self.compiled_design.shown_channel(sheet).is_none() {
                return Err(DIRECTIVE_AS_GIVEN.to_string().into());
            }
            let command = Command::UpdateDirective {
                directive: edited.clone(),
            };
            Ok(directive_plan(sheet, command, edited))
        })
    }

    /// The Blanket `stored` with what `operands` give it.
    fn blanket_as_edited(
        &self,
        stored: &SchDirective,
        call: &CommandCall,
        sheet: &Path,
        operands: &OperandValues,
    ) -> Result<SchDirective, String> {
        let mut directive = stored.clone();
        let SchDirective::Blanket {
            start,
            end,
            net_class,
            erc_exclusions,
            ..
        } = &mut directive
        else {
            return Err("only a Blanket has parameters to edit".to_string());
        };
        if operands.contains_key("start") {
            *start = self.grid_point(call, sheet, operands, "start")?;
        }
        if operands.contains_key("end") {
            *end = self.grid_point(call, sheet, operands, "end")?;
        }
        if operands.contains_key("class") {
            *net_class = optional_text(operands, "class");
        }
        if let Some(exclusions) = exclusions(operands)? {
            *erc_exclusions = exclusions;
        }
        Ok(directive)
    }

    /// The directive the `id` operand names on the sheet at `sheet`.
    fn directive_named(
        &self,
        sheet: &Path,
        operands: &OperandValues,
    ) -> Result<&SchDirective, String> {
        let id = text(operands, "id")?;
        let id = Uuid::parse_str(id.trim())
            .map_err(|_| format!("`id`: `{id}` is not a directive id"))?;
        let engine = (self.engines.get(sheet)).ok_or_else(|| "no schematic is open".to_string())?;
        (engine.document().directives.iter())
            .find(|d| d.uuid() == id)
            .ok_or_else(|| format!("no directive {id} is on this sheet"))
    }

    /// The `start` and `end` corners of a region, each where a click lands.
    fn region_corners(
        &self,
        call: &CommandCall,
        sheet: &Path,
        operands: &OperandValues,
    ) -> Result<(Point, Point), String> {
        let start = self.grid_point(call, sheet, operands, "start")?;
        let end = self.grid_point(call, sheet, operands, "end")?;
        if start.x == end.x || start.y == end.y {
            return Err("`start` and `end` must be opposite corners of a region".to_string());
        }
        Ok((start, end))
    }
}

/// The placement of `directive` on the sheet at `sheet`.
fn placed(sheet: &Path, directive: SchDirective) -> SheetPlan {
    let command = Command::PlaceDirective {
        directive: directive.clone(),
    };
    directive_plan(sheet, command, directive)
}

/// `command`, which leaves `directive` on the sheet at `sheet`.
fn directive_plan(sheet: &Path, command: Command, directive: SchDirective) -> SheetPlan {
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands: vec![command],
        answer: SheetAnswer::Read(ReadSheet(Box::new(move |sheet, _, _| {
            answer(sheet, &directive)
        }))),
        shown: RunShown::ONE_EDIT,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

/// A text operand, `None` when absent or blank.
fn optional_text(operands: &OperandValues, name: &str) -> Option<String> {
    match operands.get(name) {
        Some(OperandValue::Text(value)) if !value.trim().is_empty() => {
            Some(value.trim().to_string())
        }
        _ => None,
    }
}

/// The directive's own flag colour from `color` (#4405), opaque as the
/// Properties colour field sets it; `None` (the theme's directive colour)
/// when absent.
fn own_color(operands: &OperandValues) -> Option<Color> {
    match operands.get("color") {
        Some(OperandValue::Color(r, g, b)) => Some(Color::new(*r, *g, *b, 255)),
        _ => None,
    }
}

/// A number operand (`0.8`, not below zero), `None` when absent or blank.
fn number(operands: &OperandValues, name: &str) -> Result<Option<f64>, String> {
    match operands.get(name) {
        Some(OperandValue::Text(text)) => parse_value(text)
            .map_err(|()| format!("`{name}`: `{text}` is not a number of 0 or more")),
        _ => Ok(None),
    }
}

/// The `exclude` operand as ERC rule ids, `None` when absent.
fn exclusions(operands: &OperandValues) -> Result<Option<Vec<String>>, String> {
    match operands.get("exclude") {
        Some(OperandValue::Text(listed)) => erc_rule_ids("exclude", listed).map(Some),
        _ => Ok(None),
    }
}

/// What a directive command answers: the directive as stored, and what it
/// does on `sheet`: for a Differential Pair the nets it pairs (`null` when its
/// net carries no `_P` / `_N` suffix), for Net Parameters the net.
fn answer(sheet: &SchematicSheet, directive: &SchDirective) -> Value {
    let mut out = json!({
        "id": directive.uuid().to_string(),
        "kind": directive.kind().as_str(),
        "directive": serde_json::to_value(directive).unwrap_or(Value::Null),
    });
    match directive {
        SchDirective::DiffPair { .. } => out["pair"] = paired_nets(sheet, directive.uuid()),
        SchDirective::NetParameters { .. } => out["net"] = net_of(sheet, directive.uuid()),
        SchDirective::Blanket { .. } | SchDirective::CompileMask { .. } => {}
    }
    out
}

fn paired_nets(sheet: &SchematicSheet, directive: Uuid) -> Value {
    let netlist = signex_net::build_netlist(sheet);
    signex_net::diff_pairs(sheet, &netlist)
        .into_iter()
        .find(|p| p.directive == directive)
        .map_or(Value::Null, |p| {
            json!({
                "name": p.name,
                "positive": p.positive,
                "negative": p.negative,
                "complete": p.is_complete(),
            })
        })
}

fn net_of(sheet: &SchematicSheet, directive: Uuid) -> Value {
    let netlist = signex_net::build_netlist(sheet);
    signex_net::net_parameters(sheet, &netlist)
        .into_iter()
        .find(|on| on.directive == directive)
        .map_or(Value::Null, |on| Value::String(on.net_name))
}
