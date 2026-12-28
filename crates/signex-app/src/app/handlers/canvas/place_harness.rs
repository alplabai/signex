//! The signal harness tools (#1280). Signal Harness draws harness wire
//! segments click by click like the bus tool; Harness Connector is two
//! clicks (the corner of the body, then its width; a second click left of the
//! first turns the tip left); Harness Entry is one click on a connector's
//! flat side. Each placement is one `Command`, so one undo step. What a new
//! connector or entry is called is decided in `signex-types`
//! (`new_connector_type`, `seeded_entries`, `next_entry_name`). Model and
//! rules: `docs/SIGNAL_HARNESSES.md`.

use signex_i18n::{ids, t};
use signex_types::corner::CornerRule;
use signex_types::schematic::{
    DEFAULT_HARNESS_CONNECTOR_WIDTH_MM, DEFAULT_HARNESS_ENTRY_PITCH_MM, HarnessConnector,
    HarnessDefinition, HarnessEntry, HarnessWire, Point, SchematicSheet, new_connector_type,
    next_entry_name, seeded_entries,
};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::engine_ids::next_app_id;
use crate::app::handlers::dock::row_edit::row_edit;
use crate::canvas::ShapePreviewKind;

/// How far outside a connector's body a Harness Entry click still picks it
/// (mm).
const ENTRY_REACH_MM: f64 = 1.27;

/// The commands that place `segments` as harness wires: one per segment.
pub(crate) fn harness_wire_commands(segments: &[(Point, Point)]) -> Vec<signex_engine::Command> {
    segments
        .iter()
        .filter(|(a, b)| a != b)
        .map(|seg| signex_engine::Command::PlaceHarnessWire {
            wire: HarnessWire {
                uuid: uuid::Uuid::now_v7(),
                start: seg.0,
                end: seg.1,
                locked: false,
            },
        })
        .collect()
}

