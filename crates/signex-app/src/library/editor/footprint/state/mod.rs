//! Footprint editor in-memory state.
//!
//! The canvas state derives from a typed
//! [`signex_library::Footprint`] primitive — pad geometry mirrors
//! `Footprint::pads: Vec<Pad>`. Two-way sync runs through
//! [`FootprintEditorState::sync_pads_to_primitive`] so the dispatcher
//! keeps the primitive authoritative.
//!
//! The draft's file is always current (#3314): an edit changes the canvas
//! pads, and the document writes them into the active footprint before the
//! edit settles (`FootprintDocument::write_pads_into_draft`). The pads here
//! are the file's projection plus the editor-side sketch links.
//!
//! Submodules:
//! - [`pad`] — `EditorPad`, `PadStackUi`, `NextPadDefaults`, `PadSide`,
//!   `CourtyardRect`, `ShapeParamMap`, `AlignOp`.
//! - `courtyard` — the outline-following courtyard.
//! - [`mode`] — `EditorMode`, `FpActiveBarMenu`, `PadStackTab`.
//! - [`context_menu`] — right-click menu state types.
//! - [`placement`] — `PlacementInput*`, `PlaceArcPending`.
//! - [`selection`] — `selected_pad_indices`, the shared selection union.
//! - [`tool`] — `PadsTool`, `SketchTool`, `ToolPending`.
//! - [`selection_filter`] — `SelectionFilter`, `SelectionFilterKind`.
//! - [`snap_options`] — `SnapOptions`, `GridDef`, `Guide*`, `SnapSubTab`,
//!   `SnappingMode`, `GridDisplay`.

mod board_backdrop;
pub mod board_checks;
pub mod canvas_text;
pub mod conflict;
pub mod context_menu;
mod courtyard;
#[cfg(test)]
mod courtyard_tests;
mod grid_manager;
#[cfg(test)]
mod grid_manager_tests;
pub mod mode;
pub mod pad;
pub mod pad_link;
pub mod pad_scope;
mod pad_scope_values;
mod pad_source;
pub mod pad_thermal;
pub mod placement;
pub mod properties_view;
pub mod selection;
pub mod selection_filter;
mod selection_filter_draft;
pub mod selection_memo;
pub mod silk_selection;
pub mod sketch_overlay;
pub mod snap_options;
pub mod tool;
mod zoom_request;

pub use board_backdrop::{BackdropTrack, BoardBackdrop};
pub use board_checks::{CheckLine, CheckStatus, check_lines, check_lines_against};
pub use canvas_text::SketchCanvasText;
pub use context_menu::{
    FootprintContextAction, FootprintContextMenuState, FootprintContextSubmenu,
    FootprintContextTarget, PadClipboardOp,
};
pub use grid_manager::GridManagerView;
pub use mode::{EditorMode, FpActiveBarMenu, PadStackTab};
pub use pad::{
    AlignOp, CourtyardRect, DEFAULT_THROUGH_HOLE_DRILL_MM, EditorPad, NextPadDefaults,
    PadPassthrough, PadSide, PadStackUi, ShapeParamMap,
};
pub use pad_link::{LinkedPad, PadLinkFocus, PadLinkMsg, PadLinkOffer};
pub use pad_scope_values::{ScopeMargin, ScopeNumber, ScopeValue, ScopeValues};
pub use pad_source::{
    InstanceOverrides, PadAttribute, PadInstance, PadPatternKind, PadSketchSource,
};
pub use pad_thermal::PadThermalField;
pub use placement::{PlaceArcPending, PlacementInput, PlacementInputKind};
pub use properties_view::{
    COURTYARD_LINE_WIDTH_BUFFER, FOOTPRINT_HEIGHT_BUFFER, PAD_CLEARANCE_BUFFER,
    SILK_LINE_WIDTH_BUFFER, pad_field, pad_field_buffer_key, sketch_pad_field_buffer_key,
};
pub use selection_filter::{FpSelectionMode, SelectionFilter, SelectionFilterKind};
pub use sketch_overlay::SketchOverlay;
pub use snap_options::{
    GridDef, GridDisplay, Guide, GuideAxis, SnapOptions, SnapSubTab, SnappingMode,
};
pub use tool::{PadsTool, SketchTool, ToolPending};
pub use zoom_request::ZoomRequest;

// What a board sketch snaps to on its board (#2518).
pub use board_backdrop::{BackdropCourtyard, BackdropPad, PadCopper};
pub use snap_options::BoardFeatureSnaps;

use signex_library::{Footprint, LayerId};

use super::layers::LayerVisibility;

/// Slack on each side of the pad bounding box when auto-fitting the
/// courtyard polygon.
pub(crate) const COURTYARD_SLACK_MM: f64 = 0.25;

/// v0.14 — typed-delta "Move Selection By X, Y" modal. `None` on
/// `FootprintEditorState::move_by_modal` means the modal is closed. The
/// dialog is the one both library editors open (`library::editor::move_by`).
pub use crate::library::editor::move_by::{MoveByInput, MoveByModal};

