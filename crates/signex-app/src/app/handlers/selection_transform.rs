//! Rotate / mirror the selection (Space / Shift+Space, R / Shift+R, X / Y,
//! Active Bar). On a PCB tab the board path in `pcb_placement` takes the
//! request instead. A lone symbol (with or without its own ref/value fields)
//! turns in place about its own origin; any other
//! selection turns about its centre, snapped to the grid, as one engine
//! command (`Command::TransformSelection`).

use signex_engine::pcb::placement::PlacementTransform;
use signex_engine::{Command, MirrorAxis, SelectionTransform};

use signex_types::schematic::BusEntry;

use crate::app::{Signex, Tool};

impl Signex {
    /// Whether a rotate key from `window` (`None`: the main window) bends a
    /// run instead of turning anything: a track run on the board that window
    /// shows, or a wire or bus run when that window shows no board. These are
    /// the checks [`Self::handle_selection_rotate_requested`] makes once that
    /// window's board is swapped in (`bend_board_route`, the board path that
    /// takes every board key, then `is_drawing_wire_run`); they resolve the
    /// window themselves, as a key is judged before the swap.
    pub(crate) fn has_open_run_in(&self, window: Option<iced::window::Id>) -> bool {
        has_open_run_in(self, window)
    }

    /// Rotate the selection 90 degrees on screen. The engine's
    /// `RotateSelection` delta is counter-clockwise on screen for every
    /// symbol (it compensates for mirroring), so clockwise is -90.
    /// With the Bus Entry tool armed the turn applies to the entry about to
    /// be placed instead, and a part on the cursor turns before either.
    pub(crate) fn handle_selection_rotate_requested(&mut self, clockwise: bool) {
        handle_selection_rotate_requested(self, clockwise)
    }

    /// Mirror top to bottom. On a board that is a flip and a half turn.
    pub(crate) fn handle_selection_mirror_x_requested(&mut self) {
        handle_selection_mirror_x_requested(self)
    }

    /// Mirror left to right. On a board that is the flip to the other side.
    pub(crate) fn handle_selection_mirror_y_requested(&mut self) {
        handle_selection_mirror_y_requested(self)
    }

    fn mirror_selection(&mut self, axis: MirrorAxis) {
        mirror_selection(self, axis)
    }

    /// The selection as one bus entry. An entry turns about its bus end, so
    /// it stays on its bus (`position` never moves), rather than about a
    /// grid-snapped centre.
    fn lone_bus_entry(
        &self,
        selected: &[signex_types::schematic::SelectedItem],
    ) -> Option<Vec<signex_types::schematic::SelectedItem>> {
        lone_bus_entry(self, selected)
    }

    /// Re-orient the bus entry about to be placed and refresh its ghost.
    fn set_pending_bus_entry_size(&mut self, turn: impl FnOnce((f64, f64)) -> (f64, f64)) {
        set_pending_bus_entry_size(self, turn)
    }

    /// The selection as a lone symbol, if that is what it is: one symbol,
    /// optionally with its own reference / value fields (box-select and
    /// lasso pick those up with it). Such a selection turns in place about
    /// the symbol's origin rather than about a grid-snapped centre, which
    /// would shift an off-grid symbol.
    fn lone_symbol(
        &self,
        selected: &[signex_types::schematic::SelectedItem],
    ) -> Option<Vec<signex_types::schematic::SelectedItem>> {
        lone_symbol(self, selected)
    }

    /// Turn or mirror the one part `item` about its own origin when its texts
    /// stand where the user put them (#4070), so they go round with it as a
    /// selection's do; false, with nothing done, for any other part, whose
    /// texts the engine autoplaces. A power port's text is fixed to the port.
    pub(crate) fn transform_part_with_placed_texts(
        &mut self,
        item: signex_types::schematic::SelectedItem,
        transform: SelectionTransform,
    ) -> bool {
        transform_part_with_placed_texts(self, item, transform)
    }

    /// Turn `selected` about its bounding-box centre, moved to a pivot
    /// ([`grid_pivot`]) that keeps on-grid pins, wire ends and labels on the
    /// grid; a single-anchor selection turns in place. An
    /// unsupported item refuses the whole action; the engine's reason is
    /// logged to the Messages panel and nothing changes.
    fn transform_selection_about_centre(
        &mut self,
        selected: Vec<signex_types::schematic::SelectedItem>,
        transform: SelectionTransform,
    ) {
        transform_selection_about_centre(self, selected, transform)
    }
}

fn has_open_run_in(app: &Signex, window: Option<iced::window::Id>) -> bool {
    app.is_routing_board_track_in(window)
        || (!app.window_shows_pcb(window) && app.is_drawing_wire_run())
}

