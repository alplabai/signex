//! A wire or bus run from operands (#2199): checked against the sheet before
//! it lands, then committed through the click's commit, or only reported
//! (`dry_run`). A person watching a click sees what a path touches; a CLI or
//! an agent does not, so the run is applied to a copy of the edit target
//! first. Rules and refusals: `docs/CLI.md`, "Wire intent" and "Bus geometry".

use serde_json::{Value, json};
use signex_net::{
    BusExtra, BusExtraKind, EndSpec, ExtraItem, ExtraKind, JoinedPort, NameChange, RunEnd,
    WireIntent, bus_intent, dangling_bus_ends, wire_intent,
};
use signex_types::schematic::{Point, SchematicSheet, symbol_crossed_by};

use super::name_report::NameReport;
use super::project_names::{aliases_of, needing_merge, project_change_refusal};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::handlers::canvas::{DEFAULT_WIRE_STYLE, bus_commands, wire_commands};
use crate::app::state::PlacedRun;

/// How many touched items a refusal names before it says "and N more".
const NAMED_EXTRAS: usize = 3;

type Segments = Vec<(Point, Point)>;

/// A checked run: its commands, its report, and, in an edit list, the run
/// the list judges once it has run (`agent_edits::final_state`).
type Planned = (Vec<signex_engine::Command>, Value, Option<PlacedRun>);

fn flag(args: &CommandArgs, name: &str) -> bool {
    matches!(args.operand(name), Some(OperandValue::Bool(true)))
}

fn at(p: Point) -> String {
    format!("{},{}", p.x, p.y)
}

pub(super) fn describe(item: &ExtraItem) -> String {
    let what = match item.kind {
        ExtraKind::Pin => format!("pin {}", item.identity),
        ExtraKind::Label => format!("label `{}`", item.identity),
        ExtraKind::Junction => "a junction".to_string(),
        ExtraKind::Wire => "another wire".to_string(),
        ExtraKind::SheetPin => format!("sheet pin {}", item.identity),
        ExtraKind::NoConnect => "a no-connect marker".to_string(),
        ExtraKind::Bus => "a bus".to_string(),
    };
    format!("{what} at {}", at(item.position))
}

