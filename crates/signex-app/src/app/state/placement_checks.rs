//! What an edit from operands asks of the sheet before it lands: where a
//! point operand is, and what the edit would connect or rename. A person
//! watching a click sees it; a CLI or an agent does not, so the edit is
//! applied to a copy of the sheet and the copy is judged. The caller names
//! the sheet; nothing here picks one. Rules: `docs/CLI.md`, "Labels, power
//! ports, junctions and no-connects".

use std::path::Path;

use signex_engine::{Command, Engine};
use signex_net::{ExtraItem, ExtraKind, NameChange};
use signex_types::schematic::{
    DEFAULT_SHEET_GRID_MM, Point, SchematicSheet, hotspot_capture_radius, snap_to_grid,
    snap_to_hotspot,
};

use super::DocumentState;
use super::project_names::{needing_merge, project_change_refusal};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::engine_ids::with_app_ids;

/// How many touched items a refusal names before it says "and N more".
pub(crate) const NAMED_EXTRAS: usize = 3;

/// How many touched items a connection refusal names.
const NAMED_CONTACTS: usize = 3;

/// Where a click at `(x, y)` lands on the sheet at a path.
pub(crate) type SnapOnSheet = fn(&DocumentState, &Path, f64, f64) -> (f64, f64);

impl DocumentState {
    /// The point operand `name`, refused when off the grid of the sheet at
    /// `sheet`.
    pub(crate) fn grid_point<T>(
        &self,
        call: &CallContext<T>,
        sheet: &Path,
        operands: &OperandValues,
        name: &str,
    ) -> Result<Point, String> {
        self.point_where_a_click_lands(call, sheet, operands, name, Self::snap_to_sheet_grid)
    }

    /// The grid of the sheet at `sheet`, read from its engine (#2874); never
    /// the person's.
    pub(crate) fn sheet_grid_mm(&self, sheet: &Path) -> f64 {
        (self.engines.get(sheet)).map_or(DEFAULT_SHEET_GRID_MM, |engine| engine.document().grid_mm)
    }

    /// `(x, y)` on the grid of the sheet at `sheet`, snapping always on.
    pub(crate) fn snap_to_sheet_grid(&self, sheet: &Path, x: f64, y: f64) -> (f64, f64) {
        snap_to_grid((x, y), self.sheet_grid_mm(sheet))
    }

    /// Where a wire lands on the sheet at `sheet`: on its nearest pin end,
    /// wire end or junction within the capture radius of its grid, else on
    /// its grid. Hotspot capture is always on, and the sheet is its engine,
    /// never the render snapshot (#2542, #2874).
    pub(crate) fn snap_wire_on_sheet(&self, sheet: &Path, x: f64, y: f64) -> (f64, f64) {
        let hotspot = self.engines.get(sheet).and_then(|engine| {
            snap_to_hotspot(
                engine.document(),
                Point::new(x, y),
                hotspot_capture_radius(self.sheet_grid_mm(sheet)),
            )
        });
        match hotspot {
            Some(p) => (p.x, p.y),
            None => self.snap_to_sheet_grid(sheet, x, y),
        }
    }

    /// The point operand `name` on the sheet at `sheet`: a pin reference is
    /// that pin's tip, wherever it is; a coordinate is refused unless `snap`
    /// (the sheet's grid, and for a wire its hotspots) leaves it where it is.
    pub(crate) fn point_where_a_click_lands<T>(
        &self,
        call: &CallContext<T>,
        sheet: &Path,
        operands: &OperandValues,
        name: &str,
        snap: SnapOnSheet,
    ) -> Result<Point, String> {
        let (x, y) = match operands.get(name) {
            Some(OperandValue::Point(x, y)) => (x, y),
            Some(OperandValue::PinRef { designator, pin }) => {
                return self
                    .pin_ref_tip(call, sheet, designator, pin)
                    .map_err(|why| format!("`{name}`: {why}"));
            }
            _ => return Err(format!("operand `{name}` is missing")),
        };
        self.landed(sheet, name, (*x, *y), snap)
    }