/// #370 — "Align…" dialog state. `None` on
/// [`FootprintEditorState::align_modal`] means the modal is closed.
///
/// The dialog is a pure composition shell over the existing
/// [`AlignOp`] variants — it introduces no new geometry. The user picks
/// at most one horizontal op and at most one vertical op (each
/// `None` = "leave that axis untouched"); Confirm applies both chosen
/// ops under a SINGLE undo snapshot (see `updates::active_bar`). The two
/// axes are independent — horizontal ops touch only X, vertical ops only
/// Y — so applying both in sequence equals picking the two concrete
/// dropdown rows one at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlignModal {
    /// Chosen horizontal op ([`AlignOp::Left`] / [`AlignOp::CenterH`] /
    /// [`AlignOp::Right`] / [`AlignOp::DistributeH`]), or `None` to
    /// leave the X axis untouched.
    pub horizontal: Option<AlignOp>,
    /// Chosen vertical op ([`AlignOp::Top`] / [`AlignOp::CenterV`] /
    /// [`AlignOp::Bottom`] / [`AlignOp::DistributeV`]), or `None` to
    /// leave the Y axis untouched.
    pub vertical: Option<AlignOp>,
}

/// Live, in-memory state of the Footprint canvas — drives interaction
/// and rendering. The authoritative pad list lives on
/// `ComponentPreviewState.footprint.pads`; this struct mirrors it for
/// the canvas's hit-test + draw layer.
///
/// `PartialEq` is intentionally NOT derived: Phase 5.3 added
/// `sketch_solver` / `last_solve` whose underlying types in
/// `signex-sketch` don't implement `PartialEq`.
#[derive(Debug, Clone)]
pub struct FootprintEditorState {
    pub pads: Vec<EditorPad>,
    pub layer_visibility: LayerVisibility,
    /// `Some(idx)` while a pad is selected. With multi-select, this
    /// is the **primary** selection — the pad whose properties drive
    /// the right-dock Properties panel form. Extra rubber-band /
    /// ctrl-click selections live in `selected_pads_extra`.
    pub selected_pad: Option<usize>,
    /// v0.27 — Altium-style additional pads in the selection.
    /// Highlighted on canvas like `selected_pad` but don't drive the
    /// Properties form. Cleared whenever `selected_pad` is replaced
    /// via a non-multi action (single click on a different pad,
    /// click on empty canvas, Esc).
    pub selected_pads_extra: Vec<usize>,
    /// v0.27 — `true` while the Lasso Select tool is armed. Each
    /// canvas left-click appends a world-mm vertex to
    /// `lasso_vertices`. Right-click / Esc commits the polygon: any
    /// pad whose centre falls inside selects via
    /// `FootprintSelectPads`. After commit / cancel, both this flag
    /// and the vertex list reset.
    pub lasso_mode_active: bool,
    /// v0.27 — vertex stash for the Lasso Select tool. World mm.
    pub lasso_vertices: Vec<(f64, f64)>,
    /// v0.27 — `true` while the Touching Line tool is armed. Each
    /// click is one of two endpoints; after the second click, the
    /// line segment is intersected against every pad bbox and all
    /// hits are multi-selected.
    pub touching_line_active: bool,
    /// v0.27 — first endpoint of the in-flight touching line, in
    /// world mm. `None` before the first click; reset after commit
    /// / cancel.
    pub touching_line_first: Option<(f64, f64)>,
    /// v0.27 — most recent left-click world position on a pad.
    /// Drives Select overlapped / Select next dropdown items so
    /// they can find the stack of pads at that location and cycle
    /// through them.
    pub last_click_world_mm: Option<(f64, f64)>,
    /// `true` when the courtyard polygon should track the pad bbox.
    pub auto_fit_courtyard: bool,
    pub courtyard_mm: Option<CourtyardRect>,
    /// Outline-following courtyard polygon, world mm, set by
    /// `recompute_courtyard_outline`. Read it through `courtyard_outline`,
    /// which hides it once the pads change.
    pub courtyard_outline_mm: Option<Vec<(f64, f64)>>,
    /// The pads `courtyard_outline_mm` was computed from.
    pub(super) courtyard_outline_pads: Vec<[f64; 5]>,
    /// Last known cursor world position in mm.
    pub cursor_mm: Option<(f64, f64)>,
    /// The canvas camera's scale (pixels per mm) as the last cursor event
    /// reported it. The camera itself lives in the canvas widget; this copy
    /// feeds the status bar's zoom readout (#1789).
    pub view_px_per_mm: f32,
    /// The camera's offset as the same events reported it, `screen = world
    /// · view_px_per_mm + view_offset_px`: the floating Back to pad link
    /// sits beside its pad by it (Caner 2026-11-28, #3244).
    pub view_offset_px: [f32; 2],
    /// Phase 5.3: which editor mode the user has switched to.
    pub mode: EditorMode,
    /// Phase 5.3: shared LM solver config.
    pub sketch_solver: signex_sketch::solver::Solver,
    /// Output of the most recent solve.
    pub last_solve: Option<signex_sketch::solver::FullSolveOutput>,
    /// The solve a failed one cleared from `last_solve`, kept for the
    /// parameters preview to draw dimmed as the last good bake (#2856).
    /// Nothing else reads it; a successful bake drops it.
    pub last_good_solve: Option<signex_sketch::solver::FullSolveOutput>,
    /// Bookkeeping for the off-thread drag solve (#1047).
    pub sketch_solve: super::sketch_solve_task::SketchSolveSlot,
    /// The last solve's and bake's warnings and the refused tool clicks
    /// since, worded at view time (#2571).
    pub solve_warnings: Vec<super::sketch_warning::SketchWarning>,
    /// Warnings already sent to the Messages panel, so a re-solve during a
    /// drag does not repeat the same line on every frame.
    pub logged_solve_warnings: Vec<super::sketch_warning::LoggedWarning>,
    /// Centre Points a switch to Polar minted (#2596), removed again when
    /// the pattern leaves Polar and nothing uses them. Each undo step keeps
    /// the set as it was (`selection_memo`), so undo and redo give it back
    /// (#3232). Session only: after a reload such a centre counts as drawn
    /// and stays.
    pub switch_minted_centres: std::collections::HashSet<signex_sketch::id::SketchEntityId>,
    /// #1073 — set on open when every sketch pad carries the pre-#1052
    /// all-false pad stack, so the Properties panel offers to restore it.
    /// Cleared when the user dismisses the offer; whether the offer still
    /// applies is re-derived from the sketch, so an undo brings it back.
    pub legacy_pad_stack_offered: bool,
    /// Constraints the last rejected edit conflicted with (painted red).
    pub conflict: conflict::ConflictHighlight,
    /// v0.22 Phase E3+E4 → v0.23 — `Some(id)` when the user is hovering
    /// a specific row in the Conflicts list.
    pub conflicts_row_hovered: Option<signex_sketch::id::ConstraintId>,
    /// v0.13.2 — currently-active sketch tool.
    pub active_tool: SketchTool,
    /// v0.13.2 — transient state for multi-click tools.
    pub tool_pending: ToolPending,
    /// v0.13.3 — currently-selected sketch entity.
    pub selected_sketch: Option<signex_sketch::id::SketchEntityId>,
    /// v0.13.3 — secondary selected sketch entity.
    pub selected_sketch_secondary: Option<signex_sketch::id::SketchEntityId>,
    /// v0.27 — Altium / Fusion-style multi-select for sketch
    /// entities. Populated by the sketch-mode rubber-band release +
    /// Ctrl/Shift modifier clicks. Drawn with the same selection
    /// highlight as `selected_sketch`. Cleared whenever a single-
    /// click select fires without a modifier.
    pub selected_sketch_extra: Vec<signex_sketch::id::SketchEntityId>,
    /// v0.13.3 — Dimension tool's pending value (text input).
    pub dimension_input: String,
    /// v0.14 — typed-delta "Move Selection By" modal. `None` = closed.
    /// Two erasable string buffers (same pattern as `dimension_input`)
    /// so typing "-" / "." mid-entry doesn't fight an f64 binding.
    pub move_by_modal: Option<MoveByModal>,
    /// #370 — "Align…" dialog. `None` = closed. Holds the chosen
    /// per-axis ops; Confirm composes the existing [`AlignOp`] variants
    /// under one history snapshot (see [`AlignModal`]).
    pub align_modal: Option<AlignModal>,
    /// v0.15 — Pads-mode tool.
    pub pads_tool: PadsTool,
    /// v0.16.1 — sticky construction-mode toggle.
    pub construction_mode: bool,
    /// v0.22 Phase A5 — Centerline-mode mint flag.
    pub centerline_mode: bool,
    /// v0.16.1 — TAB pause-during-placement.
    pub placement_paused: bool,
    /// v0.16.3 — defaults applied to the next pad created via
    /// `PadsTool::PlacePad`.
    pub next_pad_defaults: NextPadDefaults,
    /// v0.17.0 — empty-canvas Snap Options.
    pub snap_options: SnapOptions,
    /// v0.18.15.1 — first click of an in-flight Place Track gesture.
    pub track_first: Option<(f64, f64)>,
    /// v0.18.15.3 — Place Arc 3-click gesture state.
    pub place_arc_pending: PlaceArcPending,
    /// v0.18.15.4 — Place Polygon vertex stash.
    pub place_polygon_vertices: Vec<(f64, f64)>,
    /// v0.18.18 — currently-selected silk-front graphic index.
    pub selected_silk_f: Option<usize>,
    /// The selected `layer_graphics` entries, by index (#3133).
    pub selected_layer_graphics: Vec<usize>,
    /// The board layer ids whose `layer_graphics` the canvas hides (#3133).
    pub hidden_layer_ids: Vec<String>,
    /// v0.18.20 — Altium-style guide lines.
    pub guides: Vec<Guide>,
    /// v0.18.21 — Altium-style grid table.
    pub grids: Vec<GridDef>,
    /// v0.18.21 — index into `grids` of the active row.
    pub active_grid_idx: usize,
    /// The Grid Manager's open menus, fields and drag (#3284).
    pub grid_view: GridManagerView,
    /// v0.18.25.1 — mirror of the global `ui_state.snap_enabled`
    /// status-bar toggle.
    pub global_snap_disabled: bool,
    /// v0.18.13 — Altium Selection Filter pill row state.
    pub selection_filter: SelectionFilter,
    /// v0.27 — rubber-band selection mode (Inside / Touching /
    /// Outside) sourced from the active-bar Selection Mode picker.
    /// Drives the `box_select` release picker in `canvas/mod.rs`.
    pub selection_mode_2d: FpSelectionMode,
    /// v0.18.13 — active sub-tab in the Snap Options section.
    pub snap_subtab: SnapSubTab,
    /// v0.18.13 — Snapping 3-state.
    pub snapping_mode: SnappingMode,
    /// v0.13 — Open active-bar dropdown menu. `None` = no menu open.
    pub active_bar_menu: Option<FpActiveBarMenu>,
    /// v0.20 — Pad Stack panel tab.
    pub pad_stack_tab: PadStackTab,
    /// v0.24 Phase 1 (Track D) — live numeric input during sketch-tool
    /// placement.
    pub placement_input: Option<PlacementInput>,
    /// v0.14-footprint — the *inactive* (stashed) placement-input
    /// fields while the user Tab-cycles a multi-dimension tool. The
    /// focused field always lives in `placement_input` (so the
    /// existing char-append / consume logic needs no rework); Tab
    /// rotates the focused field out to here and pulls the next one
    /// in. Holds 0..N entries: empty for single-field tools, one for
    /// Line (len/angle) & Rectangle (w/h), two for Rounded-Rect
    /// (w/h/radius).
    pub placement_input_others: Vec<PlacementInput>,
    /// v0.25 polish — per-input verbatim buffers for Properties-panel
    /// numeric fields.
    pub numeric_buffers: std::collections::HashMap<String, String>,
    /// v0.26 — right-click canvas context menu.
    pub context_menu: Option<FootprintContextMenuState>,
    /// v0.26-C — one-shot "fit canvas to content" request.
    pub fit_pending: bool,
    /// The zoom pill's last `-` / `+` click, applied once by the canvas.
    pub zoom_request: ZoomRequest,
    /// The pointer as the edge pan reads it, and the pan the widget-held
    /// camera owes (#2872).
    pub edge_pan: crate::canvas::EdgePanLink,
    /// Set when this editor edits a board sketch (#2234): the board drawn
    /// under the sketch. Which host the editor serves is read through
    /// `sketch_host()` (#2518), never from this field directly.
    pub board_backdrop: Option<std::sync::Arc<BoardBackdrop>>,
    /// The field or callout under the pointer in the Properties panel
    /// illustration. View state: it never dirties the tab.
    pub properties_hover: signex_widgets::property_illustration::IllustrationHover,
    /// The sketch mode exit set: bake preview, discard confirmation and
    /// the footprint as sketch mode found it (#2518).
    pub sketch_exit: super::sketch_mode::SketchExit,
    /// The sketch parameters table, when open (mockup row 189); boxed, it is rarely
    /// open.
    pub parameters_table: Option<Box<super::parameters_table::ParametersTableState>>,
    /// The words the sketch canvas draws, rendered by the app per language.
    pub canvas_text: SketchCanvasText,
    /// Values edited on the drawing, the constraint menu, the selected pattern.
    pub sketch_overlay: SketchOverlay,
    /// The pad an Edit in Sketch came from (mockup row 192); read it through `live_pad_link`.
    pub pad_link: Option<PadLinkFocus>,
    /// A patterned pad edit waiting for "This pad / All pads" (mockup row 192,
    /// item D1); the held value is read through `shown_pad`, never `pads`.
    pub pad_scope: Option<Box<pad_scope::PadScopePrompt>>,
    /// The remembered answer of the scope switch (mockup row 221): `This pad`
    /// or `All pads` apply a patterned pad edit without asking; `None` asks
    /// each time (decision 9). Never stored in the file.
    pub pad_scope_switch: Option<pad_scope::PadScope>,
    /// A shape pick on a custom pad waiting for "Replace outline / Keep
    /// outline" (mockup row 219); the pad list never holds the new shape.
    pub custom_shape_change: Option<Box<pad_scope::CustomShapeChange>>,
    /// The Renumber Pads tool while it runs (mockup row 220); never stored.
    pub renumber: Option<Box<super::renumber::RenumberSession>>,
    /// The mode the 3D toggle returns to (mockup row 187); set when 3D is entered.
    pub mode_before_3d: EditorMode,
    /// The selection each undo step of the document gives back (#2326).
    pub selection_memo: selection_memo::SelectionMemo,
}

