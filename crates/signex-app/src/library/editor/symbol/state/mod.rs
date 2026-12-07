//! Symbol-tab editor state.
//!
//! The editor mutates a typed [`signex_library::Symbol`] primitive
//! in-place. Helpers below operate on a `&mut Symbol` so the
//! dispatcher can call them directly off the active editor state.
//!
//! Selection / hit-test / pin-add / move / delete logic preserves
//! the canvas + AI-stub apply behaviour the pre-refactor `SymbolDoc`
//! had.

use iced::mouse;
use signex_library::{PinOrientation, Symbol, SymbolGraphicKind, SymbolPin};
use signex_types::anchor2d::rotate_vec;
use signex_types::rotation2d::{
    Pose2d, Rotatable2d, RotationPivot, RotationSpace, Vec2d, normalize_angle_rad, rotate_object,
};

/// Coarse pin classification — kept independent of the canonical
/// [`signex_library::PinDirection`] so the AI-stub heuristic can hand back a
/// limited subset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinKind {
    Input,
    Output,
    Bidirectional,
    Power,
    Passive,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldKey {
    Reference,
    Value,
}

/// Selected element on the Symbol canvas — drives delete + drag and
/// the right-dock Properties panel.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SymbolSelection {
    Pin(usize),
    Field(FieldKey),
    /// A placed [`signex_library::SymbolGraphic`] at the given index
    /// in the active symbol's `graphics` vector. Picked up by the
    /// canvas hit-test on Select-tool clicks that miss every pin and
    /// every graphic resize handle but land inside a graphic body.
    Graphic(usize),
    /// All pins and graphics selected together (Ctrl+A). Drag moves
    /// the whole symbol body as a unit; rotate/delete are no-ops so
    /// the user cannot accidentally wipe the entire symbol with a
    /// key press.
    All,
    /// Specific subset of pins and graphics from a rubber-band box
    /// selection. Drag moves the group; delete removes only the
    /// selected items; rotate is a no-op to match `All`.
    Multiple {
        pin_indices: Vec<usize>,
        graphic_indices: Vec<usize>,
    },
}

/// Box selection mode — determined by drag direction.
///
/// `Window` selects items **fully contained** within the box
/// (left-to-right drag, blue outline).
/// `Crossing` selects items that **touch or intersect** the box
/// (right-to-left drag, green outline).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxSelectKind {
    Window,
    Crossing,
}

/// Pivot mode for Symbol graphic rotation.
///
/// `WorldOrigin` preserves legacy behavior where geometry orbits `(0, 0)`.
/// `GeometryCenter` rotates each graphic around its own center.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GraphicRotationPivotMode {
    WorldOrigin,
    GeometryCenter,
}

/// Resize-handle identity for a placed [`signex_library::SymbolGraphic`]. Each
/// variant identifies one grabbable point on the graphic so the
/// canvas can fire [`CanvasAction::MoveGraphicHandle`](super::canvas::CanvasAction::MoveGraphicHandle) with
/// enough context for the dispatcher to mutate the right field.
///
/// Corner ordering for `RectCorner`: `0=TL, 1=TR, 2=BR, 3=BL` in the
/// Standard y-up world (so TL has minx + maxy).
/// Edge ordering for `RectEdge`: `0=Top, 1=Right, 2=Bottom, 3=Left`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GraphicHandle {
    /// Rectangle corner — `0=TL, 1=TR, 2=BR, 3=BL`.
    RectCorner(u8),
    /// Rectangle edge midpoint — `0=Top, 1=Right, 2=Bottom, 3=Left`.
    /// Dragging an edge handle constrains movement to a single axis:
    /// top/bottom change the Y extent, left/right change the X extent.
    RectEdge(u8),
    /// Line endpoint — `0=from, 1=to`.
    LineEndpoint(u8),
    /// Circle radius handle (drawn at `(center.x + radius, center.y)`).
    CircleRadius,
    /// Arc start point on the circumference.
    ArcStart,
    /// Arc end point on the circumference.
    ArcEnd,
    /// Text anchor / `position` field.
    TextAnchor,
    /// Polygon vertex at the given index into `vertices`. A selected
    /// polygon shows one of these per vertex; dragging one moves
    /// only that vertex (mirrors `LineEndpoint`'s per-point drag).
    /// `u32`, not `u16`: a `u16` truncates/wraps for a polygon past
    /// 65535 vertices, colliding two different vertices onto the same
    /// handle id (see `graphic_handles`'s cast, which is `debug_assert`-
    /// guarded against ever needing to saturate).
    PolygonVertex(u32),
    /// Bezier point — `0=start, 1=C1, 2=C2, 3=end`.
    BezierPoint(u8),
    /// Elliptical arc radius grip — `0=X` at `center + (rx, 0)`, `1=Y` at
    /// `center + (0, ry)`.
    EllipseRadius(u8),
}