/// A connector with id `uuid` of `harness_type` with its body's corner at
/// `anchor` and its width up to `corner`: a corner left of the anchor turns
/// the tip left. The width is at least one coarse grid step.
pub(crate) fn connector_from_clicks(
    uuid: uuid::Uuid,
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

/// The connector the tool shows at `cursor`, of the type and entries of
/// `template`: with the first click down at `anchor`, the one the second
/// click there places; before it, a default-width connector with its body's
/// corner at the cursor (#4142).
pub(crate) fn previewed_connector(
    anchor: Option<Point>,
    cursor: Point,
    template: &HarnessConnector,
) -> HarnessConnector {
    let (first, second) = match anchor {
        Some(anchor) => (anchor, cursor),
        None => (
            cursor,
            Point::new(cursor.x + DEFAULT_HARNESS_CONNECTOR_WIDTH_MM, cursor.y),
        ),
    };
    let entries = template.entries.clone();
    connector_from_clicks(
        template.uuid,
        first,
        second,
        template.harness_type.clone(),
        entries,
    )
}

impl Signex {
    /// Put the connector the next placement would make (its type and
    /// entries) on the active canvas, for the tool's preview.
    pub(crate) fn arm_harness_connector_ghost(&mut self) {
        arm_harness_connector_ghost(self)
    }

    /// The harness definitions of the project that owns the sheet in view;
    /// empty without one.
    pub(crate) fn harness_definitions_in_view(&self) -> Vec<HarnessDefinition> {
        harness_definitions_in_view(self)
    }

    /// Place harness wire segments from `start` to `end`, bent as `rule`
    /// bends them. The point the last segment ends on and whether the
    /// document changed.
    pub(crate) fn place_harness_wire_at(
        &mut self,
        start: Point,
        end: Point,
        rule: CornerRule,
    ) -> (Point, bool) {
        place_harness_wire_at(self, start, end, rule)
    }

    /// One snapped click of the Harness Connector tool: the first anchors
    /// the body's corner, the second places the connector (the type last
    /// used, else the project's first definition, its entries seeded from
    /// the type's definition) and leaves the tool armed.
    pub(crate) fn harness_connector_click(&mut self, at: Point) {
        harness_connector_click(self, at)
    }

    /// One snapped click of the Harness Entry tool: on (or next to) a
    /// connector's body, add an entry at the nearest slot, named from the
    /// next unused definition entry or `ENTRY_n`.
    pub(crate) fn harness_entry_click(&mut self, at: Point) {
        harness_entry_click(self, at)
    }

    /// Replace the connector `connector.uuid` (a Properties edit). Edits of
    /// one connector in a row are one undo step.
    pub(crate) fn update_harness_connector(&mut self, connector: HarnessConnector) -> bool {
        update_harness_connector(self, connector)
    }

    /// Make the sheet entry `pin` harness-typed (`Some`) or plain again.
    pub(crate) fn set_harness_entry_type(
        &mut self,
        pin: uuid::Uuid,
        harness_type: Option<String>,
    ) -> bool {
        set_harness_entry_type(self, pin, harness_type)
    }

    /// Rename the entry `entry` of the connector `connector` to `name`, as
    /// one undo step of its own (the mismatch fix-it).
    pub(crate) fn rename_harness_entry(
        &mut self,
        connector: uuid::Uuid,
        entry: uuid::Uuid,
        name: &str,
    ) -> bool {
        rename_harness_entry(self, connector, entry, name)
    }
}

fn harness_definitions_in_view(app: &Signex) -> Vec<HarnessDefinition> {
    app.project_in_view()
        .and_then(|id| app.document_state.project_by_id(id))
        .map(|p| p.data.schematic_design.harness_definitions.clone())
        .unwrap_or_default()
}

fn place_harness_wire_at(
    app: &mut Signex,
    start: Point,
    end: Point,
    rule: CornerRule,
) -> (Point, bool) {
    let segments = rule.legs(start, end);
    let commands = harness_wire_commands(&segments);
    let changed = !commands.is_empty() && row_edit(app, RunShown::PLACED_BATCH, commands);
    (segments.last().map(|s| s.1).unwrap_or(end), changed)
}

/// The type and entries the next placed connector takes: the type last
/// used, else the project's first definition, its entries seeded from it.
fn next_connector_kind(app: &Signex) -> (String, Vec<HarnessEntry>) {
    let definitions = app.harness_definitions_in_view();
    let harness_type = new_connector_type(
        app.interaction_state.last_harness_type.as_deref(),
        &definitions,
    );
    let entries = seeded_entries(&harness_type, &definitions, next_app_id);
    (harness_type, entries)
}

fn arm_harness_connector_ghost(app: &mut Signex) {
    let (harness_type, entries) = next_connector_kind(app);
    let origin = Point::new(0.0, 0.0);
    let template = connector_from_clicks(uuid::Uuid::nil(), origin, origin, harness_type, entries);
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.ghost_harness_connector = Some(template);
    canvas.clear_overlay_cache();
}

fn harness_connector_click(app: &mut Signex, at: Point) {
    let Some(anchor) = app.interaction_state.shape_anchor.take() else {
        app.set_shape_anchor(Some((at, ShapePreviewKind::HarnessConnector)));
        return;
    };
    app.set_shape_anchor(None);
    let (harness_type, entries) = next_connector_kind(app);
    let connector = connector_from_clicks(next_app_id(), anchor, at, harness_type.clone(), entries);
    if row_edit(
        app,
        RunShown::ONE_EDIT_OVERLAY_KEPT,
        vec![signex_engine::Command::PlaceHarnessConnector { connector }],
    ) {
        app.interaction_state.last_harness_type = Some(harness_type);
    }
    app.arm_harness_connector_ghost();
}

/// What a Harness Entry click at `at` adds to `sheet`: the connector it
/// lands on (on or next to the body), the entry named from `definitions`,
/// and the slot it goes in; the entry has id `entry_id` (a preview passes
/// the nil id). `None` off every connector.
pub(crate) fn harness_entry_at<'a>(
    sheet: &'a SchematicSheet,
    at: Point,
    definitions: &[HarnessDefinition],
    entry_id: uuid::Uuid,
) -> Option<(&'a HarnessConnector, HarnessEntry, usize)> {
    let c = sheet
        .harness
        .connectors
        .iter()
        .find(|c| c.bounds().expand(ENTRY_REACH_MM).contains(at.x, at.y))?;
    let entry = HarnessEntry {
        uuid: entry_id,
        name: next_entry_name(c, definitions),
    };
    Some((c, entry, c.slot_at(at)))
}