/// Pixels per mm at the canvas's "100%" zoom, picked so a 5x5 mm SOT-23
/// fits comfortably in a 600px-wide tab.
pub const DEFAULT_PX_PER_MM: f32 = 30.0;

impl FootprintEditorState {
    /// The canvas zoom as a percentage, `100.0` at [`DEFAULT_PX_PER_MM`].
    pub fn zoom_percent(&self) -> f64 {
        f64::from(self.view_px_per_mm) / f64::from(DEFAULT_PX_PER_MM) * 100.0
    }

    /// A pad or sketch tool is armed, or a drag is in flight: the pointer
    /// at a canvas edge pans the view (#2872).
    pub fn edge_pan_armed(&self) -> bool {
        let pads_tool =
            matches!(self.mode, EditorMode::Normal) && self.pads_tool != PadsTool::Select;
        let sketch_tool =
            matches!(self.mode, EditorMode::Sketch) && self.active_tool != SketchTool::Select;
        pads_tool || sketch_tool || self.edge_pan.is_dragging()
    }

    /// Keep the current pad and sketch picks, and the centres the kind
    /// switch minted, as what the undo step `step` gives back.
    pub fn remember_selection(&mut self, step: &std::sync::Arc<u64>) {
        let selection = selection_memo::StepSelection {
            pad: self.selected_pad,
            sketch: self.selected_sketch,
            sketch_secondary: self.selected_sketch_secondary,
        };
        self.selection_memo
            .remember(step, selection, self.switch_minted_centres.clone());
    }