    /// The point `(x, y)` a caller named `name`, a coordinate only, refused
    /// when off the grid of the sheet at `sheet`.
    pub(crate) fn coordinate_on_grid(
        &self,
        sheet: &Path,
        name: &str,
        at: Point,
    ) -> Result<Point, String> {
        self.landed(sheet, name, (at.x, at.y), Self::snap_to_sheet_grid)
    }

    fn landed(
        &self,
        sheet: &Path,
        name: &str,
        (x, y): (f64, f64),
        snap: SnapOnSheet,
    ) -> Result<Point, String> {
        let (sx, sy) = snap(self, sheet, x, y);
        let nm = |mm: f64| (mm * 1e6).round() as i64;
        if (nm(sx), nm(sy)) != (nm(x), nm(y)) {
            // The snap may be the grid or, for a wire, a nearby pin end, wire
            // end or junction (the electrical grid).
            return Err(format!(
                "`{name}` is not where a click lands (the {} mm grid, and for a wire the electrical grid): a click there lands on {sx},{sy}; pass that point",
                self.sheet_grid_mm(sheet)
            ));
        }
        Ok(Point::new(x, y))
    }

    /// A power port on a pin reference whose tip has no wire end, junction or
    /// label would only touch the pin: pin to pin is no connection (ADR-0002
    /// D5.1), so the port would sit on nothing. Coordinates are unchanged.
    pub(crate) fn refuse_unconnected_pin(
        &self,
        sheet: &Path,
        operands: &OperandValues,
        at: Point,
        what: &str,
    ) -> Result<(), String> {
        let Some(OperandValue::PinRef { designator, pin }) = operands.get("at") else {
            return Ok(());
        };
        // A wire end, junction or label: a no-connect flag is no connection.
        let connected = (self.engines.get(sheet))
            .is_none_or(|e| signex_net::has_connection_anchor(e.document(), at));
        if connected {
            return Ok(());
        }
        Err(format!(
            "a {what} on {designator}.{pin} would touch the pin without connecting; draw a wire to it first or place a label"
        ))
    }

    /// The one check of a point placement (#2199): its real commands are
    /// applied to a copy of the sheet at `sheet` and the copy is judged against
    /// it by the netlist and the bus analysis (`signex_net::placement_intent`).
    /// By pin reference, anything not on the pin's net that would end up on it
    /// is refused with no escape; a name change (two named nets or buses made
    /// one, or a named one gaining a name) is refused unless `allow_merge=true`.
    pub(crate) fn check_placement<T>(
        &self,
        call: &CallContext<T>,
        sheet: &Path,
        operands: &OperandValues,
        at: Point,
        commands: &[Command],
        what: &str,
    ) -> Result<(), String> {
        let Some(engine) = self.engines.get(sheet) else {
            return Ok(());
        };
        let before = engine.document();
        let after = sheet_after(before, commands)?;
        let (pin, subject) = match operands.get("at") {
            Some(OperandValue::PinRef { designator, pin }) => (
                self.pin_ref(call, sheet, designator, pin)
                    .ok()
                    .map(|resolved| resolved.end_spec(at)),
                format!("{what} on {designator}.{pin}"),
            ),
            _ => (None, what.to_string()),
        };
        let intent = signex_net::placement_intent(before, &after, pin);
        if !intent.extra.is_empty() {
            return Err(extra_refusal(&subject, &intent.extra));
        }
        // A no-connect or a power flag never joins nets or adds a name:
        // nothing to judge, and no project to read.
        let power_flag = matches!(
            operands.get("lib_id"),
            Some(OperandValue::Text(id)) if signex_net::is_power_flag(id)
        );
        if what == "no-connect"
            || power_flag
            || matches!(operands.get("allow_merge"), Some(OperandValue::Bool(true)))
        {
            return Ok(());
        }
        // Net names reaching other sheets are the project check's alone; the
        // per-sheet verdict judges bus names and the rest.
        let project_judges = self.project_judges_names(sheet, &after, &[at]);
        if let Some(change) = intent.changes.iter().find(|c| c.bus || !project_judges) {
            return Err(name_change_refusal(what, at, change));
        }
        // Names that reach the net from other sheets.
        let project = self
            .project_name_changes(sheet, &after, &[at], false)?
            .unwrap_or_default();
        match needing_merge(&project) {
            Some(change) => Err(project_change_refusal(what, at, &change.names)),
            None => Ok(()),
        }
    }

