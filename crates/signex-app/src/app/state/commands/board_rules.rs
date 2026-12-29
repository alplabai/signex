//! Thermal relief (#2580, #2593) and teardrop settings of a named board: a
//! pour's relief, a pad's own values and the board's teardrop rule. Each is
//! one undo step and answers with what the board then holds. Behaviour:
//! `docs/PCB_TOOLS.md`.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::primitive_edit::{PadEdit, ZoneEdit, pad_edit_command, zone_edits_command};
use signex_i18n_ids::{Translatable, ids};
use signex_types::measure::is_comma_decimal;
use signex_types::pad_thermal::PadThermal;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::BoardOptions;
use uuid::Uuid;

use super::board::{BoardAnswer, item_ids, labelled_edit};
use super::board_items::{named_pads, pads_named};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_mm::operand_mm;
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::{flag, text};

impl DocumentState {
    /// `set_pour_thermal_relief document=.. ids=.. [on=true|false]
    /// [spoke_width=<mm>] [air_gap=<mm>]`: polygon pours take the values
    /// given, together. Switching on with no stored width or gap sets the
    /// defaults, as the panel's switch does.
    pub(super) fn plan_set_pour_thermal_relief(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        const WHAT: &str = "`set_pour_thermal_relief`";
        let (path, board) = self.board_for(call, operands, WHAT)?;
        let pours = item_ids(operands)?;
        let edits = pour_edits(operands)?;
        if edits.is_empty() {
            let needed = "needs at least one of `on`, `spoke_width` and `air_gap`";
            return Err(format!("{WHAT} {needed}").into());
        }
        check_pours(board, pours)?;
        let command =
            zone_edits_command(board, pours, &edits).map_err(|refusal| refusal.to_string())?;
        let held = pours.to_vec();
        let answer =
            BoardAnswer::read(move |path, engine, _| pour_thermals(path, engine.board(), &held));
        labelled_edit(path, board, command, ids::PCB_PRIM_POUR_THERMAL, answer)
    }

    /// `set_pad_thermal_relief document=.. ids=.. [air_gap=rule|<mm>]
    /// [spoke_width=rule|<mm>] [spokes=rule|<n>]`: footprint pads set their
    /// own values or follow the pour again (`rule`); a value left out is
    /// kept.
    pub(super) fn plan_set_pad_thermal_relief(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        const WHAT: &str = "`set_pad_thermal_relief`";
        let (path, board) = self.board_for(call, operands, WHAT)?;
        let named = item_ids(operands)?;
        let edit = pad_edit(operands)?.ok_or_else(|| {
            format!("{WHAT} needs at least one of `air_gap`, `spoke_width` and `spokes`")
        })?;
        let pads = named_pads(board, named)?;
        let command =
            pad_edit_command(board, &pads, &edit).map_err(|refusal| refusal.to_string())?;
        let held = named.to_vec();
        let answer =
            BoardAnswer::read(move |path, engine, _| pad_thermals(path, engine.board(), &held));
        labelled_edit(path, board, command, ids::PCB_PRIM_POUR_THERMAL, answer)
    }

    /// `set_teardrop_rule document=.. [pads=..] [vias=..] [width_share=..]
    /// [length_share=..]`: a field left out keeps its value.
    pub(super) fn plan_set_teardrop_rule(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.board_for(call, operands, "`set_teardrop_rule`")?;
        let (pads, vias) = (flag(operands, "pads"), flag(operands, "vias"));
        let width = number(operands, "width_share")?;
        let length = number(operands, "length_share")?;
        if pads.is_none() && vias.is_none() && width.is_none() && length.is_none() {
            let reason = "`set_teardrop_rule` needs at least one of `pads`, `vias`, \
                          `width_share` and `length_share`";
            return Err(reason.to_string().into());
        }
        let mut options = board.options.clone();
        let rule = &mut options.teardrops;
        rule.pads = pads.unwrap_or(rule.pads);
        rule.vias = vias.unwrap_or(rule.vias);
        rule.width_share = width.unwrap_or(rule.width_share);
        rule.length_share = length.unwrap_or(rule.length_share);
        rule.check().map_err(|why| why.to_string())?;
        let command = options_command(board, options);
        let label = ids::PCB_BOARD_TEARDROP_RULE_UNDO;
        let answer = BoardAnswer::read(|path, engine, _| teardrop_rule(path, engine.board()));
        labelled_edit(path, board, command, label, answer)
    }