    /// [`Self::from_footprint`] for a switch to another footprint of the
    /// same document. The zoom pill's request carries over, so the canvas
    /// never sees its number go back and swallow a click, and so does the
    /// selection memo, which serves the document's whole history.
    pub fn switched_to(fp: &Footprint, previous: &Self) -> Self {
        Self {
            zoom_request: previous.zoom_request,
            selection_memo: previous.selection_memo.clone(),
            ..Self::from_footprint(fp)
        }
    }

    /// Build canvas state from the primitive's pad list.
    pub fn from_footprint(fp: &Footprint) -> Self {
        let mut pads: Vec<EditorPad> = fp.pads.iter().map(EditorPad::from_pad).collect();
        // Rebuild the sketch link from the sketch — `from_pad` cannot,
        // and without it every mirror early-returns after a reopen.
        pad::relink_pads_to_sketch(&mut pads, fp);
        if let Some(sketch) = fp.sketch.as_ref() {
            super::pad_to_sketch::seed_pads_from_sketch_attrs(&mut pads, sketch);
        }
        let mut s = Self::with_pads(pads);
        s.legacy_pad_stack_offered = fp
            .sketch
            .as_ref()
            .is_some_and(|sketch| !super::pad_stack_check::legacy_default_pads(sketch).is_empty());
        s.recompute_courtyard();
        s
    }