fn handle_selection_rotate_requested(app: &mut Signex, clockwise: bool) {
    // On a board a part on the cursor turns, else the selected footprints
    // (#2240, #2364). The board's y axis points down the screen, so a
    // model turn of +90° is clockwise.
    let quarter_turns = if clockwise { 1 } else { -1 };
    // Mid track run the keys bend it as they bend a wire (#2373).
    if app.bend_board_route(clockwise)
        || app.rotate_pcb_part(clockwise)
        || app.transform_pcb_selection(PlacementTransform::Rotate { quarter_turns })
    {
        return;
    }
    // Mid wire or bus run, the rotate keys bend the run instead (#2372):
    // counter-clockwise (Space) flips the corner, clockwise
    // (Shift+Space) steps the corner mode.
    if app.is_drawing_wire_run() {
        let rule = app.interaction_state.corner_rule;
        app.set_corner_rule(if clockwise {
            rule.with_next_mode()
        } else {
            rule.flipped()
        });
        return;
    }
    // A part on the cursor turns instead of the selection.
    if app.rotate_placement(clockwise) {
        return;
    }
    // Space flips the side of a dimension under way (mockup row 157).
    if !clockwise && app.flip_dimension_side() {
        return;
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        let quarter_turns = if clockwise { -1 } else { 1 };
        app.set_pending_bus_entry_size(|size| BusEntry::rotated_size(size, quarter_turns));
        return;
    }
    let selected = app.interaction_state.active_canvas().selected.clone();
    let transform = if clockwise {
        SelectionTransform::RotateClockwise
    } else {
        SelectionTransform::RotateCounterclockwise
    };
    if let Some([part]) = app.lone_symbol(&selected).as_deref()
        && app.transform_part_with_placed_texts(*part, transform)
    {
        return;
    }
    if let Some(item) = app
        .lone_symbol(&selected)
        .or_else(|| app.lone_bus_entry(&selected))
        .or_else(|| only_part_texts(app, &selected))
    {
        app.apply_engine_command(
            Command::RotateSelection {
                items: item,
                angle_degrees: if clockwise { -90.0 } else { 90.0 },
                keep_wires: app.ui_state.move_keeps_wires,
            },
            true,
            true,
        );
        return;
    }
    app.transform_selection_about_centre(selected, transform);
}

fn handle_selection_mirror_x_requested(app: &mut Signex) {
    if app.mirror_pcb_part_top_bottom()
        || app.transform_pcb_selection(PlacementTransform::FlipTopBottom)
    {
        return;
    }
    if app.mirror_placement(MirrorAxis::Vertical) {
        return;
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        app.set_pending_bus_entry_size(BusEntry::flipped_vertical);
        return;
    }
    app.mirror_selection(MirrorAxis::Vertical);
}

fn handle_selection_mirror_y_requested(app: &mut Signex) {
    if app.flip_pcb_part() || app.transform_pcb_selection(PlacementTransform::FlipLeftRight) {
        return;
    }
    if app.mirror_placement(MirrorAxis::Horizontal) {
        return;
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        app.set_pending_bus_entry_size(BusEntry::flipped_horizontal);
        return;
    }
    app.mirror_selection(MirrorAxis::Horizontal);
}

fn mirror_selection(app: &mut Signex, axis: MirrorAxis) {
    let selected = app.interaction_state.active_canvas().selected.clone();
    if let Some([part]) = app.lone_symbol(&selected).as_deref()
        && app.transform_part_with_placed_texts(*part, SelectionTransform::Mirror(axis))
    {
        return;
    }
    if let Some(item) = app
        .lone_symbol(&selected)
        .or_else(|| app.lone_bus_entry(&selected))
    {
        app.apply_engine_command(
            Command::MirrorSelection {
                items: item,
                axis,
                keep_wires: app.ui_state.move_keeps_wires,
            },
            true,
            true,
        );
        return;
    }
    app.transform_selection_about_centre(selected, SelectionTransform::Mirror(axis));
}

/// The selection when it is only part texts (designators, values, parameter
/// texts, #4070): each turns on its own, in place, as the text's own turn,
/// not about a centre (`TransformSelection` leaves a text alone). A power
/// port's text is fixed to the port, so a selection holding one is not.
fn only_part_texts(
    app: &Signex,
    selected: &[signex_types::schematic::SelectedItem],
) -> Option<Vec<signex_types::schematic::SelectedItem>> {
    use signex_types::schematic::SelectedKind;
    let sheet = app.document_state.active_engine()?.document();
    let is_port = |id: uuid::Uuid| (sheet.symbols.iter()).any(|s| s.uuid == id && s.is_power);
    let texts = !selected.is_empty()
        && selected.iter().all(|i| match i.kind {
            SelectedKind::SymbolRefField | SelectedKind::SymbolValField => !is_port(i.uuid),
            SelectedKind::SymbolParamField => true,
            _ => false,
        });
    texts.then(|| selected.to_vec())
}

fn lone_bus_entry(
    app: &Signex,
    selected: &[signex_types::schematic::SelectedItem],
) -> Option<Vec<signex_types::schematic::SelectedItem>> {
    let engine = app.document_state.active_engine()?;
    engine
        .selection_is_single_bus_entry(selected)
        .then(|| selected.to_vec())
}

