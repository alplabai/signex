//! `place_wire` / `draw_wire` and `place_bus` / `draw_bus start=.. end=..
//! [corner=..] [allow_merge=..] [allow_open=..] [dry_run=..] [document=..]`
//! (#2199): a run is applied to a copy of the sheet and judged there before
//! it lands, or only reported (`dry_run`). The builders of its commands are
//! the click's too (`handlers/canvas/place_wire.rs`). Rules and refusals:
//! `docs/CLI.md`, "Wire intent" and "Bus geometry".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_net::{
    BusExtra, BusExtraKind, EndSpec, JoinedPort, RunEnd, WireIntent, bus_intent, dangling_bus_ends,
    wire_intent,
};
use signex_types::corner::{Bend, CornerMode, CornerRule};
use signex_types::object_id::IdSource;
use signex_types::schematic::{Bus, Point, SchematicSheet, Wire, symbol_crossed_by};
use signex_types::theme::Color;

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::placement_checks::{NAMED_EXTRAS, extra_refusal, sheet_after};
use crate::app::state::project_names::{aliases_of, needing_merge, project_change_refusal};

type Segments = Vec<(Point, Point)>;

/// A wire's width in mm (0.0 = the default) and colour (`None` = the theme's).
pub(crate) type WireStyle = (f64, Option<Color>);

/// The style of a wire placed without the Tab form: the project's default
/// width and the theme's colour. An agent or CLI run always places it (#2326).
pub(crate) const DEFAULT_WIRE_STYLE: WireStyle = (0.0, None);

/// What a wire's open end is judged against: the items the refusal names.
pub(crate) const WIRE_ANCHORS: &str = "a pin, wire, junction or label";

/// `corner` for a right angle whose vertical leg comes first: the window's
/// 90° mode after Space. The other values are [`CornerMode`]'s tokens.
const VERTICAL_FIRST: &str = "90_vertical";

/// The names a run gives its net: those it joined, and the aliases.
struct RunNames {
    merged: Vec<String>,
    aliases: Vec<String>,
}