    /// `set_pad_teardrop document=.. ids=.. teardrop=on|off|rule`.
    pub(super) fn plan_set_pad_teardrop(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.board_for(call, operands, "`set_pad_teardrop`")?;
        let pads = item_ids(operands)?;
        let setting = pad_teardrop_setting(operands)?;
        let is_pad = |id: Uuid| pads_named(board, &[id]).next().is_some();
        if let Some(id) = pads.iter().find(|id| !is_pad(**id)) {
            return Err(format!("{id} is not a pad of the board's footprints").into());
        }
        let mut options = board.options.clone();
        for id in pads {
            options.teardrops.set_pad_override(*id, setting);
        }
        let command = options_command(board, options);
        let label = ids::PCB_BOARD_PAD_TEARDROP_UNDO;
        let held = pads.to_vec();
        let answer =
            BoardAnswer::read(move |path, engine, _| pad_teardrops(path, engine.board(), &held));
        labelled_edit(path, board, command, label, answer)
    }
}

/// The command that gives `board` `options`; `None` when it has them.
pub(super) fn options_command(board: &PcbBoard, options: BoardOptions) -> Option<BoardCommand> {
    (board.options != options).then(|| BoardCommand::SetBoardOptions {
        options: Box::new(options),
    })
}

pub(super) fn is_pour(board: &PcbBoard, id: Uuid) -> bool {
    board.zones.iter().any(|z| z.uuid == id && z.is_pour())
}

/// Refused when `ids` names anything but polygon pours of `board`.
pub(super) fn check_pours(board: &PcbBoard, ids: &[Uuid]) -> Result<(), String> {
    if ids.iter().all(|id| is_pour(board, *id)) {
        return Ok(());
    }
    Err("`ids` names polygon pours of the board and nothing else".to_string())
}

/// The plain number operand `name`, `Ok(None)` when not given. A comma is
/// refused with its own reason (#2182).
pub(super) fn number(operands: &OperandValues, name: &str) -> Result<Option<f64>, PlanRefusal> {
    let Some(raw) = text(operands, name) else {
        return Ok(None);
    };
    if is_comma_decimal(raw) {
        let reason = Translatable::new(ids::COMMAND_OPERAND_COMMA_DECIMAL)
            .arg("operand", name.to_string())
            .arg("got", raw.to_string());
        return Err(PlanRefusal::Named(reason));
    }
    let value = raw.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    value
        .map(Some)
        .ok_or_else(|| format!("`{name}` must be a number, not `{raw}`").into())
}

/// The pour edits the operands ask for, the switch first so switching on
/// seeds what the others then set.
fn pour_edits(operands: &OperandValues) -> Result<Vec<ZoneEdit>, String> {
    let length = |name: &str| {
        text(operands, name)
            .map(|raw| {
                operand_mm(raw).ok_or_else(|| {
                    format!("`{name}` is a length above 0 mm the board can store, not `{raw}`")
                })
            })
            .transpose()
    };
    let (switch, width, gap) = (
        flag(operands, "on").map(ZoneEdit::ThermalRelief),
        length("spoke_width")?.map(ZoneEdit::ThermalSpokeWidth),
        length("air_gap")?.map(ZoneEdit::ThermalAirGap),
    );
    Ok([switch, width, gap].into_iter().flatten().collect())
}

