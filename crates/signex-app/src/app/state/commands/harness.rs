//! The signal harness commands (#4418): `add_harness_wire start=x,y end=x,y
//! [corner=..]`, `add_harness_connector start=x,y end=x,y
//! [harness_type=..]` and `add_harness_entry connector=<id> [name=..]
//! [at=x,y]`, each with `document=<sheet>`. Their builders are the clicks' and
//! the previews' too. Model and rules: `docs/SIGNAL_HARNESSES.md`.

use std::path::Path;

use signex_engine::Command;
use signex_types::corner::CornerRule;
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    DEFAULT_HARNESS_ENTRY_PITCH_MM, HarnessConnector, HarnessDefinition, HarnessEntry, HarnessWire,
    Point, SchematicSheet, new_connector_type, next_entry_name, seeded_entries,
};
use uuid::Uuid;

use super::added_objects::{Added, added_plan};
use super::edit_sheet::plan_on_edit_sheet;
use super::properties::coordinate;
use super::wires::corner_of;
use super::{CommandCall, CommandPlan, PlanRefusal, RunShown, text};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// How far outside a connector's body a Harness Entry click still picks it
/// (mm).
const ENTRY_REACH_MM: f64 = 1.27;

impl DocumentState {
    /// Without `corner` the run bends at 90 degrees, horizontal leg first;
    /// the draw mode is the window's and is never read here.
    pub(super) fn plan_add_harness_wire(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let (start, end) = self.harness_ends(sheet, operands)?;
            let corner = match operands.get("corner") {
                Some(_) => corner_of(operands)?,
                None => CornerRule::default(),
            };
            let segments = corner.legs(start, end);
            let commands = harness_wire_commands(&segments, &mut &call.ids);
            if commands.is_empty() {
                return Err("`start` and `end` are the same point".to_string().into());
            }
            let ids = (commands.iter())
                .filter_map(|command| match command {
                    Command::PlaceHarnessWire { wire } => Some(wire.uuid),
                    _ => None,
                })
                .collect();
            let added = Added {
                kind: "harness_wire",
                ids,
                name: None,
            };
            added_plan(sheet, commands, RunShown::PLACED_BATCH, added)
        })
    }

    /// Without `harness_type` the connector is of the project's first
    /// definition; the type a person used last is the window's.
    pub(super) fn plan_add_harness_connector(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let corners = self.harness_ends(sheet, operands)?;
            let asked = named_text(operands, "harness_type")?;
            let definitions = self.harness_definitions_of(sheet);
            let connector = new_connector(asked, &definitions, corners, &mut &call.ids);
            let own = std::iter::once(connector.uuid);
            let added = Added {
                kind: "harness_connector",
                ids: own
                    .chain(connector.entries.iter().map(|e| e.uuid))
                    .collect(),
                name: Some(connector.harness_type.clone()),
            };
            let commands = vec![Command::PlaceHarnessConnector { connector }];
            added_plan(sheet, commands, RunShown::COMMAND_OVERLAY_KEPT, added)
        })
    }

    /// Without `at` the entry goes after the connector's last one.
    pub(super) fn plan_add_harness_entry(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let id = text(operands, "connector")?;
            let id = Uuid::parse_str(id.trim())
                .map_err(|_| format!("`connector` must be an object id (a uuid), got `{id}`"))?;
            let engine =
                (self.engines.get(sheet)).ok_or_else(|| "no schematic is open".to_string())?;
            let connector = (engine.document().harness.connector(id))
                .ok_or_else(|| format!("no harness connector {id} on this sheet"))?;
            let at = match operands.get("at") {
                Some(_) => {
                    Some(self.coordinate_on_grid(sheet, "at", coordinate(operands, "at")?)?)
                }
                None => None,
            };
            if let Some(at) = at.filter(|at| !is_in_reach(connector, *at)) {
                return Err(format!(
                    "`at` {},{} is not on the harness connector {id}",
                    at.x, at.y
                )
                .into());
            }
            let name = named_text(operands, "name")?;
            let definitions = self.harness_definitions_of(sheet);
            let entry_id = (&call.ids).next_id();
            let (entry, index) = entry_on(connector, at, name, &definitions, entry_id);
            let added = Added {
                name: Some(entry.name.clone()),
                ..Added::one("harness_entry", entry_id)
            };
            let command = entry_command(id, entry, index);
            if let Some(locked) = engine.lock_refusal(&command) {
                return Err(locked.into());
            }
            added_plan(sheet, vec![command], RunShown::COMMAND_OVERLAY_KEPT, added)
        })
    }

    /// `start` and `end` on the sheet's grid. A harness joins connectors and
    /// sheet entries, so neither may name a pin.
    fn harness_ends(
        &self,
        sheet: &Path,
        operands: &OperandValues,
    ) -> Result<(Point, Point), String> {
        let end_of = |name: &str| self.coordinate_on_grid(sheet, name, coordinate(operands, name)?);
        Ok((end_of("start")?, end_of("end")?))
    }

    /// The harness definitions of the project that owns `sheet`; none
    /// without a project.
    fn harness_definitions_of(&self, sheet: &Path) -> Vec<HarnessDefinition> {
        self.document_project(sheet)
            .map(|p| p.data.schematic_design.harness_definitions.clone())
            .unwrap_or_default()
    }
}