impl DocumentState {
    pub(super) fn plan_place_wire(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            Ok(self.wire_plan(sheet, call, operands)?)
        })
    }

    pub(super) fn plan_place_bus(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            Ok(self.bus_plan(sheet, call, operands)?)
        })
    }

    /// The two ends a wire's operands name on the sheet edits go to.
    pub(crate) fn wire_ends<T>(
        &self,
        call: &CallContext<T>,
        operands: &OperandValues,
    ) -> Result<(Point, Point), String> {
        self.run_ends(call, operands, Self::snap_wire_on_edit_sheet)
    }

    fn run_ends<T>(
        &self,
        call: &CallContext<T>,
        operands: &OperandValues,
        snap: fn(&Self, f64, f64) -> (f64, f64),
    ) -> Result<(Point, Point), String> {
        let start = self.point_where_a_click_lands(call, operands, "start", snap)?;
        let end = self.point_where_a_click_lands(call, operands, "end", snap)?;
        if start == end {
            return Err("`start` and `end` are the same point".to_string());
        }
        Ok((start, end))
    }

    /// The sheet the run is judged on. The router makes the sheet a command
    /// names the edit target, which the shared checks read too.
    fn run_sheet(&self, sheet: &Path) -> Result<&SchematicSheet, String> {
        debug_assert_eq!(self.edit_path(), Some(sheet), "planned on the edit target");
        Ok((self.edit_engine().ok_or("no schematic is open")?).document())
    }

    fn wire_plan(
        &self,
        sheet: &Path,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<SheetPlan, String> {
        let (start, end) = self.wire_ends(call, operands)?;
        let before = self.run_sheet(sheet)?;
        let segments = checked_segments(before, corner_of(operands)?, (start, end), "wire")?;
        let commands = wire_commands(&segments, DEFAULT_WIRE_STYLE, &mut &call.ids);
        let after = sheet_after(before, &commands)?;
        let intent = wire_intent(
            before,
            &after,
            self.end_spec(call, operands, "start", start),
            self.end_spec(call, operands, "end", end),
        );
        let names = self.wire_names(&after, (start, end), &intent, operands)?;
        // In an edit list a later edit may connect or disconnect an end, so the
        // list judges both ends once every edit has run; a dry run lands nothing.
        let listed = self.agent_edits.listing && !flag(operands, "dry_run");
        if !listed && !intent.open.is_empty() && !flag(operands, "allow_open") {
            return Err(open_refusal(&intent.open, start, end, WIRE_ANCHORS));
        }
        let report = json!({
            "ends": ends_json(operands, start, end),
            "segments": segments_json(&segments),
            "net": intent.net.map(|n| json!({ "name": n.name, "pins": n.pins })),
            "merged": names.merged,
            "aliases": names.aliases,
            "joins_ports": intent.joined_ports
                .iter()
                .map(|p| json!({"port": p.port, "net": p.net, "at": p.at}))
                .collect::<Vec<_>>(),
            "dry_run": flag(operands, "dry_run"),
        });
        Ok(run_plan(sheet, commands, report, operands))
    }

    /// What `operands` named the end `name` at `at`: the pin, for a pin
    /// reference.
    fn end_spec(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        name: &str,
        at: Point,
    ) -> EndSpec {
        match operands.get(name) {
            Some(OperandValue::PinRef { designator, pin }) => self
                .pin_ref(call, designator, pin)
                .map_or_else(|_| EndSpec::at(at), |resolved| resolved.end_spec(at)),
            _ => EndSpec::at(at),
        }
    }

    /// Refuse a wire that joins what it was not drawn to, or names that differ
    /// without `allow_merge`; else the names its net has.
    fn wire_names(
        &self,
        after: &SchematicSheet,
        (start, end): (Point, Point),
        intent: &WireIntent,
        operands: &OperandValues,
    ) -> Result<RunNames, String> {
        let allow_merge = flag(operands, "allow_merge");
        if let Some(ports) = intent.port_shorts.first() {
            return Err(port_short_refusal(ports));
        }
        if !intent.extra.is_empty() {
            return Err(extra_refusal("wire", &intent.extra));
        }
        if !intent.joined {
            return Err("the wire does not connect its two ends; nothing was placed".to_string());
        }
        // On a project sheet whose net reaches other sheets the project check
        // alone judges names; the per-sheet verdict only for the rest.
        let sheet_short = intent.short();
        if sheet_short && !allow_merge && !self.project_judges_names(after, &[start, end]) {
            return Err(format!(
                "the wire would join the nets {} and {}; pass allow_merge=true if that is intended (see docs/CLI.md, \"Why allow_merge\")",
                quoted(&intent.end_names[0], ", "),
                quoted(&intent.end_names[1], ", ")
            ));
        }
        // Names on other sheets: a name that reaches the net from there counts.
        let judged = self.project_name_changes(after, &[start, end], allow_merge)?;
        let project_judged = judged.is_some();
        let project = judged.unwrap_or_default();
        let rename = needing_merge(&project);
        if let Some(change) = rename
            && !allow_merge
        {
            return Err(project_change_refusal("wire", start, &change.names));
        }
        // The project's verdict when it judged; else (a loose sheet, a net
        // reaching no other sheet, an incomplete project passed with
        // allow_merge) the sheet's own.
        let merged = match (project_judged, rename) {
            (true, Some(change)) => change.names.clone(),
            (false, _) if sheet_short => intent.merged_names(),
            _ => Vec::new(),
        };
        Ok(RunNames {
            merged,
            aliases: aliases_of(&project),
        })
    }

    /// A bus has no net diff: its connectivity is the bus analysis, not the
    /// netlist.
    fn bus_plan(
        &self,
        sheet: &Path,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<SheetPlan, String> {
        // A bus connects to buses, bus entries and labels, never to a pin.
        if ["start", "end"]
            .iter()
            .any(|name| matches!(operands.get(*name), Some(OperandValue::PinRef { .. })))
        {
            return Err(
                "a bus does not connect to pins; give `start` and `end` as coordinates".to_string(),
            );
        }
        let (start, end) = self.run_ends(call, operands, Self::snap_to_edit_sheet_grid)?;
        let before = self.run_sheet(sheet)?;
        let segments = checked_segments(before, corner_of(operands)?, (start, end), "bus")?;
        let commands = bus_commands(&segments, &mut &call.ids);
        let after = sheet_after(before, &commands)?;
        let intent = bus_intent(before, &after, start, end);
        if !intent.extra.is_empty() {
            return Err(bus_extra_refusal(&intent.extra));
        }
        let allow_merge = flag(operands, "allow_merge");
        if intent.merge && !allow_merge {
            return Err(format!(
                "the bus would join the buses {}; pass allow_merge=true if that is intended (see docs/CLI.md, \"Why allow_merge\")",
                quoted(&intent.names, " and ")
            ));
        }
        // Member nets joined across sheets by the run, with names that differ.
        let project = self
            .project_name_changes(&after, &[start, end], allow_merge)?
            .unwrap_or_default();
        if let Some(change) = needing_merge(&project)
            && !allow_merge
        {
            return Err(project_change_refusal("bus", start, &change.names));
        }
        let open = dangling_bus_ends(before, start, end);
        if !open.is_empty() && !flag(operands, "allow_open") {
            let anchors = "a bus, bus entry, label or sheet entry";
            return Err(open_refusal(&open, start, end, anchors));
        }
        let report = json!({
            "ends": ends_json(operands, start, end),
            "segments": segments_json(&segments),
            "bus": intent.resulting,
            "merged": if intent.merge { intent.names } else { Vec::new() },
            "aliases": aliases_of(&project),
            "dry_run": flag(operands, "dry_run"),
        });
        Ok(run_plan(sheet, commands, report, operands))
    }
}

/// The commands that place `segments` as wires of `style`: one per segment.
pub(crate) fn wire_commands(
    segments: &[(Point, Point)],
    (stroke_width, color): WireStyle,
    ids: &mut impl IdSource,
) -> Vec<Command> {
    segments
        .iter()
        .map(|(start, end)| Command::PlaceWireSegment {
            wire: Wire {
                unknown_columns: Default::default(),
                uuid: ids.next_id(),
                start: *start,
                end: *end,
                stroke_width,
                color,
                locked: false,
            },
        })
        .collect()
}

/// [`wire_commands`] for a bus.
pub(crate) fn bus_commands(segments: &[(Point, Point)], ids: &mut impl IdSource) -> Vec<Command> {
    segments
        .iter()
        .map(|(start, end)| Command::PlaceBus {
            bus: Bus {
                uuid: ids.next_id(),
                start: *start,
                end: *end,
                ..Bus::default()
            },
        })
        .collect()
}

/// The run as one undo step, or only its report on a dry run.
fn run_plan(
    sheet: &Path,
    commands: Vec<Command>,
    report: Value,
    operands: &OperandValues,
) -> SheetPlan {
    let commands = if flag(operands, "dry_run") {
        Vec::new()
    } else {
        commands
    };
    SheetPlan {
        sheet: sheet.to_path_buf(),
        commands,
        answer: SheetAnswer::Planned(report),
        shown: RunShown::PLACED_BATCH,
        asked: AskedAs::Operands,
        notices: Vec::new(),
    }
}

/// How the operand `corner` bends the run. The shell fills it from the
/// window's draw mode when the caller left it out.
pub(crate) fn corner_of(operands: &OperandValues) -> Result<CornerRule, String> {
    let name = text(operands, "corner")?.trim();
    if name.eq_ignore_ascii_case(VERTICAL_FIRST) {
        return Ok(CornerRule::default().flipped());
    }
    let mode = CornerMode::from_token(name)
        .or_else(|| (name == "free").then_some(CornerMode::FreeAngle))
        .ok_or_else(|| {
            let tokens = CornerMode::ALL.map(CornerMode::token).join(", ");
            format!("`corner` is one of {tokens} or {VERTICAL_FIRST}, not `{name}`")
        })?;
    Ok(CornerRule {
        mode,
        is_flipped: false,
    })
}

/// The value of `corner` that bends as `rule` does.
pub(crate) fn corner_token(rule: CornerRule) -> &'static str {
    match rule.bend() {
        Bend::HorizontalFirst => CornerMode::Ortho90.token(),
        Bend::VerticalFirst => VERTICAL_FIRST,
        Bend::DiagonalFirst => CornerMode::Angle45Start.token(),
        Bend::DiagonalLast => CornerMode::Angle45End.token(),
        Bend::Straight => CornerMode::FreeAngle.token(),
    }
}