/// The pad edit the operands ask for; `None` when none is given.
fn pad_edit(operands: &OperandValues) -> Result<Option<PadEdit>, String> {
    let length = |name: &str| -> Result<Option<Option<f64>>, String> {
        match text(operands, name).map(str::trim) {
            None => Ok(None),
            Some("rule") => Ok(Some(None)),
            Some(raw) => operand_mm(raw).map(|mm| Some(Some(mm))).ok_or_else(|| {
                format!(
                    "`{name}` must be `rule` or a length above 0 mm the board can store, \
                     not `{raw}`"
                )
            }),
        }
    };
    let spokes = match text(operands, "spokes").map(str::trim) {
        None => None,
        Some("rule") => Some(None),
        Some(raw) => Some(Some(raw.parse::<u8>().map_err(|_| {
            format!("`spokes` must be `rule` or a whole number of spokes, not `{raw}`")
        })?)),
    };
    let (air_gap, spoke_width) = (length("air_gap")?, length("spoke_width")?);
    let is_given = air_gap.is_some() || spoke_width.is_some() || spokes.is_some();
    Ok(is_given.then_some(PadEdit::Thermal {
        air_gap,
        spoke_width,
        spokes,
    }))
}

/// A pad's own teardrop setting; `None` follows the rule.
fn pad_teardrop_setting(operands: &OperandValues) -> Result<Option<bool>, String> {
    match text(operands, "teardrop").map(str::trim) {
        Some("on") => Ok(Some(true)),
        Some("off") => Ok(Some(false)),
        Some("rule") => Ok(None),
        Some(other) => Err(format!(
            "`{other}` is not a pad teardrop setting (on, off, rule)"
        )),
        None => Err("`set_pad_teardrop` needs the operand `teardrop`".to_string()),
    }
}

/// A pad's own setting as its operand word.
fn pad_word(setting: Option<bool>) -> &'static str {
    match setting {
        Some(true) => "on",
        Some(false) => "off",
        None => "rule",
    }
}

/// The thermal relief of `pours` as the board holds it.
fn pour_thermals(path: &Path, board: &PcbBoard, pours: &[Uuid]) -> Value {
    let pours: Vec<Value> = board
        .zones
        .iter()
        .filter(|z| pours.contains(&z.uuid))
        .map(|z| {
            json!({
                "id": z.uuid,
                "thermal_relief": z.thermal_relief,
                "spoke_width": z.thermal_width,
                "air_gap": z.thermal_gap,
            })
        })
        .collect();
    json!({ "document": path, "pours": pours })
}

/// The own thermal values of `pads`.
fn pad_thermals(path: &Path, board: &PcbBoard, pads: &[Uuid]) -> Value {
    let pads: Vec<Value> = pads_named(board, pads)
        .map(|p| pad_json(p.uuid, &p.thermal))
        .collect();
    json!({ "document": path, "pads": pads })
}

/// A pad's values in the answer: a number, or `"rule"` where it follows the
/// pour.
fn pad_json(id: Uuid, thermal: &PadThermal) -> Value {
    let or_rule = |v: Option<Value>| v.unwrap_or_else(|| json!("rule"));
    json!({
        "id": id,
        "air_gap": or_rule(thermal.air_gap.map(|v| json!(v))),
        "spoke_width": or_rule(thermal.spoke_width.map(|v| json!(v))),
        "spokes": or_rule(thermal.spokes.map(|n| json!(n))),
    })
}

/// The board's teardrop rule.
fn teardrop_rule(path: &Path, board: &PcbBoard) -> Value {
    let rule = &board.options.teardrops;
    let overrides: Vec<Value> = rule
        .pad_overrides
        .iter()
        .map(|(id, on)| json!({ "id": id, "teardrop": pad_word(Some(*on)) }))
        .collect();
    let rule = json!({
        "pads": rule.pads,
        "vias": rule.vias,
        "width_share": rule.width_share,
        "length_share": rule.length_share,
        "pad_overrides": overrides,
    });
    json!({ "document": path, "teardrop_rule": rule })
}

/// The teardrop setting of `pads`, in the order named.
fn pad_teardrops(path: &Path, board: &PcbBoard, pads: &[Uuid]) -> Value {
    let rule = &board.options.teardrops;
    let pads: Vec<Value> = pads
        .iter()
        .map(|id| {
            json!({
                "id": id,
                "teardrop": pad_word(rule.pad_override(*id)),
                "takes_teardrop": rule.pad_wants(*id),
            })
        })
        .collect();
    json!({ "document": path, "pads": pads })
}