fn set_pending_bus_entry_size(app: &mut Signex, turn: impl FnOnce((f64, f64)) -> (f64, f64)) {
    let size = turn(app.interaction_state.bus_entry_size);
    app.interaction_state.bus_entry_size = size;
    app.interaction_state.active_canvas_mut().ghost_bus_entry = Some(size);
}

fn lone_symbol(
    app: &Signex,
    selected: &[signex_types::schematic::SelectedItem],
) -> Option<Vec<signex_types::schematic::SelectedItem>> {
    use signex_types::schematic::SelectedKind;
    let mut symbols = selected.iter().filter(|i| i.kind == SelectedKind::Symbol);
    let symbol = *symbols.next()?;
    if symbols.next().is_some() {
        return None;
    }
    let engine = app.document_state.active_engine()?;
    // The part and its own designator, value and parameter texts (#4070).
    let sheet = engine.document();
    let only_own_fields = (selected.iter()).all(|i| sheet.part_of_item(i) == Some(symbol.uuid));
    (only_own_fields && engine.selection_is_single_symbol(&[symbol])).then(|| vec![symbol])
}

fn transform_part_with_placed_texts(
    app: &mut Signex,
    item: signex_types::schematic::SelectedItem,
    transform: SelectionTransform,
) -> bool {
    let Some(engine) = app.document_state.active_engine() else {
        return false;
    };
    let part = (engine.document().symbols.iter())
        .find(|s| s.uuid == item.uuid && s.fields_user_placed && !s.is_power);
    let Some(centre) = part.map(|s| s.position) else {
        return false;
    };
    app.apply_engine_command(
        Command::TransformSelection {
            items: vec![item],
            centre,
            transform,
            keep_wires: app.ui_state.move_keeps_wires,
        },
        true,
        true,
    );
    true
}

fn transform_selection_about_centre(
    app: &mut Signex,
    selected: Vec<signex_types::schematic::SelectedItem>,
    transform: SelectionTransform,
) {
    let Some(engine) = app.document_state.active_engine() else {
        return;
    };
    let Some(centre) = engine.selection_centre(&selected) else {
        // Nothing transformable is selected; let the engine name a
        // sheet symbol / pin / field if that is what blocked it.
        if !selected.is_empty() {
            app.apply_engine_command(
                Command::TransformSelection {
                    items: selected,
                    centre: signex_types::schematic::Point::new(0.0, 0.0),
                    transform,
                    keep_wires: app.ui_state.move_keeps_wires,
                },
                true,
                true,
            );
        }
        return;
    };
    let lone_anchor = engine.selection_anchor_count(&selected) == 1;
    let centre = if lone_anchor {
        // One anchor (a lone label, note, junction...): turn it in place.
        centre
    } else {
        grid_pivot(centre, transform, f64::from(app.ui_state.grid_size_mm))
    };
    app.apply_engine_command(
        Command::TransformSelection {
            items: selected,
            centre,
            transform,
            keep_wires: app.ui_state.move_keeps_wires,
        },
        true,
        true,
    );
}

/// A pivot near `centre` about which `transform` maps grid points to grid
/// points, so an on-grid selection stays on the grid without drifting.
///
/// The bounding-box centre of on-grid points lies on the half-grid lattice.
/// A mirror about a half-grid line keeps grid points on the grid, so the
/// mirrored coordinate is only snapped to the half grid (exact for on-grid
/// selections, so repeated mirrors cancel). A quarter turn keeps grid
/// points on the grid when both pivot coordinates are whole grid steps or
/// both are half steps; a centre that mixes the two (an odd-by-even box) has
/// no drift-free pivot, so its y is moved half a step down.
pub(crate) fn grid_pivot(
    centre: signex_types::schematic::Point,
    transform: SelectionTransform,
    grid: f64,
) -> signex_types::schematic::Point {
    use signex_types::schematic::Point;
    if !grid.is_finite() || grid <= 0.0 {
        return centre;
    }
    let half = grid / 2.0;
    let steps = |v: f64| (v / half).round();
    match transform {
        // `Vertical` flips y (top-bottom), `Horizontal` flips x.
        SelectionTransform::Mirror(MirrorAxis::Vertical) => {
            Point::new(centre.x, steps(centre.y) * half)
        }
        SelectionTransform::Mirror(MirrorAxis::Horizontal) => {
            Point::new(steps(centre.x) * half, centre.y)
        }
        SelectionTransform::RotateClockwise | SelectionTransform::RotateCounterclockwise => {
            let (u, mut v) = (steps(centre.x), steps(centre.y));
            if (u + v).rem_euclid(2.0) != 0.0 {
                v += 1.0;
            }
            Point::new(u * half, v * half)
        }
    }
}

#[cfg(test)]
#[path = "selection_transform_text_tests.rs"]
mod text_tests;