pub(crate) fn flag(operands: &OperandValues, name: &str) -> bool {
    matches!(operands.get(name), Some(OperandValue::Bool(true)))
}

/// The segments of the run: horizontal and vertical only, and none across a
/// symbol body.
fn checked_segments(
    sheet: &SchematicSheet,
    rule: CornerRule,
    (start, end): (Point, Point),
    what: &str,
) -> Result<Segments, String> {
    let segments = rule.legs(start, end);
    if segments.is_empty() {
        return Err("`start` and `end` are the same point".to_string());
    }
    for (a, b) in &segments {
        let tol = 1e-6;
        if (a.x - b.x).abs() > tol && (a.y - b.y).abs() > tol {
            return Err(format!(
                "only horizontal and vertical segments; the draw mode would run a diagonal {what} from {} to {}: give points on one row or column, or use the Ortho90 draw mode",
                at(*a),
                at(*b)
            ));
        }
    }
    for (a, b) in &segments {
        if let Some(sym) = symbol_crossed_by(sheet, *a, *b) {
            let name = if sym.is_power {
                format!("the power port {}", sym.value)
            } else {
                sym.reference.clone()
            };
            return Err(format!(
                "the {what} from {} to {} crosses the body of {name}",
                at(*a),
                at(*b)
            ));
        }
    }
    Ok(segments)
}