/// Map a [`GraphicHandle`] to the mouse cursor that should be shown
/// while the cursor hovers over or drags that handle.
pub fn handle_interaction(handle: GraphicHandle) -> mouse::Interaction {
    match handle {
        // TL and BR corners — resize along the \ diagonal.
        GraphicHandle::RectCorner(0) | GraphicHandle::RectCorner(2) => {
            mouse::Interaction::ResizingDiagonallyDown
        }
        // TR and BL corners — resize along the / diagonal.
        GraphicHandle::RectCorner(1) | GraphicHandle::RectCorner(3) => {
            mouse::Interaction::ResizingDiagonallyUp
        }
        // Top and bottom edge midpoints — resize vertically.
        GraphicHandle::RectEdge(0) | GraphicHandle::RectEdge(2) => {
            mouse::Interaction::ResizingVertically
        }
        // Left and right edge midpoints — resize horizontally.
        GraphicHandle::RectEdge(1) | GraphicHandle::RectEdge(3) => {
            mouse::Interaction::ResizingHorizontally
        }
        GraphicHandle::LineEndpoint(_) | GraphicHandle::TextAnchor => mouse::Interaction::Grab,
        GraphicHandle::CircleRadius | GraphicHandle::ArcStart | GraphicHandle::ArcEnd => {
            mouse::Interaction::Crosshair
        }
        _ => mouse::Interaction::Grab,
    }
}

/// Default new-pin layout: place new pins to the right of the body.
pub(crate) const DEFAULT_PIN_LENGTH_MM: f64 = 2.54;

/// v0.13 — SchLib editor active-bar dropdown menu identifier. One
/// per chevron-bearing button on the unified active bar. Mirrors the
/// footprint editor's `FpActiveBarMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymActiveBarMenu {
    Filter,
    Snap,
    Place,
    Select,
    Align,
    /// Place Pin variants (input / output / passive / etc.).
    Pin,
    /// String / Text Frame.
    Text,
    /// Line / Arc / Ellipse / Polygon / Rectangle / Round Rectangle /
    /// Bezier — full SchLib shape set.
    Shapes,
}

/// v0.13 — Per-kind selectable flags for the SchLib editor.
/// Mirrors the footprint editor's SelectionFilter struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolSelectionFilter {
    pub pins: bool,
    pub drawings: bool,
    pub texts: bool,
    pub designators: bool,
    pub values: bool,
    pub parameters: bool,
    pub other: bool,
}

impl Default for SymbolSelectionFilter {
    fn default() -> Self {
        Self {
            pins: true,
            drawings: true,
            texts: true,
            designators: true,
            values: true,
            parameters: true,
            other: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolFilterKind {
    Pins,
    Drawings,
    Texts,
    Designators,
    Values,
    Parameters,
    Other,
}

impl SymbolFilterKind {
    pub const ALTIUM_PILLS: &'static [SymbolFilterKind] = &[
        Self::Pins,
        Self::Drawings,
        Self::Texts,
        Self::Designators,
        Self::Values,
        Self::Parameters,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pins => "Pins",
            Self::Drawings => "Drawings",
            Self::Texts => "Texts",
            Self::Designators => "Designators",
            Self::Values => "Values",
            Self::Parameters => "Parameters",
            Self::Other => "Other",
        }
    }
}

impl SymbolSelectionFilter {
    /// Whether a graphic of this kind is selectable: text graphics
    /// follow the Texts pill, every other shape the Drawings pill.
    pub fn allows_graphic(&self, kind: &SymbolGraphicKind) -> bool {
        match kind {
            SymbolGraphicKind::Text { .. } => self.texts,
            _ => self.drawings,
        }
    }