/// The refusal for items `what` (a wire, or a label on a pin) would pull in.
pub(super) fn extra_refusal(what: &str, extra: &[ExtraItem]) -> String {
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

/// What a wire's open end is judged against: the items the refusal names.
pub(super) const WIRE_ANCHORS: &str = "a pin, wire, junction or label";

/// One end of the run `start`..`end` as a refusal names it: "`end` 30,10".
pub(super) fn end_text(which: RunEnd, start: Point, end: Point) -> String {
    match which {
        RunEnd::Start => format!("`start` {}", at(start)),
        RunEnd::End => format!("`end` {}", at(end)),
    }
}

pub(super) fn open_refusal(open: &[RunEnd], start: Point, end: Point, what: &str) -> String {
    let ends: Vec<String> = open.iter().map(|e| end_text(*e, start, end)).collect();
    format!(
        "{} {} nothing to connect to ({what}); pass allow_open=true to leave it open",
        ends.join(" and "),
        if open.len() == 1 { "has" } else { "have" }
    )
}

/// Both ends as the caller named them: the reference (when it was a pin
/// reference) and the point it resolved to, so a journal records both.
fn ends_json(args: &CommandArgs, start: Point, end: Point) -> Value {
    let one = |name: &str, p: Point| match args.operand(name) {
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

impl Signex {
    /// The segments the run `start`..`end` makes in the current draw mode:
    /// horizontal and vertical only, and none across a symbol body.
    fn checked_segments(
        &self,
        sheet: &SchematicSheet,
        start: Point,
        end: Point,
        what: &str,
    ) -> Result<Segments, String> {
        checked_segments(self, sheet, start, end, what)
    }

    /// The edit target with `commands` applied, on a copy: nothing real moves.
    pub(super) fn sheet_after(
        sheet: &SchematicSheet,
        commands: &[signex_engine::Command],
    ) -> Result<SchematicSheet, String> {
        sheet_after(sheet, commands)
    }

    /// What the operand `name` named at `at`: the pin, for a pin reference.
    fn end_spec(&self, args: &CommandArgs, name: &str, at: Point) -> EndSpec {
        end_spec(self, args, name, at)
    }

    /// Check the wire run and build its commands and report.
    fn plan_wire(&self, args: &CommandArgs, start: Point, end: Point) -> Result<Planned, String> {
        plan_wire(self, args, start, end)
    }

    /// Check the bus run and build its commands and report. A bus has no net
    /// diff: its connectivity is the bus analysis, not the netlist.
    fn plan_bus(
        &self,
        args: &CommandArgs,
        start: Point,
        end: Point,
    ) -> Result<(Vec<signex_engine::Command>, Value), String> {
        plan_bus(self, args, start, end)
    }

    /// Run a wire (`bus` false) or bus run from its operands: refuse, report
    /// (`dry_run`), or commit as a click does and report.
    pub(super) fn run_segment_operands(
        &mut self,
        args: &CommandArgs,
        start: Point,
        end: Point,
        bus: bool,
    ) -> Result<CommandOutcome, String> {
        run_segment_operands(self, args, start, end, bus)
    }
}

fn checked_segments(
    app: &Signex,
    sheet: &SchematicSheet,
    start: Point,
    end: Point,
    what: &str,
) -> Result<Segments, String> {
    let segments = app.interaction_state.corner_rule.legs(start, end);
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

fn sheet_after(
    sheet: &SchematicSheet,
    commands: &[signex_engine::Command],
) -> Result<SchematicSheet, String> {
    let mut scratch = signex_engine::Engine::new(sheet.clone())
        .map(crate::app::engine_ids::with_app_ids)
        .map_err(|e| e.to_string())?;
    scratch
        .execute_batch(commands.to_vec())
        .map_err(|e| e.to_string())?;
    Ok(scratch.document().clone())
}

fn end_spec(app: &Signex, args: &CommandArgs, name: &str, at: Point) -> EndSpec {
    match args.operand(name) {
        Some(OperandValue::PinRef { designator, pin }) => app
            .pin_ref(designator, pin)
            .map_or_else(|_| EndSpec::at(at), |resolved| resolved.end_spec(at)),
        _ => EndSpec::at(at),
    }
}

fn plan_wire(
    app: &Signex,
    args: &CommandArgs,
    start: Point,
    end: Point,
) -> Result<Planned, String> {
    let before = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?
        .document();
    let segments = app.checked_segments(before, start, end, "wire")?;
    // The person's Tab form is theirs; a run takes the default (#2326).
    let commands = wire_commands(&segments, DEFAULT_WIRE_STYLE);
    let after = Signex::sheet_after(before, &commands)?;
    let intent = wire_intent(
        before,
        &after,
        app.end_spec(args, "start", start),
        app.end_spec(args, "end", end),
    );
    // On a project sheet whose net reaches other sheets the project check
    // alone judges names; the per-sheet verdict only for the rest.
    let sheet_short = intent.short();
    let short = sheet_short && !app.project_judges_names(&after, &[start, end]);
    let names = intent.merged_names();
    let sheet_change: Vec<NameChange> = intent.name_change().into_iter().collect();
    let end_names = intent.end_names.clone();
    let WireIntent {
        extra,
        joined_ports,
        port_shorts,
        open,
        joined,
        net,
        ..
    } = intent;
    if let Some(ports) = port_shorts.first() {
        return Err(port_short_refusal(ports));
    }
    if !extra.is_empty() {
        return Err(extra_refusal("wire", &extra));
    }
    if !joined {
        return Err("the wire does not connect its two ends; nothing was placed".to_string());
    }
    if short && !flag(args, "allow_merge") {
        let set = |names: &[String]| {
            names
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        return Err(format!(
            "the wire would join the nets {} and {}; pass allow_merge=true if that is intended (see docs/CLI.md, \"Why allow_merge\")",
            set(&end_names[0]),
            set(&end_names[1])
        ));
    }
    // Names on other sheets: a name that reaches the net from there counts.
    let project_names = app.project_names(&after, &[start, end])?;
    let name_report = NameReport::of(&sheet_change, &project_names);
    let judged = project_names.allowing(flag(args, "allow_merge"))?;
    let project_judged = judged.is_some();
    let project = judged.unwrap_or_default();
    let rename = needing_merge(&project);
    if let Some(change) = rename
        && !flag(args, "allow_merge")
    {
        return Err(project_change_refusal("wire", start, &change.names));
    }
    // In an edit list a later edit may connect or disconnect an end, so the
    // list judges both ends once every edit has run; a dry run lands nothing.
    let listed = app.document_state.agent_edits.listing && !flag(args, "dry_run");
    if !listed && !open.is_empty() && !flag(args, "allow_open") {
        return Err(open_refusal(&open, start, end, WIRE_ANCHORS));
    }
    let placed = listed.then(|| PlacedRun {
        start,
        end,
        segments: segments.clone(),
        wires: commands.iter().filter_map(placed_wire).collect(),
        allow_open: flag(args, "allow_open"),
        open_when_placed: open,
    });
    // The project's verdict when it judged; else (a loose sheet, a net
    // reaching no other sheet, an incomplete project passed with
    // allow_merge) the sheet's own.
    let merged = match (project_judged, rename) {
        (true, Some(change)) => change.names.clone(),
        (false, _) if sheet_short => names,
        _ => Vec::new(),
    };
    let mut report = json!({
        "ends": ends_json(args, start, end),
        "segments": segments_json(&segments),
        "net": net.map(|n| json!({ "name": n.name, "pins": n.pins })),
        "merged": merged,
        "aliases": aliases_of(&project),
        "joins_ports": joined_ports
            .iter()
            .map(|p| json!({"port": p.port, "net": p.net, "at": p.at}))
            .collect::<Vec<_>>(),
    });
    if let Value::Object(map) = &mut report {
        name_report.add_to(map);
    }
    Ok((commands, report, placed))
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

/// The id a wire command places its wire under.
fn placed_wire(command: &signex_engine::Command) -> Option<uuid::Uuid> {
    match command {
        signex_engine::Command::PlaceWireSegment { wire } => Some(wire.uuid),
        _ => None,
    }
}

fn plan_bus(
    app: &Signex,
    args: &CommandArgs,
    start: Point,
    end: Point,
) -> Result<(Vec<signex_engine::Command>, Value), String> {
    let sheet = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?
        .document();
    let segments = app.checked_segments(sheet, start, end, "bus")?;
    let commands = bus_commands(&segments);
    let after = Signex::sheet_after(sheet, &commands)?;
    let intent = bus_intent(sheet, &after, start, end);
    if !intent.extra.is_empty() {
        return Err(bus_extra_refusal(&intent.extra));
    }
    let merge = intent.merge;
    if merge && !flag(args, "allow_merge") {
        let named: Vec<String> = intent.names.iter().map(|n| format!("`{n}`")).collect();
        return Err(format!(
            "the bus would join the buses {}; pass allow_merge=true if that is intended (see docs/CLI.md, \"Why allow_merge\")",
            named.join(" and ")
        ));
    }
    // Member nets joined across sheets by the run, with names that differ.
    let sheet_change: Vec<NameChange> = intent.name_change().into_iter().collect();
    let project_names = app.project_names(&after, &[start, end])?;
    let name_report = NameReport::of(&sheet_change, &project_names);
    let project = project_names
        .allowing(flag(args, "allow_merge"))?
        .unwrap_or_default();
    if let Some(change) = needing_merge(&project)
        && !flag(args, "allow_merge")
    {
        return Err(project_change_refusal("bus", start, &change.names));
    }
    let open = dangling_bus_ends(sheet, start, end);
    if !open.is_empty() && !flag(args, "allow_open") {
        return Err(open_refusal(
            &open,
            start,
            end,
            "a bus, bus entry, label or sheet entry",
        ));
    }
    let mut report = json!({
        "ends": ends_json(args, start, end),
        "segments": segments_json(&segments),
        "bus": intent.resulting,
        "merged": if merge { intent.names } else { Vec::new() },
        "aliases": aliases_of(&project),
    });
    if let Value::Object(map) = &mut report {
        name_report.add_to(map);
    }
    Ok((commands, report))
}

fn run_segment_operands(
    app: &mut Signex,
    args: &CommandArgs,
    start: Point,
    end: Point,
    bus: bool,
) -> Result<CommandOutcome, String> {
    let (commands, mut report, placed) = if bus {
        let (commands, report) = app.plan_bus(args, start, end)?;
        (commands, report, None)
    } else {
        app.plan_wire(args, start, end)?
    };
    let dry_run = flag(args, "dry_run");
    if !dry_run && !app.apply_engine_commands(commands, false, false) {
        return Err("nothing was placed".to_string());
    }
    if let Some(run) = placed {
        app.document_state.record_placed_run(run);
    }
    if let Value::Object(map) = &mut report {
        map.insert("dry_run".into(), Value::Bool(dry_run));
    }
    Ok(CommandOutcome::Answered(report))
}