fn harness_entry_click(app: &mut Signex, at: Point) {
    let definitions = app.harness_definitions_in_view();
    let Some((connector_id, entry, index)) = app.document_state.edit_engine().and_then(|e| {
        harness_entry_at(e.document(), at, &definitions, next_app_id())
            .map(|(c, entry, i)| (c.uuid, entry, i))
    }) else {
        crate::diagnostics::log_warning(
            t!(app.ui_state.i18n, ids::HARNESS_MSG_ENTRY_OFF_CONNECTOR).into_string(),
        );
        return;
    };
    row_edit(
        app,
        RunShown::ONE_EDIT_OVERLAY_KEPT,
        vec![signex_engine::Command::PlaceHarnessEntry {
            connector_id,
            entry,
            index,
        }],
    );
}

fn update_harness_connector(app: &mut Signex, connector: HarnessConnector) -> bool {
    row_edit(
        app,
        RunShown::ONE_EDIT,
        vec![signex_engine::Command::UpdateHarnessConnector {
            uuid: connector.uuid,
            connector,
        }],
    )
}

fn set_harness_entry_type(app: &mut Signex, pin: uuid::Uuid, harness_type: Option<String>) -> bool {
    row_edit(
        app,
        RunShown::ONE_EDIT,
        vec![signex_engine::Command::SetHarnessEntryType {
            sheet_pin_id: pin,
            harness_type,
        }],
    )
}

fn rename_harness_entry(
    app: &mut Signex,
    connector: uuid::Uuid,
    entry: uuid::Uuid,
    name: &str,
) -> bool {
    let Some(mut next) = app
        .document_state
        .edit_engine()
        .and_then(|e| e.document().harness.connector(connector).cloned())
    else {
        return false;
    };
    let Some(slot) = next.entries.iter_mut().find(|e| e.uuid == entry) else {
        return false;
    };
    slot.name = name.to_string();
    app.end_directive_edit_run();
    let done = app.update_harness_connector(next);
    app.end_directive_edit_run();
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_right_of_the_first_points_the_tip_right() {
        let c = connector_from_clicks(
            uuid::Uuid::nil(),
            Point::new(10.0, 10.0),
            Point::new(20.16, 30.0),
            "SPI_BUS".into(),
            Vec::new(),
        );
        assert_eq!(c.rotation, 0.0);
        assert!((c.width - 10.16).abs() < 1e-9);
        assert_eq!(c.position, Point::new(10.0, 10.0));
    }

    #[test]
    fn a_second_click_left_of_the_first_points_the_tip_left() {
        let c = connector_from_clicks(
            uuid::Uuid::nil(),
            Point::new(30.0, 10.0),
            Point::new(20.0, 10.0),
            "SPI_BUS".into(),
            Vec::new(),
        );
        assert_eq!(c.rotation, 180.0);
        assert_eq!(c.position, Point::new(20.0, 10.0));
    }

    #[test]
    fn a_zero_length_harness_segment_places_nothing() {
        let p = Point::new(1.0, 1.0);
        assert!(harness_wire_commands(&[(p, p)]).is_empty());
        assert_eq!(harness_wire_commands(&[(p, Point::new(2.0, 1.0))]).len(), 1);
    }
}