fn at(p: Point) -> String {
    format!("{},{}", p.x, p.y)
}

fn quoted(names: &[String], between: &str) -> String {
    let named: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    named.join(between)
}

fn bus_extra_refusal(extra: &[BusExtra]) -> String {
    let named: Vec<String> = extra
        .iter()
        .take(NAMED_EXTRAS)
        .map(|item| {
            let what = match item.kind {
                BusExtraKind::Bus | BusExtraKind::Label => item.identity.clone(),
                BusExtraKind::Entry => "a bus entry".to_string(),
            };
            format!("{what} at {}", at(item.position))
        })
        .collect();
    let more = extra.len().saturating_sub(NAMED_EXTRAS);
    let tail = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    format!(
        "the bus also touches {}{tail}, which would join them to the run; route around them",
        named.join(", ")
    )
}

/// The refusal for power ports of different values on one named pin's tip:
/// the wire would join them, a short.
fn port_short_refusal(ports: &[JoinedPort]) -> String {
    let mut nets: Vec<String> = Vec::new();
    for port in ports {
        let net = format!("`{}`", port.net);
        if !nets.contains(&net) {
            nets.push(net);
        }
    }
    let named: Vec<String> = ports
        .iter()
        .map(|p| format!("{} ({})", p.port, p.net))
        .collect();
    let at = ports.first().map_or("", |p| p.at.as_str());
    format!(
        "the wire would join the nets {}: the power ports {} share the tip of {at}, and joining them would short them; move one of the ports",
        nets.join(" and "),
        named.join(" and ")
    )
}

/// One end of the run `start`..`end` as a refusal names it: "`end` 30,10".
pub(crate) fn end_text(which: RunEnd, start: Point, end: Point) -> String {
    match which {
        RunEnd::Start => format!("`start` {}", at(start)),
        RunEnd::End => format!("`end` {}", at(end)),
    }
}

pub(crate) fn open_refusal(open: &[RunEnd], start: Point, end: Point, what: &str) -> String {
    let ends: Vec<String> = open.iter().map(|e| end_text(*e, start, end)).collect();
    format!(
        "{} {} nothing to connect to ({what}); pass allow_open=true to leave it open",
        ends.join(" and "),
        if open.len() == 1 { "has" } else { "have" }
    )
}

/// Both ends as the caller named them: the reference (when it was a pin
/// reference) and the point it resolved to, so a journal records both.
fn ends_json(operands: &OperandValues, start: Point, end: Point) -> Value {
    let one = |name: &str, p: Point| match operands.get(name) {
        Some(OperandValue::PinRef { designator, pin }) => {
            json!({"ref": format!("{designator}.{pin}"), "at": [p.x, p.y]})
        }
        _ => json!({"at": [p.x, p.y]}),
    };
    json!([one("start", start), one("end", end)])
}

fn segments_json(segments: &[(Point, Point)]) -> Value {
    Value::Array(
        segments
            .iter()
            .map(|(a, b)| json!([a.x, a.y, b.x, b.y]))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every draw mode, flipped or not, has a value that draws the same legs.
    #[test]
    fn a_corner_value_bends_as_the_draw_mode_it_was_filled_from() {
        let (start, end) = (Point::new(0.0, 0.0), Point::new(10.0, 4.0));
        for mode in CornerMode::ALL {
            for is_flipped in [false, true] {
                let rule = CornerRule { mode, is_flipped };
                let value = OperandValue::Text(corner_token(rule).to_string());
                let operands = OperandValues::from([("corner".to_string(), value)]);
                let read = corner_of(&operands).expect("a corner value");
                assert_eq!(read.legs(start, end), rule.legs(start, end), "{rule:?}");
            }
        }
    }
}