    /// Empty state — used for brand-new components and as the fallback
    /// when the binding has no footprint primitive yet.
    pub fn empty() -> Self {
        let mut s = Self::with_pads(Vec::new());
        s.recompute_courtyard();
        s
    }

    /// Internal constructor shared by `from_footprint` + `empty`.
    /// Centralising the field-by-field defaulting kills the giant
    /// duplicated builder block that used to live in both call sites.
    fn with_pads(pads: Vec<EditorPad>) -> Self {
        Self {
            pads,
            layer_visibility: LayerVisibility::default(),
            selected_pad: None,
            selected_pads_extra: Vec::new(),
            lasso_mode_active: false,
            lasso_vertices: Vec::new(),
            touching_line_active: false,
            touching_line_first: None,
            last_click_world_mm: None,
            // v0.26-I — auto-courtyard mode removed; courtyard is
            // authored explicitly via silk graphic / sketch entity.
            auto_fit_courtyard: false,
            courtyard_mm: None,
            courtyard_outline_mm: None,
            courtyard_outline_pads: Vec::new(),
            cursor_mm: None,
            view_px_per_mm: DEFAULT_PX_PER_MM,
            view_offset_px: [0.0, 0.0],
            mode: EditorMode::Normal,
            sketch_solver: signex_sketch::solver::Solver {
                clock: super::sketch_solve_task::host_clock,
                ..Default::default()
            },
            last_solve: None,
            last_good_solve: None,
            sketch_solve: super::sketch_solve_task::SketchSolveSlot::default(),
            solve_warnings: Vec::new(),
            logged_solve_warnings: Vec::new(),
            switch_minted_centres: std::collections::HashSet::new(),
            legacy_pad_stack_offered: false,
            conflict: conflict::ConflictHighlight::default(),
            conflicts_row_hovered: None,
            active_tool: SketchTool::default(),
            tool_pending: ToolPending::default(),
            selected_sketch: None,
            selected_sketch_secondary: None,
            selected_sketch_extra: Vec::new(),
            dimension_input: String::new(),
            move_by_modal: None,
            align_modal: None,
            pads_tool: PadsTool::default(),
            construction_mode: false,
            centerline_mode: false,
            placement_paused: false,
            next_pad_defaults: NextPadDefaults::default(),
            snap_options: SnapOptions::default(),
            track_first: None,
            place_arc_pending: PlaceArcPending::default(),
            place_polygon_vertices: Vec::new(),
            selected_silk_f: None,
            selected_layer_graphics: Vec::new(),
            hidden_layer_ids: Vec::new(),
            guides: Vec::new(),
            grids: vec![GridDef::from_snap_options(&SnapOptions::default())],
            active_grid_idx: 0,
            grid_view: GridManagerView::default(),
            global_snap_disabled: false,
            selection_filter: SelectionFilter::default(),
            selection_mode_2d: FpSelectionMode::default(),
            snap_subtab: SnapSubTab::default(),
            snapping_mode: SnappingMode::default(),
            active_bar_menu: None,
            pad_stack_tab: PadStackTab::default(),
            placement_input: None,
            placement_input_others: Vec::new(),
            numeric_buffers: std::collections::HashMap::new(),
            context_menu: None,
            fit_pending: false,
            zoom_request: ZoomRequest::default(),
            edge_pan: Default::default(),
            board_backdrop: None,
            properties_hover: Default::default(),
            sketch_exit: Default::default(),
            parameters_table: None,
            canvas_text: SketchCanvasText::default(),
            sketch_overlay: SketchOverlay::default(),
            pad_link: None,
            pad_scope: None,
            pad_scope_switch: None,
            custom_shape_change: None,
            renumber: None,
            mode_before_3d: EditorMode::Normal,
            selection_memo: Default::default(),
        }
    }

    /// Bounding box of the entire footprint (pads + courtyard) in mm.
    pub fn content_bbox_mm(&self) -> Option<(f64, f64, f64, f64)> {
        let mut bbox: Option<(f64, f64, f64, f64)> = None;
        let mut expand = |x0: f64, y0: f64, x1: f64, y1: f64| {
            bbox = Some(match bbox {
                Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
                None => (x0, y0, x1, y1),
            });
        };
        for pad in &self.pads {
            let (x0, y0, x1, y1) = pad.rotated_aabb_mm();
            expand(x0, y0, x1, y1);
        }
        if let Some(c) = self.courtyard_mm {
            expand(c.min_x, c.min_y, c.max_x, c.max_y);
        }
        if let Some((x0, y0, x1, y1)) = self
            .board_backdrop
            .as_deref()
            .and_then(BoardBackdrop::bbox_mm)
        {
            expand(x0, y0, x1, y1);
        }
        bbox
    }

