//! Wire, bus and bus-entry commits as plain-value methods (#1930). The
//! click handler keeps the drawing state (first click anchors, the next
//! click commits from it); these place what one commit adds.

use signex_types::corner::CornerRule;
use signex_types::schematic::{Bus, BusEntry, Point, Wire};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;

/// A wire's width in mm (0.0 = the default) and colour (`None` = the theme's).
type WireStyle = (f64, Option<signex_types::theme::Color>);

/// The style of a wire placed without the Tab form: the project's default
/// width and the theme's colour. An agent or CLI run always places it (#2326).
pub(crate) const DEFAULT_WIRE_STYLE: WireStyle = (0.0, None);

/// The style a new wire takes: each override of the wire it starts on wins
/// over `base` (the Tab form's or the default); a field the start wire does
/// not override keeps `base` (docs/DECISIONS.md, 2026-11-21).
fn inherited_style(base: WireStyle, start: Option<WireStyle>) -> WireStyle {
    let Some((width, color)) = start else {
        return base;
    };
    (if width != 0.0 { width } else { base.0 }, color.or(base.1))
}

/// The commands that place `segments` as wires of `style` (width, colour):
/// one per segment.
pub(crate) fn wire_commands(
    segments: &[(Point, Point)],
    (stroke_width, color): (f64, Option<signex_types::theme::Color>),
) -> Vec<signex_engine::Command> {
    segments
        .iter()
        .map(|seg| signex_engine::Command::PlaceWireSegment {
            wire: Wire {
                unknown_columns: Default::default(),
                uuid: uuid::Uuid::now_v7(),
                start: seg.0,
                end: seg.1,
                stroke_width,
                color,
                locked: false,
            },
        })
        .collect()
}

/// [`wire_commands`] for a bus.
pub(crate) fn bus_commands(segments: &[(Point, Point)]) -> Vec<signex_engine::Command> {
    segments
        .iter()
        .map(|seg| signex_engine::Command::PlaceBus {
            bus: Bus {
                uuid: uuid::Uuid::now_v7(),
                start: seg.0,
                end: seg.1,
                ..Bus::default()
            },
        })
        .collect()
}

impl Signex {
    /// Place wire segments from `start` to `end`, both already snapped, bent
    /// as `rule` bends them. The point the last segment ends on, which the
    /// next segment starts from, and whether the document changed.
    pub(crate) fn place_wire_at(
        &mut self,
        start: Point,
        end: Point,
        rule: CornerRule,
    ) -> (Point, bool) {
        place_wire_at(self, start, end, rule)
    }

    /// Place one straight wire from `start` to `end` as typed in the Tab
    /// form (#2532): one undo step. Whether the document changed; a wire
    /// whose ends meet (the same 1 µm point, `signex_net::pt_key`) is not
    /// placed.
    pub(crate) fn place_wire_segment(&mut self, start: Point, end: Point) -> bool {
        place_wire_segment(self, start, end)
    }

    /// Width and colour of the wire at `at`: one ending there, else the one
    /// whose body it is on, picked as `signex_net::wire_at_point` picks the
    /// wire a label joins. `None` on no wire.
    pub(crate) fn wire_style_at(&self, at: Point) -> Option<WireStyle> {
        wire_style_at(self, at)
    }

    /// The width and colour the next wire is placed with: what the Tab form
    /// of the Wire tool holds, else the default width and no colour.
    pub(crate) fn wire_placement_style(&self) -> (f64, Option<signex_types::theme::Color>) {
        wire_placement_style(self)
    }

    /// [`Self::place_wire_at`] for a bus.
    pub(crate) fn place_bus_at(
        &mut self,
        start: Point,
        end: Point,
        rule: CornerRule,
    ) -> (Point, bool) {
        place_bus_at(self, start, end, rule)
    }

    /// Place a bus entry of `size` at `at`. Its bus end snaps onto the
    /// nearest bus within one grid step; off a bus it lands on `at`.
    pub(crate) fn place_bus_entry_at(&mut self, at: Point, size: (f64, f64)) -> bool {
        place_bus_entry_at(self, at, size)
    }
}

fn place_wire_at(app: &mut Signex, start: Point, end: Point, rule: CornerRule) -> (Point, bool) {
    let segments = rule.legs(start, end);
    let style = inherited_style(
        app.wire_placement_style(),
        app.interaction_state.wire_start_style,
    );
    let commands = wire_commands(&segments, style);
    let changed = !commands.is_empty() && row_edit(app, RunShown::PLACED_BATCH, commands);
    (segments.last().map(|s| s.1).unwrap_or(end), changed)
}

fn place_wire_segment(app: &mut Signex, start: Point, end: Point) -> bool {
    if signex_net::pt_key(&start) == signex_net::pt_key(&end) {
        return false;
    }
    // Inside a route the typed wire takes the route's start style.
    let start_style = if app.interaction_state.wire_drawing {
        app.interaction_state.wire_start_style
    } else {
        app.wire_style_at(start)
    };
    let style = inherited_style(app.wire_placement_style(), start_style);
    let commands = wire_commands(&[(start, end)], style);
    row_edit(app, RunShown::PLACED_BATCH, commands)
}

fn wire_style_at(app: &Signex, at: Point) -> Option<WireStyle> {
    let sheet = app.document_state.edit_engine()?.document();
    let id = signex_net::wire_at_point(sheet, &at)?;
    let wire = sheet.wires.iter().find(|w| w.uuid == id)?;
    Some((wire.stroke_width, wire.color))
}

fn wire_placement_style(app: &Signex) -> (f64, Option<signex_types::theme::Color>) {
    match &app.document_view.panel_ctx.pre_placement {
        Some(pp) if pp.kind == crate::panels::PrePlacementKind::Wire => {
            (pp.wire_width.stroke_mm(), pp.wire_color)
        }
        _ => DEFAULT_WIRE_STYLE,
    }
}

fn place_bus_at(app: &mut Signex, start: Point, end: Point, rule: CornerRule) -> (Point, bool) {
    let segments = rule.legs(start, end);
    let commands = bus_commands(&segments);
    let changed = !commands.is_empty() && row_edit(app, RunShown::PLACED_BATCH, commands);
    (segments.last().map(|s| s.1).unwrap_or(end), changed)
}

fn place_bus_entry_at(app: &mut Signex, at: Point, size: (f64, f64)) -> bool {
    let position = app
        .document_state
        .edit_engine()
        .and_then(|engine| {
            signex_types::schematic::snap_to_bus(
                &engine.document().buses,
                at,
                crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm),
            )
        })
        .unwrap_or(at);
    let bus_entry = BusEntry {
        uuid: uuid::Uuid::now_v7(),
        position,
        size,
    };
    row_edit(
        app,
        RunShown::PLACED,
        vec![signex_engine::Command::PlaceBusEntry { bus_entry }],
    )
}