/// The text operand `name`, trimmed; `None` when not given, refused blank.
fn named_text<'a>(operands: &'a OperandValues, name: &str) -> Result<Option<&'a str>, String> {
    if !operands.contains_key(name) {
        return Ok(None);
    }
    match text(operands, name)?.trim() {
        "" => Err(format!("`{name}` is empty; give one or leave it out")),
        given => Ok(Some(given)),
    }
}

/// The commands that place `segments` as harness wires: one per segment.
pub(crate) fn harness_wire_commands(
    segments: &[(Point, Point)],
    ids: &mut impl IdSource,
) -> Vec<Command> {
    segments
        .iter()
        .filter(|(a, b)| a != b)
        .map(|seg| Command::PlaceHarnessWire {
            wire: HarnessWire {
                uuid: ids.next_id(),
                start: seg.0,
                end: seg.1,
                locked: false,
            },
        })
        .collect()
}

/// The connector two clicks at `anchor` and `corner` place. Its type is
/// `asked` (the type last used, or the one a command names), else the
/// project's first definition; its entries are that definition's.
pub(crate) fn new_connector(
    asked: Option<&str>,
    definitions: &[HarnessDefinition],
    (anchor, corner): (Point, Point),
    ids: &mut impl IdSource,
) -> HarnessConnector {
    let harness_type = new_connector_type(asked, definitions);
    let entries = seeded_entries(&harness_type, definitions, || ids.next_id());
    connector_from_clicks(ids.next_id(), anchor, corner, harness_type, entries)
}

/// A connector with id `uuid` of `harness_type` with its body's corner at
/// `anchor` and its width up to `corner`: a corner left of the anchor turns
/// the tip left. The width is at least one coarse grid step.
pub(crate) fn connector_from_clicks(
    uuid: Uuid,
    anchor: Point,
    corner: Point,
    harness_type: String,
    entries: Vec<HarnessEntry>,
) -> HarnessConnector {
    let dx = corner.x - anchor.x;
    let width = dx.abs().max(signex_types::schematic::GRID_MM);
    HarnessConnector {
        uuid,
        harness_type,
        position: Point::new(anchor.x.min(corner.x), anchor.y),
        width,
        entry_pitch: DEFAULT_HARNESS_ENTRY_PITCH_MM,
        rotation: if dx < 0.0 { 180.0 } else { 0.0 },
        entries,
        locked: false,
    }
}

/// What a Harness Entry click at `at` adds to `sheet`: the connector it
/// lands on (on or next to the body), the entry named from `definitions`,
/// and the slot it goes in; the entry has id `entry_id` (a preview passes
/// the nil id). `None` off every connector.
pub(crate) fn harness_entry_at<'a>(
    sheet: &'a SchematicSheet,
    at: Point,
    definitions: &[HarnessDefinition],
    entry_id: Uuid,
) -> Option<(&'a HarnessConnector, HarnessEntry, usize)> {
    let c = (sheet.harness.connectors.iter()).find(|c| is_in_reach(c, at))?;
    let (entry, index) = entry_on(c, Some(at), None, definitions, entry_id);
    Some((c, entry, index))
}

/// The command that puts `entry` in slot `index` of the connector `id`.
pub(crate) fn entry_command(id: Uuid, entry: HarnessEntry, index: usize) -> Command {
    Command::PlaceHarnessEntry {
        connector_id: id,
        entry,
        index,
    }
}

fn is_in_reach(connector: &HarnessConnector, at: Point) -> bool {
    connector
        .bounds()
        .expand(ENTRY_REACH_MM)
        .contains(at.x, at.y)
}

/// The entry `id` of `connector` and its slot: the one nearest `at`, else
/// after the last; called `name`, else the next free name.
fn entry_on(
    connector: &HarnessConnector,
    at: Option<Point>,
    name: Option<&str>,
    definitions: &[HarnessDefinition],
    id: Uuid,
) -> (HarnessEntry, usize) {
    let entry = HarnessEntry {
        uuid: id,
        name: name.map_or_else(|| next_entry_name(connector, definitions), str::to_string),
    };
    let index = at.map_or(connector.entries.len(), |at| connector.slot_at(at));
    (entry, index)
}