    /// True when pins, drawings and texts are all selectable.
    pub fn is_unrestricted(&self) -> bool {
        self.pins && self.drawings && self.texts
    }

    pub fn get(&self, kind: SymbolFilterKind) -> bool {
        match kind {
            SymbolFilterKind::Pins => self.pins,
            SymbolFilterKind::Drawings => self.drawings,
            SymbolFilterKind::Texts => self.texts,
            SymbolFilterKind::Designators => self.designators,
            SymbolFilterKind::Values => self.values,
            SymbolFilterKind::Parameters => self.parameters,
            SymbolFilterKind::Other => self.other,
        }
    }

    /// How many kinds of [`SymbolFilterKind::ALTIUM_PILLS`] are on.
    pub fn on_count(&self) -> usize {
        SymbolFilterKind::ALTIUM_PILLS
            .iter()
            .filter(|kind| self.get(**kind))
            .count()
    }

    /// Every kind on (`true`, the filter's All) or every kind off (`false`,
    /// its None).
    pub fn set_all(&mut self, on: bool) {
        *self = Self {
            pins: on,
            drawings: on,
            texts: on,
            designators: on,
            values: on,
            parameters: on,
            other: on,
        };
    }

    pub fn toggle(&mut self, kind: SymbolFilterKind) {
        match kind {
            SymbolFilterKind::Pins => self.pins = !self.pins,
            SymbolFilterKind::Drawings => self.drawings = !self.drawings,
            SymbolFilterKind::Texts => self.texts = !self.texts,
            SymbolFilterKind::Designators => self.designators = !self.designators,
            SymbolFilterKind::Values => self.values = !self.values,
            SymbolFilterKind::Parameters => self.parameters = !self.parameters,
            SymbolFilterKind::Other => self.other = !self.other,
        }
    }
}

/// Highest declared part number across every pin on `sym`, reconciled
/// with the first-class `Symbol.part_count`. `0` (Part Zero) is
/// excluded — it's the special "appears on every part" marker, not a
/// real part. Maxing against `part_count` (rather than reading pins
/// alone) is what lets an empty New Part (no pins yet) survive
/// navigate + save. Returns `1` for symbols with no pins or only Part
/// Zero pins so multi-part wiring still has a sensible "current max
/// part = 1" baseline.
pub fn max_part_number(sym: &Symbol) -> u8 {
    let pin_max = sym
        .pins
        .iter()
        .filter(|p| p.part_number > 0)
        .map(|p| p.part_number)
        .max()
        .unwrap_or(1);
    // `part_count` is the authoritative declared unit count; reconcile
    // it with the highest pin part so an empty New Part (no pins yet)
    // still counts and legacy files never lose a populated part.
    sym.part_count.max(pin_max).max(1)
}

/// Delete sub-part `part` from the symbol: drop its pins, renumber
/// every higher part down by one, and decrement the declared
/// `part_count`. Part 0 (the "appears on every part" marker) and the
/// last remaining part are never deleted. Returns the sub-part the
/// caller should make active after the delete.
pub fn delete_unit(sym: &mut Symbol, part: u8) -> u8 {
    let count = max_part_number(sym);
    if part == 0 || part > count || count <= 1 {
        // Nothing to delete — part 0 is the "every part" marker, an
        // out-of-range `part` (e.g. a stale `active_part` after undo)
        // must not decrement the count, and a single-unit symbol has
        // nothing to drop. Normalise the declared count and clamp the
        // active part to a valid unit.
        sym.part_count = count.max(1);
        return count.max(1);
    }
    sym.pins.retain(|pin| pin.part_number != part);
    for pin in sym.pins.iter_mut() {
        if pin.part_number > part {
            pin.part_number -= 1;
        }
    }
    // Graphics carry a unit too (Phase C1) — prune and renumber them
    // in lockstep with the pins so a deleted unit leaves no orphaned
    // body geometry and higher units' bodies stay aligned with their
    // pins. Shared graphics (part 0) are untouched.
    sym.graphics.retain(|g| g.part_number != part);
    for g in sym.graphics.iter_mut() {
        if g.part_number > part {
            g.part_number -= 1;
        }
    }
    sym.part_count = (count - 1).max(1);
    // Stay on the same slot index if it still exists, else clamp to
    // the new top part.
    part.min(sym.part_count).max(1)
}

/// A graphic is visible/editable in `view` when it is shared (part 0 /
/// body 0) or scoped to that exact unit and body — mirrors pin visibility.
pub fn graphic_on_part(g: &signex_library::SymbolGraphic, view: PartView) -> bool {
    view.shows(g.part_number, g.body_style)
}

/// Whether the graphic at `idx` is part of `sel` — single source of
/// truth for "is this graphic currently selected," shared by the
/// canvas draw path (selection-colour + resize-handle visibility) and
/// the hit-test path (scoping `PolygonVertex` handle hit-testing to
/// the selected polygon only — see `hit_test_graphic_handle`'s doc
/// comment) so the two can never disagree about which graphic is
/// selected.
pub fn graphic_is_selected(sel: &Option<SymbolSelection>, idx: usize) -> bool {
    match sel {
        Some(SymbolSelection::Graphic(i)) => *i == idx,
        Some(SymbolSelection::Multiple {
            graphic_indices, ..
        }) => graphic_indices.contains(&idx),
        Some(SymbolSelection::All) => true,
        _ => false,
    }
}

/// Centroid of a Polygon graphic — the shared anchor definition used
/// by canvas selection-anchor lookup, rotate-pivot geometry-center,
/// and whole-shape translate so all three agree on the same point.
///
/// Area-weighted (the standard shoelace centroid formula), NOT a
/// plain vertex mean: a joined polygon can carry far more vertices on
/// one side than another (e.g. a tessellated arc side contributes ~16
/// points, a straight side contributes 2), and a vertex mean skews
/// the "centre" toward whichever side happens to be more densely
/// subdivided — dragging or rotating the shape then pivots around a
/// point nowhere near its visual middle. Falls back to the vertex
/// mean when the polygon's signed area is ~zero (a bowtie or other
/// degenerate/self-intersecting ring, where the area-weighted formula
/// divides by ~zero) and for the empty list (should not occur —
/// placement always commits >= 3 vertices).
pub fn polygon_centroid(vertices: &[[f64; 2]]) -> [f64; 2] {
    if vertices.is_empty() {
        return [0.0, 0.0];
    }
    let n = vertices.len();
    let mut area_x2 = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for i in 0..n {
        let [x0, y0] = vertices[i];
        let [x1, y1] = vertices[(i + 1) % n];
        let cross = x0 * y1 - x1 * y0;
        area_x2 += cross;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    if area_x2.abs() < 1e-9 {
        return polygon_vertex_mean(vertices);
    }
    // 6 * signed_area == 6 * (area_x2 / 2) == 3 * area_x2.
    let area_x6 = area_x2 * 3.0;
    [cx / area_x6, cy / area_x6]
}

/// Plain vertex mean — [`polygon_centroid`]'s degenerate-ring fallback.
fn polygon_vertex_mean(vertices: &[[f64; 2]]) -> [f64; 2] {
    let n = vertices.len().max(1) as f64;
    let (sx, sy) = vertices
        .iter()
        .fold((0.0, 0.0), |(sx, sy), v| (sx + v[0], sy + v[1]));
    [sx / n, sy / n]
}

/// A pin is visible/editable in `view` when it is shared (Part Zero /
/// body 0) or scoped to that exact unit and body — the interaction-side mirror of
/// `SymbolCanvas::pin_visible_on_active_part`, so click / box-select /
/// handle hit-tests match what the canvas actually draws.
pub fn pin_on_part(pin: &SymbolPin, view: PartView) -> bool {
    view.shows(pin.part_number, pin.body_style)
}

/// Graphic indices the current selection names individually. Shared
/// by the "Join into Polygon" op (`updates::join`) and its
/// context-menu enablement check (`context_menu`) so both agree on
/// exactly which selections name eligible sources.
///
/// `All` (box-select-everything / Ctrl+A / the Select All menu row)
/// resolves to every graphic index visible in `view` — the
/// same [`graphic_on_part`] filter hit-test and box-select already
/// use — rather than the empty `Vec` it used to fall through to,
/// which disabled Join on a perfect ring the user had just selected
/// in full. `Pin` / `Field` still resolve to empty: neither names a
/// graphic.
pub fn join_source_indices(
    sym: &Symbol,
    view: PartView,
    selected: &Option<SymbolSelection>,
) -> Vec<usize> {
    match selected {
        Some(SymbolSelection::Graphic(idx)) => vec![*idx],
        Some(SymbolSelection::Multiple {
            graphic_indices, ..
        }) => graphic_indices.clone(),
        Some(SymbolSelection::All) => (0..sym.graphics.len())
            .filter(|&idx| graphic_on_part(&sym.graphics[idx], view))
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether every graphic `indices` names is a `Line` or an `Arc` — the
/// source-*kind* half of Join-into-Polygon eligibility. `false` for an
/// empty list or any stale index. Exposed separately from
/// [`selection_is_join_eligible`] so a caller that needs to explain
/// *why* a selection is ineligible (as opposed to just gating on it)
/// can tell a kind mismatch apart from the part-number mismatch
/// [`common_graphic_part_number`] checks.
pub fn selection_kinds_are_line_or_arc(sym: &Symbol, indices: &[usize]) -> bool {
    !indices.is_empty()
        && indices.iter().all(|&idx| {
            matches!(
                sym.graphics.get(idx).map(|g| &g.kind),
                Some(SymbolGraphicKind::Line { .. }) | Some(SymbolGraphicKind::Arc { .. })
            )
        })
}

/// The single `part_number` every graphic `indices` names shares, or
/// `None` if `indices` is empty, any index is stale, or they don't all
/// agree. A join across a shared (part 0) shape and one of a unit's
/// own shapes must never silently rescope the shared shape onto just
/// that one unit — shared geometry is admitted by hit-test and
/// box-select on every unit (see `graphic_on_part`), so a non-uniform
/// result disqualifies the whole selection rather than picking a part
/// number to overwrite the other sources with.
pub fn common_graphic_part_number(sym: &Symbol, indices: &[usize]) -> Option<u8> {
    let mut parts = indices
        .iter()
        .map(|&idx| sym.graphics.get(idx).map(|g| g.part_number));
    let first = parts.next()??;
    parts.all(|p| p == Some(first)).then_some(first)
}

/// The body tag a joined polygon takes: the one every graphic in `indices`
/// shares, else `fallback` (the active body) when the sources mix common and
/// body-specific shapes. Keeps a join of alternate-body lines on the
/// alternate body instead of silently moving it to the normal one.
pub fn joined_graphic_body_style(sym: &Symbol, indices: &[usize], fallback: u8) -> u8 {
    let mut bodies = indices
        .iter()
        .filter_map(|&idx| sym.graphics.get(idx).map(|g| g.body_style));
    match bodies.next() {
        Some(first) if bodies.all(|b| b == first) => first,
        _ => fallback,
    }
}

/// Whether `indices` names enough sources to plausibly close into a
/// ring: at least 2 (a lone pair might still fail to chain, but
/// that's a `chain_into_closed_contour` topology diagnosis, not
/// something worth pre-empting here), or exactly 1 *Arc* — a
/// sufficiently large sweep can legitimately self-close via its own
/// tiny chord gap (see `chain.rs`'s `near_full_sweep_arc_*` case). A
/// single `Line` can never close on its own; surfacing that as a
/// chain `OpenChain`/degenerate error would be misleading, so it's
/// disqualified outright instead.
pub fn selection_has_enough_join_sources(sym: &Symbol, indices: &[usize]) -> bool {
    match indices {
        [] => false,
        [idx] => matches!(
            sym.graphics.get(*idx).map(|g| &g.kind),
            Some(SymbolGraphicKind::Arc { .. })
        ),
        _ => true,
    }
}

/// Whether the current selection is eligible for "Join into Polygon":
/// at least one graphic named, every named graphic is a `Line` or an
/// `Arc` (a Rectangle/Circle/Text/Polygon anywhere in the selection
/// disqualifies the whole op), the selection names enough sources to
/// plausibly close (see [`selection_has_enough_join_sources`]), and
/// every named graphic shares the same `part_number` (see
/// [`common_graphic_part_number`] — a selection mixing shared and
/// unit-specific sources disqualifies the whole op too, surfaced by
/// the caller as a distinct status message rather than a silent
/// no-op).
pub fn selection_is_join_eligible(
    sym: &Symbol,
    view: PartView,
    selected: &Option<SymbolSelection>,
) -> bool {
    let indices = join_source_indices(sym, view, selected);
    selection_kinds_are_line_or_arc(sym, &indices)
        && selection_has_enough_join_sources(sym, &indices)
        && common_graphic_part_number(sym, &indices).is_some()
}

/// Whether [`delete_selected`] would actually remove anything for this
/// selection. `None`, `All`, and `Field` are no-ops there (they return
/// `None` without mutating the symbol), so callers gate on this to skip
/// a wasted undo snapshot — mirroring how [`selection_is_join_eligible`]
/// lets `apply_symbol_join` validate before it takes one — and to grey
/// out the context-menu Delete row for a selection it cannot act on.
pub fn selected_is_deletable(selected: &Option<SymbolSelection>) -> bool {
    matches!(
        selected,
        Some(SymbolSelection::Pin(_))
            | Some(SymbolSelection::Graphic(_))
            | Some(SymbolSelection::Multiple { .. })
    )
}

/// Whether [`align_selected_to_grid`] would actually snap anything for
/// this selection. Unlike [`selected_is_deletable`], `All` IS eligible
/// here — aligning to grid never destroys data the way a whole-symbol
/// Delete would, so there's no accidental-wipe concern to guard
/// against. Only `None`/`Field` are true no-ops (Align To Grid is not
/// implemented for fields yet). Callers gate the undo snapshot on this so
/// a no-op Align To Grid press stays clean, mirroring how
/// [`selected_is_deletable`] gates Delete.
pub fn selected_is_alignable(selected: &Option<SymbolSelection>) -> bool {
    !matches!(selected, None | Some(SymbolSelection::Field(_)))
}

/// Add a pin at the given canvas coordinates and return its index in
/// `Symbol::pins`. Auto-assigns the next free numeric pin number and
/// scopes it to the editor's active sub-part and body (`view`).
pub fn add_pin(sym: &mut Symbol, x: f64, y: f64, view: PartView) -> usize {
    let next_num = next_pin_number(sym);
    let mut pin = SymbolPin::new(next_num.clone(), format!("PIN{next_num}"));
    pin.position = [x, y];
    pin.length = DEFAULT_PIN_LENGTH_MM;
    pin.part_number = view.part;
    pin.body_style = view.body_tag();
    sym.pins.push(pin);
    sym.pins.len() - 1
}

/// Pick the next integer pin number — one above the highest numeric
/// pin number, or `"1"` if no numeric pins exist.
fn next_pin_number(sym: &Symbol) -> String {
    let highest = sym
        .pins
        .iter()
        .filter_map(|p| p.number.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    (highest + 1).to_string()
}

mod align;
mod body;
mod context_menu;
mod curve_grips;
mod fields;
mod flip;
mod hit_test;
mod movement;
mod part_view;
mod pin_rows;
mod pin_table_edit;
mod pin_table_ui;
mod props_ui;
mod rect_extent;
mod rotation;
mod selection_history;
mod snap_targets;
#[cfg(test)]
mod tests;

pub use align::{SymbolAlign, align_selected, selected_len};
pub use body::{BodyScope, BodyScopeRow, assign_body, body_assign_targets, body_scope_row};
pub use context_menu::*;
pub use fields::*;
pub use flip::{flip_selected_horizontal, move_selected_by, selected_items};
pub use hit_test::*;
pub use movement::*;
pub use part_view::PartView;
pub use pin_rows::{
    PinFields, PinRow, PinRowChange, RowsApplied, apply_rows, electrical_id, orientation_id,
    parse_paste_fields, parse_paste_mode, parse_pin_rows, unescape_paste,
};
pub use pin_table_edit::{add_table_pin, apply_bulk, apply_paste, drop_pin_selection, remove_pins};
pub use pin_table_ui::{
    PasteDraft, PasteField, PasteMode, PastedRow, PinTableMsg, PinTableUi, parse_mm, paste_preview,
    read_mapped,
};
pub use props_ui::{PartChip, PartStep, SymbolPropsMsg, SymbolPropsTab, SymbolPropsUi};
pub use rect_extent::{rect_end_for_extent, rect_extent};
pub use rotation::*;
pub use selection_history::{SymbolSelectionHistory, SymbolSelectionRecord};
pub use snap_targets::{SnapHit, SnapSkip, SymbolSnapKind, SymbolSnapTargets, nearest_snap_target};
