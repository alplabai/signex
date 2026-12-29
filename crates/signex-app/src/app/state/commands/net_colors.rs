//! The net colours of a named sheet: `color_net at=x,y color=#rrggbb
//! document=..` colours the net whose wire is under the point, and
//! `clear_all_net_colors document=..` clears them all. The pen, the palette
//! and the Clear rows make their colours here too
//! (`handlers/editing_commands/net_colors.rs`).

use std::collections::HashMap;
use std::path::Path;

use signex_engine::Command;
use signex_i18n_ids::{Translatable, ids};
use signex_types::schematic::SchematicSheet;
use signex_types::theme::Color;
use uuid::Uuid;

use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, named,
};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::schematic::wire_point::wire_at;
use crate::app::state::DocumentState;

type NetColors = HashMap<Uuid, Color>;

impl DocumentState {
    pub(super) fn plan_color_net(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let at = operands.get("at");
        if matches!(at, Some(OperandValue::PinRef { .. })) {
            let reason = "`color_net` takes `at` as a coordinate, not a pin reference";
            return Err(reason.to_string().into());
        }
        let (Some(OperandValue::Point(x, y)), Some(OperandValue::Color(r, g, b))) =
            (at, operands.get("color"))
        else {
            let reason = "`color_net` needs the operands `at` and `color`";
            return Err(reason.to_string().into());
        };
        let path = named(call)?.sheet("`color_net`")?;
        // The run names the channel view before a colour the net has.
        let is_channel_view = self.compiled_design.shown_channel(path).is_some();
        self.plan_net_colors(path, Vec::new(), |sheet| {
            let net = net_elements_in(sheet, *x, *y);
            if net.is_empty() {
                return Err(format!("there is no wire at {x},{y}"));
            }
            let colors = net_colors_with(sheet, &net, Color::new(*r, *g, *b, 255));
            if colors == sheet.net_colors && !is_channel_view {
                return Err("the net already has that colour".to_string());
            }
            Ok(colors)
        })
    }

    pub(super) fn plan_clear_all_net_colors(
        &self,
        call: &CommandCall,
        _operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let path = named(call)?.sheet("`clear_all_net_colors`")?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let cleared =
            Translatable::new(ids::NOTICE_NET_COLORS_CLEARED).arg("name", name.into_owned());
        let notices = vec![Notice::new(NoticeLevel::Info, cleared)];
        self.plan_net_colors(path, notices, |sheet| {
            if has_painted_element(sheet) {
                Ok(NetColors::new())
            } else {
                Err("there are no net colours to clear".to_string())
            }
        })
    }

    /// Give the sheet at `path` the net colours `colors` makes from it.
    fn plan_net_colors(
        &self,
        path: &Path,
        notices: Vec<Notice>,
        colors: impl FnOnce(&SchematicSheet) -> Result<NetColors, String>,
    ) -> Result<CommandPlan, PlanRefusal> {
        let colors = (self.engines.get(path))
            .ok_or_else(|| "no schematic is open".to_string())
            .and_then(|engine| colors(engine.document()))
            .map_err(|reason| PlanRefusal::OnSheet {
                sheet: path.to_path_buf(),
                reason: Box::new(reason.into()),
            })?;
        Ok(CommandPlan::Sheet(SheetPlan {
            sheet: path.to_path_buf(),
            commands: vec![Command::SetNetColors { colors }],
            answer: SheetAnswer::Ran,
            shown: RunShown::ONE_EDIT,
            asked: AskedAs::Operands,
            notices,
        }))
    }
}

/// The net colours of `sheet` with `elements` (wire and junction ids) in
/// `color`; an alpha of 0 takes their colour away.
pub(crate) fn net_colors_with(
    sheet: &SchematicSheet,
    elements: &[Uuid],
    color: Color,
) -> NetColors {
    let mut colors = sheet.net_colors.clone();
    for id in elements {
        if color.a == 0 {
            colors.remove(id);
        } else {
            colors.insert(*id, color);
        }
    }
    colors
}

/// Does the sheet hold a colour for a wire or junction it has? (A colour kept
/// for a deleted element is not on screen, so clearing it is no visible edit.)
pub(crate) fn has_painted_element(sheet: &SchematicSheet) -> bool {
    (sheet.wires.iter().map(|w| w.uuid))
        .chain(sheet.junctions.iter().map(|j| j.uuid))
        .any(|id| sheet.net_colors.contains_key(&id))
}

/// The wires and junctions of the net whose wire passes through (`x`, `y`)
/// on `sheet`; empty when no wire is there. Net membership comes from the
/// connectivity core (`signex_net::flood_net_elements`), the one build_netlist
/// and ERC read.
pub(crate) fn net_elements_in(sheet: &SchematicSheet, x: f64, y: f64) -> Vec<Uuid> {
    wire_at(sheet, x, y)
        .and_then(|wire| signex_net::flood_net_elements(sheet, wire))
        .map(|f| f.wires.into_iter().chain(f.junctions).collect())
        .unwrap_or_default()
}