    /// The sheet at `sheet` with `commands` applied may touch nothing new: an
    /// edit from operands connects only what it names. `what` is what it
    /// places.
    pub(crate) fn refuse_contacts(
        &self,
        sheet: &Path,
        commands: &[Command],
        what: &str,
    ) -> Result<(), String> {
        let Some(engine) = self.engines.get(sheet) else {
            return Ok(());
        };
        let before = engine.document();
        let after = sheet_after(before, commands)?;
        let contacts = signex_net::placement_contacts(before, &after);
        if contacts.is_empty() {
            return Ok(());
        }
        let named: Vec<String> = contacts.iter().take(NAMED_CONTACTS).map(describe).collect();
        let more = contacts.len().saturating_sub(NAMED_CONTACTS);
        let tail = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        Err(format!(
            "the {what} would land on {}{tail}; an edit from operands connects nothing it does not name, so place it clear and wire it afterwards",
            named.join(", ")
        ))
    }
}

/// `sheet` with `commands` applied, on a copy: nothing real moves.
pub(crate) fn sheet_after(
    sheet: &SchematicSheet,
    commands: &[Command],
) -> Result<SchematicSheet, String> {
    let mut scratch = Engine::new(sheet.clone())
        .map(with_app_ids)
        .map_err(|e| e.to_string())?;
    scratch
        .execute_batch(commands.to_vec())
        .map_err(|e| e.to_string())?;
    Ok(scratch.document().clone())
}

fn describe(item: &ExtraItem) -> String {
    let what = match item.kind {
        ExtraKind::Pin => format!("pin {}", item.identity),
        ExtraKind::Label => format!("label `{}`", item.identity),
        ExtraKind::Junction => "a junction".to_string(),
        ExtraKind::Wire => "another wire".to_string(),
        ExtraKind::SheetPin => format!("sheet pin {}", item.identity),
        ExtraKind::NoConnect => "a no-connect marker".to_string(),
        ExtraKind::Bus => "a bus".to_string(),
    };
    format!("{what} at {},{}", item.position.x, item.position.y)
}

/// The refusal for items `what` (a wire, or a label on a pin) would pull in.
pub(crate) fn extra_refusal(what: &str, extra: &[ExtraItem]) -> String {
    let named: Vec<String> = extra.iter().take(NAMED_EXTRAS).map(describe).collect();
    let more = extra.len().saturating_sub(NAMED_EXTRAS);
    let tail = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    format!(
        "the {what} also touches {}{tail}, which would join them to the net; route around them",
        named.join(", ")
    )
}

/// Why a placement that changes the names of a net or bus is refused.
fn name_change_refusal(what: &str, at: Point, change: &NameChange) -> String {
    let kind = if change.bus { "bus" } else { "net" };
    let set = |names: &[String]| format!("{{{}}}", names.join(", "));
    let tail = "pass allow_merge=true to merge on purpose (see docs/CLI.md, \"Why allow_merge\")";
    match change.before.as_slice() {
        [only] => {
            let added: Vec<&str> = change
                .after
                .iter()
                .filter(|n| !only.contains(n))
                .map(String::as_str)
                .collect();
            format!(
                "a {what} at {},{} would add {} to the {kind} {}; {tail}",
                at.x,
                at.y,
                added.join(", "),
                set(only)
            )
        }
        sets => {
            let named: Vec<String> = sets.iter().map(|s| set(s)).collect();
            format!(
                "a {what} at {},{} would join the {kind}s {}; {tail}",
                at.x,
                at.y,
                named.join(" and ")
            )
        }
    }
}