    /// Auto-incremented pad number — picks the next integer above the
    /// current max, or "1" if none of the pads parse as integers.
    pub fn next_pad_number(&self) -> String {
        let max_int = self
            .pads
            .iter()
            .filter_map(|p| p.number.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("{}", max_int + 1)
    }

    /// Click-add a new pad at the given world position.
    pub fn add_pad_at(&mut self, x_mm: f64, y_mm: f64) -> usize {
        let defaults = self.next_pad_defaults.clone();
        let number = defaults
            .designator_override
            .clone()
            .unwrap_or_else(|| self.next_pad_number());
        let layers = match defaults.side {
            PadSide::Top => vec![
                LayerId::new("F.Cu"),
                LayerId::new("F.Mask"),
                LayerId::new("F.Paste"),
            ],
            PadSide::Bottom => vec![
                LayerId::new("B.Cu"),
                LayerId::new("B.Mask"),
                LayerId::new("B.Paste"),
            ],
            PadSide::All => vec![
                LayerId::new("*.Cu"),
                LayerId::new("F.Mask"),
                LayerId::new("B.Mask"),
            ],
        };
        let mut pad = EditorPad::new_default(number, (x_mm, y_mm));
        pad.size_mm = (defaults.size_x_mm.max(0.05), defaults.size_y_mm.max(0.05));
        pad.shape = defaults.shape.clone();
        pad.kind = defaults.kind;
        pad.layers = layers;
        pad.rotation_deg = defaults.rotation_deg;
        pad.stack = defaults.stack.clone();
        pad.feature_top = defaults.feature_top;
        pad.feature_bottom = defaults.feature_bottom;
        pad.testpoint = defaults.testpoint;
        pad.template = defaults.template.clone();
        pad.template_library = defaults.template_library.clone();
        if matches!(defaults.side, PadSide::All) {
            pad.drill_diameter_mm = defaults.drill_diameter_mm;
        }
        pad.electrical_type = defaults.electrical_type;
        pad.net = defaults.net.clone();
        pad.locked = defaults.locked;
        pad.hole_tolerance_plus_mm = defaults.hole_tolerance_plus_mm;
        pad.hole_tolerance_minus_mm = defaults.hole_tolerance_minus_mm;
        pad.hole_rotation_deg = defaults.hole_rotation_deg;
        pad.copper_offset_x_mm = defaults.copper_offset_x_mm;
        pad.copper_offset_y_mm = defaults.copper_offset_y_mm;
        self.pads.push(pad);
        let idx = self.pads.len() - 1;
        self.selected_pad = Some(idx);
        self.recompute_courtyard();
        idx
    }

    /// v0.18.12 — click-add a non-plated through hole at the given
    /// world position.
    pub fn add_hole_at(&mut self, x_mm: f64, y_mm: f64) -> usize {
        let defaults = self.next_pad_defaults.clone();
        let number = defaults
            .designator_override
            .clone()
            .unwrap_or_else(|| self.next_pad_number());
        let drill_mm = defaults.size_x_mm.max(0.05);
        let mut pad = EditorPad::new_npt_hole(number, (x_mm, y_mm), drill_mm);
        pad.stack = defaults.stack.clone();
        pad.feature_top = defaults.feature_top;
        pad.feature_bottom = defaults.feature_bottom;
        pad.testpoint = defaults.testpoint;
        pad.template = defaults.template.clone();
        pad.template_library = defaults.template_library.clone();
        self.pads.push(pad);
        let idx = self.pads.len() - 1;
        self.selected_pad = Some(idx);
        self.recompute_courtyard();
        idx
    }

    /// Move the pad at `idx` to a new world position.
    pub fn move_pad(&mut self, idx: usize, x_mm: f64, y_mm: f64) {
        if let Some(pad) = self.pads.get_mut(idx) {
            pad.position_mm = (x_mm, y_mm);
            self.recompute_courtyard();
        }
    }

    /// v0.14 — translate every pad in `indices` by `(dx, dy)` mm.
    /// Backs the active-bar "Move Selection by X, Y…" nudge. Out-of-
    /// range indices are skipped; the courtyard is recomputed once at
    /// the end. Returns the moved pad indices (in the order given,
    /// minus any out-of-range entries) so the caller can mirror exactly
    /// those pads into the backing sketch.
    pub fn nudge_pads(&mut self, indices: &[usize], dx: f64, dy: f64) -> Vec<usize> {
        let mut moved = Vec::with_capacity(indices.len());
        for &i in indices {
            if let Some(pad) = self.pads.get_mut(i) {
                let (x, y) = pad.position_mm;
                pad.position_mm = (x + dx, y + dy);
                moved.push(i);
            }
        }
        if !moved.is_empty() {
            self.recompute_courtyard();
        }
        moved
    }

    /// Delete the pad at `idx`.
    pub fn delete_pad(&mut self, idx: usize) {
        if idx >= self.pads.len() {
            return;
        }
        self.pads.remove(idx);
        self.selected_pad = adjust_selection_after_remove(self.selected_pad, idx);
        self.recompute_courtyard();
    }

    /// Hit-test pads in reverse z-order (last-drawn = topmost).
    /// Skips pads on hidden layers.
    pub fn pad_at(&self, x_mm: f64, y_mm: f64) -> Option<usize> {
        for (idx, pad) in self.pads.iter().enumerate().rev() {
            if !self.layer_visibility.get(pad.primary_layer()) {
                continue;
            }
            if pad.contains_mm(x_mm, y_mm) {
                return Some(idx);
            }
        }
        None
    }

    /// Recompute the courtyard polygon when auto-fit is enabled.
    pub fn recompute_courtyard(&mut self) {
        if !self.auto_fit_courtyard {
            return;
        }
        if self.pads.is_empty() {
            self.courtyard_mm = None;
            return;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for pad in &self.pads {
            let (x0, y0, x1, y1) = pad.rotated_aabb_mm();
            if x0 < min_x {
                min_x = x0;
            }
            if y0 < min_y {
                min_y = y0;
            }
            if x1 > max_x {
                max_x = x1;
            }
            if y1 > max_y {
                max_y = y1;
            }
        }
        self.courtyard_mm = Some(CourtyardRect {
            min_x: min_x - COURTYARD_SLACK_MM,
            min_y: min_y - COURTYARD_SLACK_MM,
            max_x: max_x + COURTYARD_SLACK_MM,
            max_y: max_y + COURTYARD_SLACK_MM,
        });
    }

    /// Toggle the auto-fit courtyard flag.
    pub fn toggle_auto_fit(&mut self) {
        self.auto_fit_courtyard = !self.auto_fit_courtyard;
        self.recompute_courtyard();
    }

    /// v0.22 Phase D2 — Inverse of `sync_pads_to_primitive`. After a
    /// Sketch-mode solve+bake regenerates `Footprint::pads` from the
    /// sketch source-of-truth, refresh the editor-side `pads` cache.
    ///
    /// `sketch_entity_id`, `corner_entity_ids`, and `shape_params` (v0.24
    /// Track A4) don't round-trip through `Pad`, so we re-attach them
    /// by matching `pad.number`.
    ///
    /// A pad matched in `old_links` keeps its full editor-side link. A
    /// pad NOT in `old_links` — one that first appears from the sketch
    /// side (e.g. "Make Pad from Profile", which mints a `PadAttr`-
    /// carrying entity directly on the sketch and only reaches
    /// `state.pads` after the next bake) — is relinked from the
    /// authoritative source: the sketch entity whose `PadAttr.number`
    /// matches. Without this fallback such a pad stays permanently
    /// `sketch_entity_id: None`, so a Pads-mode move can't mirror into
    /// the sketch and the pad snaps back to its original position on the
    /// next bake.
    ///
    /// The number match is only applied where the number identifies ONE
    /// pad on each side. Pad numbers are not unique in signex (a
    /// shared-designator row / thermal / shield set is normal), and a
    /// last-wins number map hands several pads the same
    /// `sketch_entity_id` — after which a Pads-mode delete of one runs
    /// the delete mirror over another pad's geometry and its copper
    /// silently disappears from the bake. Ambiguous numbers are left
    /// unlinked here and offered to `relink_pads_to_sketch`, which
    /// disambiguates by exact position and refuses if even that ties.
    pub fn refresh_pads_from_primitive(&mut self, fp: &Footprint) {
        let mut new_pads: Vec<EditorPad> = fp.pads.iter().map(EditorPad::from_pad).collect();
        pad::carry_links_by_unique_number(&self.pads, &mut new_pads);
        // Anything the number carry could not supply a link for — a pad
        // that first appears from the sketch side, one whose old link
        // was itself `None` after a reopen, or one whose number is
        // ambiguous — is relinked from the sketch.
        pad::relink_pads_to_sketch(&mut new_pads, fp);
        if let Some(sketch) = fp.sketch.as_ref() {
            super::pad_to_sketch::seed_pads_from_sketch_attrs(&mut new_pads, sketch);
        }
        self.pads = new_pads;
        if let Some(idx) = self.selected_pad
            && idx >= self.pads.len()
        {
            self.selected_pad = None;
        }
    }

    /// Write the canvas-side pad list back onto the primitive. Other
    /// Footprint fields (graphics, body_3d, etc.) are left untouched —
    /// they're edited by their own panes. The document runs it after every
    /// edit that leaves the pads unwritten
    /// (`FootprintDocument::write_pads_into_draft`, #3314), so the draft's
    /// file is always current and these pads are its projection.
    pub fn sync_pads_to_primitive(canvas: &Self, fp: &mut Footprint) {
        fp.pads = canvas.pads.iter().map(EditorPad::to_pad).collect();
        if let Some(c) = canvas.courtyard_mm {
            fp.courtyard = courtyard_polygon(c);
        }
        // v0.22 Phase D1 — Pads-mode → Sketch attribute mirror. The
        // mapping itself is `pad_to_sketch` policy and lives there.
        if let Some(sketch) = fp.sketch.as_mut() {
            super::pad_to_sketch::mirror_pad_attrs_into_sketch(&canvas.pads, sketch);
        }
        signex_bake::bake_generated(fp);
    }

    /// Does `fp` already hold this pad list, and the fitted courtyard when
    /// there is one? Then [`Self::sync_pads_to_primitive`] has nothing to
    /// write. A sketch-side pad edit the next bake has not reached yet leaves
    /// both lists as they were, so it is never written over.
    pub fn pads_written_in(&self, fp: &Footprint) -> bool {
        let courtyard_written = self
            .courtyard_mm
            .is_none_or(|c| fp.courtyard == courtyard_polygon(c));
        courtyard_written
            && self.pads.len() == fp.pads.len()
            && self
                .pads
                .iter()
                .zip(&fp.pads)
                .all(|(pad, written)| pad.to_pad() == *written)
    }
}

/// The fitted courtyard rectangle as the file stores it.
fn courtyard_polygon(c: CourtyardRect) -> signex_library::Polygon {
    signex_library::Polygon::new(vec![
        [c.min_x, c.min_y],
        [c.max_x, c.min_y],
        [c.max_x, c.max_y],
        [c.min_x, c.max_y],
    ])
}

/// HI-25 helper: when an item is removed at `removed_idx` from a Vec,
/// fold the change into a `selected: Option<usize>` so it still points
/// at the right element (or clears to `None` if the selection is what
/// got deleted). Used by the pad / silk / drawing deletion paths so
/// the "selection became dangling after delete" bug class can't recur.
///
/// - `None`                                 → `None`
/// - `Some(sel)` if `sel == removed_idx`    → `None`
/// - `Some(sel)` if `sel < removed_idx`     → `Some(sel)`
/// - `Some(sel)` if `sel > removed_idx`     → `Some(sel - 1)`
pub(crate) fn adjust_selection_after_remove(
    selected: Option<usize>,
    removed_idx: usize,
) -> Option<usize> {
    match selected {
        Some(sel) if sel == removed_idx => None,
        Some(sel) if sel > removed_idx => Some(sel - 1),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::{LayerId, Pad, PadKind, PadShape};

    #[test]
    fn from_footprint_round_trips_pads() {
        let mut fp = Footprint::empty("test");
        fp.pads.push(Pad {
            number: "1".into(),
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            size: [1.0, 1.5],
            position: [-2.0, 0.0],
            rotation: 0.0,
            layers: vec![LayerId::new("F.Cu")],
            drill: None,
            solder_mask_margin: None,
            paste_margin: None,
            ..Pad::default()
        });
        let s = FootprintEditorState::from_footprint(&fp);
        assert_eq!(s.pads.len(), 1);
        assert_eq!(s.pads[0].number, "1");
        assert_eq!(s.pads[0].size_mm, (1.0, 1.5));
    }

    /// A footprint switch keeps the zoom pill's request number.
    #[test]
    fn a_switch_carries_the_zoom_request() {
        let mut before = FootprintEditorState::empty();
        before.zoom_request.step(1.25);
        before.view_px_per_mm = 99.0;
        let after = FootprintEditorState::switched_to(&Footprint::empty("b"), &before);
        assert_eq!(after.zoom_request, before.zoom_request);
        assert_ne!(after.view_px_per_mm, 99.0, "the rest is fresh");
    }

    #[test]
    fn add_pad_assigns_next_number() {
        let mut s = FootprintEditorState::empty();
        let i = s.add_pad_at(0.0, 0.0);
        assert_eq!(i, 0);
        assert_eq!(s.pads[0].number, "1");
        s.add_pad_at(1.0, 0.0);
        assert_eq!(s.pads[1].number, "2");
    }

    #[test]
    fn sync_pads_to_primitive_writes_back() {
        let mut s = FootprintEditorState::empty();
        s.add_pad_at(0.0, 0.0);
        let mut fp = Footprint::empty("test");
        FootprintEditorState::sync_pads_to_primitive(&s, &mut fp);
        assert_eq!(fp.pads.len(), 1);
        assert_eq!(fp.pads[0].number, "1");
    }

    /// A pad that first appears from the SKETCH side — "Make Pad from
    /// Profile" mints a centre Point carrying a `PadAttr` directly on the
    /// sketch, and the pad only reaches `state.pads` after the next
    /// bake. Its number never existed in the prior `state.pads`, so the
    /// number-vs-old-pads relink misses and it would stay permanently
    /// unlinked (`sketch_entity_id: None`). An unlinked pad can't
    /// mirror a move into the sketch, so dragging it in Pads mode leaves
    /// the profile behind and the pad snaps back on the next bake.
    ///
    /// The relink must fall back to the authoritative link: the sketch
    /// entity whose `PadAttr.number` matches the pad.
    #[test]
    fn refresh_relinks_pad_from_sketch_pad_attr() {
        use signex_sketch::attr::PadAttr;
        use signex_sketch::entity::{Entity, EntityKind};
        use signex_sketch::id::SketchEntityId;
        use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
        use signex_sketch::sketch::SketchData;

        let mut fp = Footprint::empty("test");
        let plane_id = PlaneId::new();
        let mut sketch = SketchData::default();
        sketch.planes.push(Plane {
            id: plane_id,
            kind: PlaneKind::BoardTop,
        });
        let centre_id = SketchEntityId::new();
        let mut centre = Entity::new(centre_id, plane_id, EntityKind::Point { x: 1.0, y: 0.5 });
        centre.pad = Some(PadAttr {
            number: "1".into(),
            ..PadAttr::default()
        });
        sketch.entities.push(centre);
        fp.sketch = Some(sketch);
        fp.pads.push(Pad {
            number: "1".into(),
            ..Pad::default()
        });

        // state.pads is empty — the pad first appears from the sketch.
        let mut s = FootprintEditorState::empty();
        s.refresh_pads_from_primitive(&fp);

        assert_eq!(s.pads.len(), 1);
        assert_eq!(
            s.pads[0].sketch_entity_id,
            Some(centre_id),
            "pad appearing from the sketch must relink to its \
             PadAttr-carrying entity by number"
        );
    }
}
