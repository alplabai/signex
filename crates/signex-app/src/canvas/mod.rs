//! Schematic/PCB canvas — wgpu rendering with Altium-style pan/zoom/grid.
//!
//! Uses `iced::widget::canvas::Program`. Layers, back to front:
//! - background (`background_surface`): retained across pans like the content
//!   and rebuilt when its inputs change;
//! - content (`content_surface`): retained across pans and moved by a
//!   translation; cleared when the document changes (see `draw::retained`);
//! - rotated and oversize texts (`outline_text_surface`): retained like the
//!   content, on a layer of their own above it (#2128);
//! - autofocus dim: drawn over the content when autofocus is active;
//! - selection overlay (`overlay_cache`): cached, cleared on input events and
//!   whenever the camera differs from `overlay_cache_camera`;
//! - HUD / previews (cursor, wire and placement previews): uncached, redrawn
//!   every frame.

mod bezier_grip;
#[cfg(test)]
mod bezier_grip_tests;
mod camera;
pub(crate) mod cursor;
mod drag_layers;
pub(crate) mod drag_preview;
mod draw;
pub(crate) mod edge_pan;
mod erc_marker;
mod ext_marks;
mod ext_overlays;
mod fitted_view;
mod ghost_split;
pub(crate) mod glyph_layout;
mod gpu_drag;
pub(crate) mod gpu_mount;
mod gpu_text_layer;
mod graphite;
pub mod grid;
mod grips;
pub use grips::GripDrop;
mod halo_cache;
mod hit_cache;
mod image_grip;
mod input;
pub(crate) mod middle_zoom;
mod move_pick;
mod net_highlight;
pub mod off_sheet;
pub(crate) mod pan_reuse;
mod pane_camera;
pub(crate) mod paper;
pub(crate) mod pin_focus;
pub mod placement_ghost;
pub(crate) mod preview_layer;
mod shape_preview;
mod shift_selection;
mod special_strings;
mod surface;
// #3522: the scale grip of a selected timing diagram.
mod timing_grip;
#[cfg(test)]
mod tool_click_tests;
mod value_widths;
mod viewport_resize;
mod wheel;
mod wire_grip;
pub mod zoom_pill;

use gpu_mount::ContentMode;
use shift_selection::shift_snapshot_for_selection;

use iced::widget::canvas;
use iced::{Color, Rectangle, Renderer, Theme, event::Event, mouse};

pub use camera::{Camera, ScrollIntent};
pub(crate) use draw::{AnnotationDraft, AnnotationDraftKind, HintInk};
pub use edge_pan::{EdgePanLink, EdgePointer};
pub use erc_marker::{ErcMarker, ErcMarkerSeverity};
pub use fitted_view::{FittedView, ResizeFollow, resize_follow};
pub use graphite::{GraphiteCanvasInk, HALO_FILL_ALPHA};
pub use wheel::{WheelKeys, WheelMode, wheel_intent};
mod move_connections;
pub use move_connections::{FLIP_WIRES_MODIFIER, MoveConnections};
pub use move_pick::MovePick;
pub use placement_ghost::PlacementGhost;
pub use shape_preview::{BoxDirection, MeasureOverlay, ShapePreviewKind};
pub use special_strings::SpecialStrings;
pub use surface::SchematicSurface;

use crate::schematic_runtime::SchematicSheetExt as _;

use crate::app::{ContextMenuMsg, Message};
use crate::toolbar::ToolMessage;

// ─── Canvas State (per-canvas mutable state) ──────────────────

#[derive(Debug, Default)]
pub struct CanvasState {
    /// The hover place, once a frame (#3946): world x, y and zoom.
    hover: crate::hover_hold::HoverHold<(f32, f32, f64), Message>,
    /// Is the user currently panning (right-button drag)?
    panning: bool,
    /// Whether actual pan movement occurred (to distinguish click from drag).
    pan_moved: bool,
    /// Last cursor position during a pan (in screen pixels).
    last_pan_pos: Option<iced::Point>,
    /// The middle-button drag zooming the view, while it is held.
    middle_zoom: Option<middle_zoom::MiddleZoom>,
    /// Whether Ctrl is currently held (for multi-select toggle).
    pub ctrl_held: bool,
    /// Ctrl or Cmd held: a scroll zooms even with "Two-finger scroll pans" on.
    pub zoom_modifier: bool,
    /// Whether Shift is currently held (for multi-select add).
    pub shift_held: bool,
    /// The last cursor move landed on this canvas (not covered, not elsewhere).
    pointer_inside: bool,
    /// Whether Alt is held (flips wire behaviour for a drag, #1266).
    pub alt_held: bool,
    /// Drag-to-select: start position in world coordinates.
    select_drag_start: Option<(f64, f64)>,
    /// Drag-to-select: current end position in world coordinates.
    select_drag_end: Option<(f64, f64)>,
    // ─── Drag-to-move state ───
    /// True when the initial left-click landed on an already-selected item.
    click_on_selected: bool,
    /// World position where the move-drag started.
    move_origin: Option<(f64, f64)>,
    /// True once the threshold is exceeded and we're actively moving.
    move_dragging: bool,
    /// Current world position during a move-drag (for preview offset).
    move_current: Option<(f64, f64)>,
    /// Set while a click-click move floats (see `move_pick::Float`).
    move_float: Option<move_pick::Float>,
    /// The rubber-banded drag ghost, filled from `update`, read by `draw`.
    ghost: drag_preview::GhostState,
    /// Set while the drag holds one end of a selected wire by its grip.
    wire_grip: Option<wire_grip::WireGrip>,
    /// Set while a drag holds one handle of a selected Bezier.
    bezier_drag: Option<bezier_grip::BezierDrag>,
    /// Set while a drag holds one handle of a selected image (#1116).
    image_drag: Option<image_grip::ImageDrag>,
    /// Set while a drag holds a selected timing diagram's scale grip (#3522).
    timing_drag: Option<timing_grip::TimingScaleDrag>,
    /// Set while a drag holds a resize grip of a selected object (#4142).
    grip_drag: Option<grips::GripDrag>,
    /// Where on screen the press took `grip_drag`, until it is a drag.
    grip_press: Option<iced::Point>,
    // ─── Double-click detection ───
    /// Timestamp of last left-click (for double-click detection).
    last_click_time: Option<std::time::Instant>,
    /// Screen position of last left-click (double-click distance is compared
    /// in pixels, so zooming between presses cannot skew it).
    last_click_screen: Option<(f32, f32)>,
}

// ─── CanvasSlot (the Program) ────────────────────────────

/// The inputs `CanvasSlot::designators` is a function of: sheet path, engine
/// `(instance, revision)` and the shown placement.
pub type DesignatorsKey = (
    std::path::PathBuf,
    Option<(u64, u64)>,
    Option<signex_types::schematic::InstancePath>,
);

/// One sheet a part's fit is decided across: its path, its engine
/// `(instance, revision)` and the placements the walk compiles it to.
pub type FitSheetKey = (
    std::path::PathBuf,
    Option<(u64, u64)>,
    Vec<signex_types::schematic::InstancePath>,
);

/// The inputs `CanvasSlot::not_fitted` is a function of: the designators'
/// inputs, every sheet the fit is decided across, the active variant's name
/// and the project's variant settings. `None` while "Cross out not-fitted
/// parts" is off.
pub type NotFittedKey = Option<(
    DesignatorsKey,
    Vec<FitSheetKey>,
    String,
    signex_types::project::VariantSettings,
)>;

/// Camera `(offset_x, offset_y, scale)` and paper colour (RGBA8) the
/// background was built at.
pub type BgCacheKey = ((f32, f32, f32), [u8; 4]);

/// The canvas program that handles input and rendering.
/// Holds references to app state needed for drawing (theme colors, etc).
pub struct CanvasSlot {
    pub bg_cache: canvas::Cache,
    /// The content drawn at the live camera with no pan reuse: the reference
    /// the pixel tests compare the retained layers against. The CPU content
    /// layer is `content_surface`, the GPU rotated-text layer `gpu_text_surface`.
    pub content_cache: canvas::Cache,
    /// The CPU content layer, retained across pans (#2078).
    content_surface: std::cell::RefCell<draw::RetainedContent>,
    /// The rotated and oversize texts of the CPU content, on a layer of their
    /// own above it and retained the same way (#2128).
    outline_text_surface: std::cell::RefCell<draw::RetainedContent>,
    /// The rotated-text layer of a GPU-mounted sheet, retained across pans
    /// the same way (#2128); apart from `content_surface`, which holds
    /// everything else.
    gpu_text_surface: std::cell::RefCell<draw::RetainedContent>,
    /// The glyph meshes of a GPU-mounted sheet (#3590); a CPU-drawn one never
    /// reads it.
    glyph_mount: std::cell::RefCell<crate::scene_glyph_shader::GlyphMount>,
    /// The sheet background, retained across pans (#2102); it checks its own
    /// inputs, so `bg_cache` clears do not reach it.
    background_surface: std::cell::RefCell<draw::RetainedBackground>,
    pub overlay_cache: canvas::Cache,
    /// Camera `overlay_cache` was last drawn at: the halo, ERC markers and lock
    /// badges follow every zoom and pan, whichever message moved the camera.
    pub overlay_cache_camera: std::cell::Cell<Option<(f32, f32, f32)>>,
    /// Test-only: how often the selection layer was tessellated.
    #[cfg(test)]
    pub overlay_tessellations: std::cell::Cell<u32>,
    /// Camera and paper colour `bg_cache` was last built at; `draw_background`
    /// drops the cache when either differs, so the paper and grid follow every
    /// camera move and sheet-colour change whatever event announced it (#1993,
    /// #2034).
    pub bg_cache_camera: std::cell::Cell<Option<BgCacheKey>>,
    /// Test-only: how often the background was tessellated.
    #[cfg(test)]
    pub bg_tessellations: std::cell::Cell<u32>,
    /// Camera-independent content scene: pan frames replay it through the live
    /// transform instead of rebuilding snapshot + scene (#171 item 6).
    /// Dropped with `content_cache` by [`Self::clear_content_cache`].
    content_scene: std::cell::RefCell<crate::schematic_runtime::ContentSceneCache>,
    /// The static layer and lifted items of a move-drag in flight (#1335);
    /// dropped when the drag ends, is cancelled, or the document changes.
    drag_layers: std::cell::RefCell<drag_layers::DragLayers>,
    /// Hover hit index of the active snapshot (`hit_item_at`).
    hit_cache: std::cell::RefCell<Option<hit_cache::HitCache>>,
    /// Selection halos kept across the frames of a move-drag (`halo_cache`).
    halo_cache: std::cell::RefCell<halo_cache::HaloCache>,
    /// Hotspots the current drag can snap to, built once per drag (#2077).
    hotspot_cache: std::cell::RefCell<drag_preview::HotspotCache>,
    /// The move-drag frame the GPU overlay's `update` last computed, for the
    /// shaders to read; see [`gpu_drag::PublishedDrag`].
    published_drag: gpu_drag::PublishedDrag,
    /// The **sole** home of the schematic pan/zoom camera (ADR-0001 §A1: no
    /// shadow copies of widget state). `RefCell` gives interior mutability so
    /// `canvas::Program::update` — which only borrows `&self` — can mutate it,
    /// while `draw` and `view()` read it through the same cell.
    ///
    /// #632 — this replaces a pair: `CanvasState::camera` (the `Program::State`
    /// copy that `update` and `draw` worked on) plus a
    /// `live_camera: Cell<(f32, f32, f32)>` republished from `draw` every
    /// frame so `view` could place world-anchored overlays. `view(&self)`
    /// cannot reach a `Program::State`, so the camera round-tripped through
    /// that `Cell` and the two could disagree for a frame. One home, read by
    /// the background, the content, the overlays and `view`, cannot drift.
    /// Mirrors [`crate::pcb_canvas::PcbCanvas::camera`], which already had it.
    camera: std::cell::RefCell<Camera>,
    /// Render-facing cache of the currently visible schematic.
    /// The app updates this from the active engine or active tab cache.
    pub render_cache: Option<crate::schematic_runtime::SchematicRenderCache>,
    /// Currently selected items — drives selection overlay rendering.
    pub selected: Vec<signex_types::schematic::SelectedItem>,
    /// The pin a click landed on, as `(symbol uuid, pin key)`, while its part
    /// is the one selected; drawn highlighted on the selection layer (#2086).
    pub focused_pin: Option<(uuid::Uuid, String)>,
    /// What the net highlight keeps bright on this sheet (#1271); see
    /// [`CanvasSlot::set_net_highlight`].
    net_highlight: Option<std::sync::Arc<std::collections::HashSet<uuid::Uuid>>>,
    /// What a cross-probe from the notebook keeps bright (#3092); see
    /// [`CanvasSlot::set_probe_focus`].
    probe_focus: Option<std::sync::Arc<std::collections::HashSet<uuid::Uuid>>>,
    /// How much that cross-probe dims the rest, percent (#3217).
    probe_dim_percent: u8,
    /// Pending fit target to transfer to CanvasState.
    /// Uses Cell so canvas::Program::update (&self) can consume it.
    pub pending_fit: std::cell::Cell<Option<Rectangle>>,
    /// Fit the whole sheet at the next canvas event, so the paper size and the
    /// canvas size are the ones laid out by then, not the ones at load (#1941).
    pending_sheet_fit: std::cell::Cell<bool>,
    /// The last fit applied and the camera it left; a resize refits while the
    /// camera is still that one (#2345).
    fitted: std::cell::Cell<Option<FittedView>>,
    /// Bounds of the canvas as of the last canvas event — lets menu zoom (which has no
    /// cursor and no event bounds) find the view centre.
    viewport: std::cell::Cell<Rectangle>,
    /// Wire-in-progress points for rubber-band preview.
    pub wire_preview: Vec<signex_types::schematic::Point>,
    /// Whether currently in wire/bus drawing mode.
    pub drawing_mode: bool,
    /// Current tool name for preview display.
    pub tool_preview: Option<String>,
    /// Ghost label preview for port/label placement (follows cursor).
    pub ghost_label: Option<signex_types::schematic::Label>,
    /// Ghost power-port / symbol preview for placement (follows cursor).
    pub ghost_symbol: Option<signex_types::schematic::Symbol>,
    /// Ghost text-note preview for placement (follows cursor).
    pub ghost_text: Option<signex_types::schematic::TextNote>,
    /// Ghost bus entry (its orientation and size) for placement; the bus end
    /// follows the cursor and snaps onto a bus.
    pub ghost_bus_entry: Option<(f64, f64)>,
    /// The type and entries of the connector the Harness Connector tool places.
    pub ghost_harness_connector: Option<signex_types::schematic::HarnessConnector>,
    /// When true, placement is paused (TAB pressed → pre-placement form
    /// open). The ghost freezes and canvas clicks don't place — the user
    /// interacts with the Properties panel until they confirm with OK.
    pub placement_paused: bool,
    /// Active paper width in mm (world units).
    pub paper_width_mm: f32,
    /// Active paper height in mm (world units).
    pub paper_height_mm: f32,
    /// Border, zone markers and title block for the paper, lowered by the
    /// app with the same lowering the PDF uses (#1079). Drawn in sheet mm.
    pub sheet_frame: Vec<signex_output::template::FramePrimitive>,
    /// What `${TOKEN}` special strings resolve to in this sheet's text
    /// notes (#1080); `None` leaves the text as stored.
    pub special_strings: Option<SpecialStrings>,
    /// Designators of the placement this tab was opened through (#1151), by
    /// symbol uuid, for the symbols whose designator there differs from their
    /// `reference`. Empty for a tab with no recorded placement. Set by the app
    /// from the engine; drawn in place of `reference`.
    pub designators: std::collections::HashMap<uuid::Uuid, String>,
    /// What `designators` was last computed from (sheet path, engine
    /// instance and revision, shown placement); `refresh_canvas_designators`
    /// skips the recompute while it still matches (#1383).
    pub designators_key: Option<DesignatorsKey>,
    /// The symbols drawn greyed and crossed out, not fitted (#1294). Set by
    /// the app (`refresh_canvas_not_fitted`).
    pub not_fitted: std::collections::HashSet<uuid::Uuid>,
    /// The project's style `not_fitted` draws in (#3393), set with it.
    pub not_fitted_style: signex_types::schematic::NotFittedStyle,
    /// What `not_fitted` was last computed from; `None` before the first
    /// refresh.
    pub not_fitted_key: Option<NotFittedKey>,
    /// The values the project's active variant gives parts in place of their
    /// own (#2948), by symbol uuid. Set by the app
    /// (`refresh_all_variant_values`); drawn in place of `value`.
    pub variant_values: signex_output::DrawnValueMap,
    /// ERC violations to highlight on the canvas — Altium-style marker
    /// dots + primary-item halos. Rebuilt from the sheet's findings in
    /// `DocumentState::erc` where they change (a run, a live check, a tab
    /// switch, an edit, a Clear) so the overlay renders without the canvas
    /// reaching back into app state.
    pub erc_markers: Vec<ErcMarker>,
    /// Armed net-color from the Active Bar palette. `Some(c)` with a
    /// non-zero alpha means the next wire click floods that colour
    /// onto the whole connected net; alpha 0 signals "clear one".
    /// Drives the pen cursor drawn over the canvas.
    pub pending_net_color: Option<signex_types::theme::Color>,
    /// In-flight lasso polygon in world space. Synced from
    /// `ui_state.lasso_polygon` so the overlay draw can render the
    /// committed vertices + rubber-band to the cursor without
    /// reaching into app state.
    pub lasso_polygon: Option<Vec<signex_types::schematic::Point>>,
    /// In-flight 3-click arc (start, mid) while Tool::Arc is active.
    /// Mirrors `interaction_state.arc_points` for the preview draw.
    pub arc_points: Vec<signex_types::schematic::Point>,
    /// In-flight polyline vertices while Tool::Polyline is active.
    /// Mirrors `interaction_state.polyline_points`.
    pub polyline_points: Vec<signex_types::schematic::Point>,
    /// The Bezier or dimension being placed (#1267), for the preview draw.
    pub annotation_draft: Option<draw::AnnotationDraft>,
    /// When the BringToFrontOf / SendToBackOf picker is armed, show
    /// the gray-X placement cursor so the user knows the next click
    /// is a reference pick, not a selection. Synced from
    /// `ui_state.reorder_picker.is_some()` at the top of each view().
    pub reorder_picker_armed: bool,
    /// Armed Active Bar Move / Move Selection; mirrors `ui_state.move_pick`.
    pub move_pick: Option<MovePick>,
    /// Bumped to cancel any floating move started under an older value.
    pub move_epoch: u64,
    /// Two-click shape anchor + which shape is being drawn. Used by
    /// the rubber-band preview for Line / Rectangle / Circle.
    pub shape_anchor: Option<(signex_types::schematic::Point, ShapePreviewKind)>,
    /// The last finished Measure-tool result (#1256).
    pub measure: Option<MeasureOverlay>,
    /// The next click-click move keeps wires whatever the preference says
    /// (`drag_keep_connections`, #1266); consumed by the picking press.
    pub keep_connections_next: bool,
    /// Whether the move drag in flight keeps wires, written by the canvas
    /// after each event for the status bar; `None` outside a drag.
    pub move_behaviour: std::cell::Cell<Option<bool>>,
    /// The drag in flight takes its selection past the border (#3845).
    pub move_off_sheet: std::cell::Cell<bool>,
    /// The pointer as the edge pan reads it, written on every event (#2872).
    pub edge_pan: EdgePanLink,
    /// Test-only: draw the content as trunk did, in a frame of the canvas
    /// size through `content_cache`, as the reference of the pixel tests.
    #[cfg(test)]
    pub(in crate::canvas) trunk_content: std::cell::Cell<bool>,
    /// Test-only: how often the drawn content was invalidated.
    #[cfg(test)]
    pub content_cache_clears: u32,
    /// Test-only: how often the overlay (selection, markers) was invalidated.
    #[cfg(test)]
    pub overlay_cache_clears: u32,
    /// Test-only: how often the grid background was invalidated.
    #[cfg(test)]
    pub bg_cache_clears: u32,
}

impl Default for CanvasSlot {
    fn default() -> Self {
        Self::new()
    }
}

impl CanvasSlot {
    pub fn active_render_cache(&self) -> Option<&crate::schematic_runtime::SchematicRenderCache> {
        self.render_cache.as_ref()
    }

    pub fn active_snapshot(&self) -> Option<&crate::schematic_runtime::SchematicRenderSnapshot> {
        self.render_cache.as_ref().map(|cache| cache.snapshot())
    }

    pub fn new() -> Self {
        Self {
            bg_cache: canvas::Cache::default(),
            content_cache: canvas::Cache::default(),
            content_surface: std::cell::RefCell::new(Default::default()),
            outline_text_surface: std::cell::RefCell::new(Default::default()),
            gpu_text_surface: std::cell::RefCell::new(Default::default()),
            glyph_mount: std::cell::RefCell::new(Default::default()),
            background_surface: std::cell::RefCell::new(Default::default()),
            overlay_cache: canvas::Cache::default(),
            overlay_cache_camera: std::cell::Cell::new(None),
            #[cfg(test)]
            overlay_tessellations: std::cell::Cell::new(0),
            bg_cache_camera: std::cell::Cell::new(None),
            #[cfg(test)]
            bg_tessellations: std::cell::Cell::new(0),
            content_scene: std::cell::RefCell::new(Default::default()),
            drag_layers: std::cell::RefCell::new(Default::default()),
            hit_cache: std::cell::RefCell::new(None),
            halo_cache: std::cell::RefCell::new(Default::default()),
            hotspot_cache: std::cell::RefCell::new(Default::default()),
            published_drag: Default::default(),
            camera: std::cell::RefCell::new(Camera::default()),
            render_cache: None,
            selected: Vec::new(),
            net_highlight: None,
            probe_focus: None,
            probe_dim_percent: 0,
            pending_fit: std::cell::Cell::new(None),
            pending_sheet_fit: std::cell::Cell::new(false),
            fitted: std::cell::Cell::new(None),
            viewport: std::cell::Cell::new(Rectangle::with_size(iced::Size::ZERO)),
            wire_preview: Vec::new(),
            drawing_mode: false,
            tool_preview: None,
            ghost_label: None,
            ghost_symbol: None,
            ghost_text: None,
            ghost_bus_entry: None,
            ghost_harness_connector: None,
            placement_paused: false,
            paper_width_mm: 297.0,
            paper_height_mm: 210.0,
            sheet_frame: Vec::new(),
            special_strings: None,
            designators: std::collections::HashMap::new(),
            designators_key: None,
            not_fitted: std::collections::HashSet::new(),
            not_fitted_style: Default::default(),
            not_fitted_key: None,
            variant_values: std::collections::HashMap::new(),
            focused_pin: None,
            erc_markers: Vec::new(),
            pending_net_color: None,
            lasso_polygon: None,
            arc_points: Vec::new(),
            polyline_points: Vec::new(),
            annotation_draft: None,
            reorder_picker_armed: false,
            move_pick: None,
            move_epoch: 0,
            shape_anchor: None,
            measure: None,
            keep_connections_next: false,
            move_behaviour: std::cell::Cell::new(None),
            move_off_sheet: std::cell::Cell::new(false),
            edge_pan: EdgePanLink::default(),
            #[cfg(test)]
            trunk_content: std::cell::Cell::new(false),
            #[cfg(test)]
            content_cache_clears: 0,
            #[cfg(test)]
            overlay_cache_clears: 0,
            #[cfg(test)]
            bg_cache_clears: 0,
        }
    }

    pub fn clear_overlay_cache(&mut self) {
        #[cfg(test)]
        {
            self.overlay_cache_clears += 1;
        }
        self.overlay_cache.clear();
    }

    pub fn clear_bg_cache(&mut self) {
        #[cfg(test)]
        {
            self.bg_cache_clears += 1;
        }
        self.bg_cache.clear();
    }

    pub fn clear_content_cache(&mut self) {
        #[cfg(test)]
        {
            self.content_cache_clears += 1;
        }
        self.content_cache.clear();
        self.content_surface.get_mut().clear();
        self.outline_text_surface.get_mut().clear();
        self.gpu_text_surface.get_mut().clear();
        self.content_scene.get_mut().invalidate();
        self.drag_layers.get_mut().clear();
    }

    /// Current pan/zoom as `(offset_x_px, offset_y_px, scale_px_per_mm)`,
    /// read in `view()` from the single [`Self::camera`] home to place
    /// world-anchored overlays (the inline text editor, measurements).
    /// Same shape as [`crate::pcb_canvas::PcbCanvas::live_camera`].
    pub fn live_camera(&self) -> (f32, f32, f32) {
        let camera = self.camera.borrow();
        (camera.offset.x, camera.offset.y, camera.scale)
    }

    /// World position (mm) of `local`, a point in pixels relative to the
    /// canvas rectangle's top-left, through the live camera.
    pub fn screen_to_world(&self, local: iced::Point) -> iced::Point {
        self.camera
            .borrow()
            .screen_to_world(local, iced::Rectangle::default())
    }

    /// Read-only borrow of the camera: for the `draw` path, held for one draw
    /// call, and for reads in `update` once its [`Self::camera_mut`] borrow
    /// has ended (the drag ghost's step). Never overlapped with `camera_mut`.
    pub(in crate::canvas) fn camera(&self) -> std::cell::Ref<'_, Camera> {
        self.camera.borrow()
    }

    /// The camera's zoom as a percentage, `100.0` at the default scale.
    pub fn zoom_percent(&self) -> f64 {
        self.camera.borrow().zoom_percent()
    }

    /// Mutable borrow for the `update` path — pan, zoom and fit write here.
    pub(in crate::canvas) fn camera_mut(&self) -> std::cell::RefMut<'_, Camera> {
        self.camera.borrow_mut()
    }

    /// Set the camera scale directly, for tests outside `canvas/`.
    #[cfg(test)]
    pub(crate) fn set_camera_scale_for_test(&self, scale: f32) {
        self.camera.borrow_mut().scale = scale;
    }

    pub fn set_render_cache(
        &mut self,
        render_cache: Option<crate::schematic_runtime::SchematicRenderCache>,
    ) {
        self.render_cache = render_cache;
        *self.hit_cache.get_mut() = None;
        self.halo_cache.get_mut().clear();
        self.content_scene.get_mut().invalidate();
        // A drag session and its static layer belong to the document that was
        // just replaced.
        self.drag_layers.get_mut().clear();
        self.published_drag.clear();
    }

    #[cfg(test)]
    pub(crate) fn content_scene_for_test(
        &mut self,
    ) -> &mut crate::schematic_runtime::ContentSceneCache {
        self.content_scene.get_mut()
    }

    /// Record the canvas bounds (done on every canvas event; public so tests can
    /// stand in for a drawn frame).
    pub fn set_viewport(&self, bounds: Rectangle) {
        self.viewport.set(bounds);
    }

    /// View > Zoom In/Out: one `step` notch about the centre; false at the limits.
    pub fn zoom_about_centre(&self, zoom_in: bool, step: f32) -> bool {
        let bounds = self.viewport.get();
        let centre = iced::Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let notch = if zoom_in { 1.0 } else { -1.0 };
        self.camera_mut().zoom_at(centre, notch, step, bounds)
    }

    /// Recentre the view on world point `(x, y)` without changing zoom
    /// (View > Center View At Cursor, #525).
    pub fn center_on_world(&self, x: f32, y: f32) {
        let bounds = self.viewport.get();
        self.camera_mut().center_on(iced::Point::new(x, y), bounds);
    }

    /// Fit the camera to the extents of the sheet's objects (symbols, wires,
    /// labels, ...) plus a 10 mm margin.
    pub fn fit_to_content(&mut self) {
        if let Some(snapshot) = self.active_snapshot()
            && let Some(bounds) = snapshot.content_bounds()
        {
            self.pending_fit.set(Some(Rectangle::new(
                iced::Point::new(bounds.min_x as f32, bounds.min_y as f32),
                iced::Size::new(bounds.width() as f32, bounds.height() as f32),
            )));
        } else {
            self.fit_to_sheet();
        }
    }

    /// Fit and centre the whole sheet paper at the next canvas event (#1941).
    pub fn fit_to_sheet(&self) {
        self.pending_sheet_fit.set(true);
    }

    /// Drop any queued fit, deferred or sheet, because the user moved the camera.
    pub fn cancel_pending_fit(&self) {
        self.pending_fit.set(None);
        self.pending_sheet_fit.set(false);
    }

    /// Apply a queued fit against the canvas's real `viewport`; whether the
    /// camera moved. A sheet fit reads the paper size as it is now.
    pub fn resolve_pending_fit(&self, viewport: Rectangle) -> bool {
        // A collapsed or tiny layout has no room to fit into; keep the
        // request until the canvas is laid out larger than the padding.
        if viewport.width <= Camera::FIT_PADDING * 2.0
            || viewport.height <= Camera::FIT_PADDING * 2.0
        {
            return false;
        }
        if let Some(target) = self.pending_fit.take() {
            self.pending_sheet_fit.set(false);
            self.apply_fit(target, viewport);
            return true;
        }
        if self.pending_sheet_fit.take() {
            let paper = Rectangle::new(
                iced::Point::ORIGIN,
                iced::Size::new(self.paper_width_mm, self.paper_height_mm),
            );
            self.apply_fit(paper, viewport);
            return true;
        }
        false
    }

    /// Fit `target` into `viewport` and remember it, so a resize can refit.
    fn apply_fit(&self, target: Rectangle, viewport: Rectangle) {
        let mut camera = self.camera_mut();
        camera.fit_rect(target, viewport);
        self.fitted
            .set(Some(FittedView::new(target, camera.offset, camera.scale)));
    }
}

/// Everything the schematic `draw` path needs that is **not** per-window
/// canvas state — settings, theme colours and app-state collections that
/// already have an owner in `UiState` / `DocumentState`.
///
/// #631 — these used to be fields on the canvas, written by scattered
/// `active_canvas_mut().x = …` assignments and kept equal to their real
/// owner by hand. They are now read straight from app state in `view`,
/// once per frame, so there is no second copy to drift. Scalars are
/// copied (they are `Copy` and cheaper to copy than to chase);
/// `wire_color_overrides` is borrowed, because cloning a `HashMap` every
/// frame is not a cost worth paying to avoid a lifetime.
///
/// Only settings with a single `UiState` owner that every window should
/// agree on live here. Per-window facts stay on [`CanvasSlot`] — the
/// window's paper size and render cache belong to *its* document, and
/// `erc_markers` / `lasso_polygon` / `pending_net_color` /
/// `reorder_picker_armed` are written to the active canvas alone today.
/// Promoting those would change what an undocked window renders, which
/// is not this change's job.
#[derive(Clone, Copy)]
pub struct CanvasViewPrefs<'a> {
    pub grid_visible: bool,
    pub theme_bg: Color,
    pub theme_grid: Color,
    pub theme_paper: Color,
    pub canvas_colors: signex_types::theme::CanvasColors,
    /// Graphite canvas inks (frame, halo, ERC).
    pub graphite: GraphiteCanvasInk,
    /// The chrome colours of the canvas's own affordances (chips, ghosts,
    /// previews, drag guides).
    pub canvas_ink: crate::kit::canvas_ink::CanvasInk,
    pub snap_enabled: bool,
    pub snap_grid_mm: f64,
    /// Wire clicks jump to the nearest pin end, wire end or junction (Shift+E).
    pub snap_hotspots: bool,
    /// Display unit; the Measure overlay's readout follows it.
    pub unit: signex_types::coord::Unit,
    /// The Wire tool is the active tool. Only wire clicks snap to hotspots
    /// (a Bus click snaps to the grid), so the hotspot marker and the
    /// rubber-band follow hotspots under this tool alone.
    pub wire_tool_active: bool,
    pub visible_grid_mm: f64,
    pub grid_style: crate::render_config::GridStyle,
    pub auto_focus: bool,
    pub zoom_step: f32,
    /// "Two-finger scroll pans": a pixel-delta scroll pans instead of zooming.
    pub trackpad_pan: bool,
    /// Preferences "Mouse wheel": zoom (default) or scroll the view.
    pub wheel_mode: WheelMode,
    /// Preview rubber-banded wires while a selection floats (mirrors the
    /// "Keep wires connected when moving" preference).
    pub move_keeps_wires: bool,
    /// How the rubber-band preview of a wire or bus bends.
    pub corner_rule: signex_types::corner::CornerRule,
    /// How the drag ghost's rubber-banded wires bend (#1669).
    pub drag_wiring: signex_types::corner::DragWiringMode,
    /// Active tool; decides whether the Active Bar shows the draw-mode pill,
    /// which widens the bar the right-click hit-test must centre.
    pub current_tool: crate::app::Tool,
    /// Where the Active Bar sits across the window: centred on the canvas
    /// between the docks and kept inside the window (#2854). The overlay
    /// draws the bar from the same span.
    pub active_bar_span: crate::active_bar::BarSpan,
    /// The Active bar size, which sizes the bar the right-click hit-test
    /// measures.
    pub active_bar_size: crate::active_bar::ActiveBarSize,
    /// The Active Bar took the last right press, so its release is not a
    /// canvas right-click.
    pub swallow_right_release: bool,
    pub wire_color_overrides: &'a std::collections::HashMap<uuid::Uuid, signex_types::theme::Color>,
    /// Resolved net-class style per wire and junction, read from app state
    /// so the canvas never reaches into the project. See
    /// [`crate::schematic_runtime::WireStyling`] for the precedence.
    pub wire_class_styles: &'a crate::schematic_runtime::WireClassStyles,
    /// The class-style cache's revision for `wire_class_styles`; moves when
    /// the map does.
    pub wire_class_revision: u64,
    /// The sheet's project defaults for unset widths and sizes (#2026).
    pub schematic_defaults: signex_types::schematic::SchematicDefaults,
    /// The sheet's project designator standard, for how references draw
    /// (#1416).
    pub designator_standard: Option<signex_types::designator::DesignatorStandard>,
    pub selection_filters: &'a std::collections::HashSet<crate::active_bar::SelectionFilter>,
    /// Content attached to the cursor, for the window whose document is the
    /// session's target sheet only (`None` everywhere else).
    pub placement: Option<&'a PlacementGhost>,
    /// The sheet's border, objects and inks for the off-sheet cue (#3845).
    pub off_sheet: off_sheet::OffSheetView<'a>,
    /// A power port is armed (app-wide `pending_power`). Every window must
    /// treat the Component tool as a placing tool then, not only the one
    /// whose canvas holds the cursor ghost (#1776).
    pub power_port_pending: bool,
    /// The unions hidden on the sheet in view and their inks (mockup row 158).
    pub unions: crate::schematic_runtime::unions::UnionView<'a>,
    /// The Notebook badges of the sheet's design and their inks (mockup row 197).
    pub notebook_badges: crate::schematic_runtime::notebook_badges::NotebookBadgeView<'a>,
    /// The compiled rich text notes (#1114, mockup row 203).
    pub rich_notes: Option<&'a crate::schematic_runtime::rich_note::RichNoteRenders>,
    /// Device pixels per logical pixel in the window this canvas draws in
    /// (`UiState::device_px_per_logical_px`): the stroke floor and the
    /// hairline snap work on that grid (#1887).
    pub device_px_per_logical_px: f32,
    /// The antialiasing preference, for the shaders of a GPU-mounted sheet
    /// (#3590, #199); iced's own layers take it at startup.
    pub antialiasing: bool,
    /// Where the shaders of a GPU-mounted sheet say that the device refused
    /// their pipelines (#199); `None`: only logged.
    pub pipeline_check: Option<&'a crate::gpu_check::PipelineCheck>,
    /// The pictures of placed images read so far (#1116); `None` draws
    /// every image as still loading.
    pub image_cache: Option<&'a crate::app::images::ImageCache>,
    /// The drawn timing diagrams of this canvas's sheet (#3522); `None`
    /// draws every one as its placeholder.
    pub timing: Option<crate::app::timing::SheetTimings<'a>>,
}

impl CanvasViewPrefs<'_> {
    /// The widths wires and buses are drawn, hit and boxed at.
    #[must_use]
    pub fn wire_widths(&self) -> crate::schematic_runtime::WireWidths<'_> {
        crate::schematic_runtime::WireWidths {
            class_styles: Some(self.wire_class_styles),
            defaults: self.schematic_defaults,
            designator_standard: self.designator_standard,
            special_strings: None,
            rich_notes: self.rich_notes,
            variant_values: None,
            directive_nets: None,
        }
    }

    /// The wire styling the renderer draws with: the per-net colour
    /// override over the net-class style.
    #[must_use]
    pub fn wire_styling(&self) -> crate::schematic_runtime::WireStyling<'_> {
        crate::schematic_runtime::WireStyling {
            color_overrides: self.wire_color_overrides,
            class_styles: self.wire_class_styles,
            class_revision: self.wire_class_revision,
        }
    }
}

/// The schematic `canvas::Program` — a per-frame *view* of the app state,
/// not an owner of it (#631). Built in `view` from two borrows: the
/// per-window [`CanvasSlot`] (caches, camera, per-window interaction state)
/// and [`CanvasViewPrefs`] (read from app state each frame). `Deref` to the
/// slot keeps `self.selected`, `self.camera()` and the like short.
pub struct SchematicCanvas<'a> {
    slot: &'a CanvasSlot,
    prefs: CanvasViewPrefs<'a>,
    /// Whether this canvas draws the whole sheet or only what the GPU shader
    /// beneath it cannot (#199).
    mode: ContentMode,
    /// Who draws the rotated texts of a GPU-mounted sheet's text layer
    /// (#3590): `Gpu` where the glyph shader is mounted under it.
    glyph_meshes: signex_gfx::primitive::text::GlyphMeshDrawer,
    /// Extension marks on this sheet (#3068), drawn under the selection.
    marks: Option<crate::canvas_marks::MarkLayer>,
    /// Extension overlays on this sheet, drawn above the marks.
    overlays: Option<crate::canvas_overlays::OverlayLayer>,
}

impl<'a> SchematicCanvas<'a> {
    /// A placement, drawing or Measure tool is armed, or a part or power
    /// port waits on the cursor: the canvas shows the crosshair.
    pub(crate) fn has_armed_tool(&self) -> bool {
        self.prefs.current_tool != crate::app::Tool::Select
            || self.prefs.power_port_pending
            || self.prefs.placement.is_some()
    }

    /// What the content scene draws instead of the stored values.
    fn scene_overrides(&self) -> crate::schematic_runtime::SceneOverrides<'_> {
        crate::schematic_runtime::SceneOverrides {
            wire_styling: Some(self.prefs.wire_styling()),
            designators: Some(&self.slot.designators),
            special_strings: self.slot.special_strings.as_ref(),
            defaults: self.prefs.schematic_defaults,
            designator_standard: self.prefs.designator_standard,
            rich_notes: self.prefs.rich_notes,
            not_fitted: Some(&self.slot.not_fitted),
            not_fitted_style: self.slot.not_fitted_style,
            variant_values: Some(&self.slot.variant_values),
            variant_value_ink: Some(self.prefs.graphite.variant_value),
            // The whole sheet's map, also while a drag draws part of it.
            directive_nets: (self.slot.render_cache.as_ref()).map(|c| c.directive_nets()),
        }
    }

    /// The moving items of this drag frame and the ids the static layer
    /// leaves out; `None` when nothing is being dragged.
    fn drag_frame(
        &self,
        state: &CanvasState,
        drag_offset: Option<(f64, f64)>,
    ) -> Option<drag_layers::DragFrame> {
        let (dx, dy) = drag_offset?;
        let snap = self.active_snapshot()?;
        if self.selected.is_empty() {
            return None;
        }
        let revision = self.render_cache.as_ref().map_or(0, |c| c.revision());
        let mut layers = self.drag_layers.borrow_mut();
        let session = layers.session_for(snap, revision, &self.selected);
        if let Some(frame) = self.ready_ghost_frame(state, drag_offset, revision) {
            return Some(frame);
        }
        // A grip moves one end, never the whole selection: until its ghost is
        // ready the sheet is drawn as it stands.
        if state.held_grip().is_some() {
            return None;
        }
        // Locked items stay in place in the ghost, as on commit (#1918).
        let moved = state.ghost.plain_selection(revision, &self.selected);
        Some(drag_layers::DragFrame {
            moving: std::rc::Rc::new(shift_snapshot_for_selection(&session.lifted, moved, dx, dy)),
            skip: session.ids.clone(),
        })
    }

    /// Whether a move is in flight: a drag, or a float that is not stale.
    /// The cheap half of [`Self::drag_delta`], which is `Some` exactly then.
    fn is_moving(&self, state: &CanvasState) -> bool {
        state.move_dragging
            && !self.float_is_stale(state)
            && state.move_origin.is_some()
            && state.move_current.is_some()
    }

    /// The snapped drag/float delta, while a move is in flight.
    fn drag_delta(&self, state: &CanvasState) -> Option<(f64, f64)> {
        if !self.is_moving(state) {
            return None;
        }
        if let Some(grip) = state.held_grip() {
            return self.grip_delta(state, grip);
        }
        state
            .move_origin
            .zip(state.move_current)
            .map(|((ox, oy), (cx, cy))| {
                let revision = self.render_cache.as_ref().map_or(0, |c| c.revision());
                drag_preview::snapped_move_delta_with(
                    self.active_snapshot(),
                    &self.selected,
                    cx - ox,
                    cy - oy,
                    self.prefs.snap_enabled,
                    self.prefs.snap_grid_mm,
                    self.prefs.snap_hotspots.then(|| {
                        signex_types::schematic::hotspot_capture_radius(
                            if self.prefs.snap_enabled {
                                self.prefs.snap_grid_mm
                            } else {
                                0.0
                            },
                        )
                    }),
                    Some((&self.hotspot_cache, revision)),
                )
            })
    }

    /// Compute the rubber-banded ghost for the current drag delta, once per
    /// delta step: the pass is too heavy for `draw`, so it runs from `update`.
    /// With a very large selection the plain shift stands in instead.
    fn refresh_drag_ghost(&self, state: &mut CanvasState) {
        let Some((dx, dy)) = self.drag_delta(state) else {
            state.ghost.clear();
            self.hotspot_cache.borrow_mut().clear();
            return;
        };
        if let Some(grip) = state.held_grip() {
            self.refresh_grip_ghost(state, grip, (dx, dy));
            return;
        }
        let too_big = self.selected.len() > drag_preview::MAX_RUBBER_BAND_GHOST_ITEMS;
        if self.selected.is_empty() {
            return;
        }
        let keep_wires = self.keeps_wires(state);
        if let (Some(snap), Some(cache)) = (self.active_snapshot(), self.render_cache.as_ref()) {
            if !keep_wires || too_big {
                state
                    .ghost
                    .hold_locked(snap, cache.revision(), &self.selected, keep_wires);
                if let Some(held) = state.ghost.take_unreported_held() {
                    crate::diagnostics::log_locked_holds(&held);
                }
                return;
            }
            let (gx, gy) = self.ghost_delta(dx, dy);
            state.ghost.refresh_wired(
                snap,
                cache.revision(),
                &self.selected,
                (gx, gy),
                self.prefs.drag_wiring,
            );
            if let Some(held) = state.ghost.take_unreported_held() {
                crate::diagnostics::log_locked_holds(&held);
            }
        }
    }

    /// The drag delta the rubber-banded ghost is computed and looked up at.
    fn ghost_delta(&self, dx: f64, dy: f64) -> (f64, f64) {
        drag_preview::ghost_delta(dx, dy, self.prefs.snap_enabled, self.camera().scale)
    }

    pub fn new(slot: &'a CanvasSlot, prefs: CanvasViewPrefs<'a>) -> Self {
        Self {
            slot,
            prefs,
            mode: ContentMode::Cpu,
            glyph_meshes: signex_gfx::primitive::text::GlyphMeshDrawer::Canvas,
            marks: None,
            overlays: None,
        }
    }

    /// Compute the "focus" uuid set when auto_focus is on — members of
    /// the current selection. Returns None when auto_focus is off; the
    /// renderer then draws every item at full alpha.
    ///
    /// #631 — lives on the borrowing view, not the slot: `auto_focus` is
    /// a `UiState` setting read through `prefs`, while `selected` is the
    /// window's own state reached through `Deref`.
    fn auto_focus_set(&self) -> Option<crate::schematic_runtime::FocusSet> {
        // The net highlight and a cross-probe from the notebook (#3092)
        // keep their elements bright the same way.
        self.slot.focus_set(self.prefs.auto_focus)
    }
}

impl std::ops::Deref for SchematicCanvas<'_> {
    type Target = CanvasSlot;

    fn deref(&self) -> &Self::Target {
        self.slot
    }
}

impl canvas::Program<Message> for SchematicCanvas<'_> {
    type State = CanvasState;

    fn update(
        &self,
        state: &mut CanvasState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        // An edge pan moved the view: the redraw replays the pointer (#2872).
        let (taken, cursor) = self.edge_pan.intake(event, cursor, bounds);
        let event = &*taken;
        let action = self.dispatch_event(state, event, bounds, cursor);
        self.edge_pan.set_dragging(state.is_box_selecting());
        if self.mode == ContentMode::GpuOverlay {
            return self.publish_drag(state, action);
        }
        action
    }

    fn draw(
        &self,
        state: &CanvasState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        self.draw_surface(state, renderer, bounds, cursor, false)
            .layers
    }

    fn mouse_interaction(
        &self,
        state: &CanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        // Pan and move cursors while dragging; otherwise the arrow, or the
        // crosshair while a tool is armed (`cursor::tool_cursor`).
        if state.panning {
            mouse::Interaction::Grabbing
        } else if state.middle_zoom.is_some() {
            mouse::Interaction::ResizingVertically
        } else if state.move_dragging {
            mouse::Interaction::Move
        } else if cursor.is_over(bounds) {
            cursor::tool_cursor(self.has_armed_tool())
        } else {
            mouse::Interaction::default()
        }
    }
}

// ─── Canvas events sent to the app ────────────────────────────

#[derive(Debug, Clone)]
pub enum CanvasEvent {
    CursorAt {
        x: f32,
        y: f32,
        zoom_pct: f64,
    },
    CursorMoved,
    /// The pointer left the canvas, or an overlay now covers it: drop the hover.
    CursorLeft,
    /// The user moved the view with the pointer: a wheel zoom or a pan drag.
    /// Handled like [`Self::CursorMoved`]; a separate event so the app can
    /// tell a deliberate gesture from a hover or a queued fit landing.
    ViewMoved,
    FitAll,
    /// Frame the current selection (`zoom_to_selection_area`, #1256).
    FitSelection,
    /// Recentre on the last reported cursor position, keeping the zoom.
    CenterAtCursor,
    /// Redraw was asked for (`refresh_view`): drop the active canvas's caches.
    RedrawRequested,
    /// The edge pan timer ticked (#2872): pan toward the edge the pointer is at.
    EdgePanTicked,
    /// What the edge pan hears outside a canvas (#3496).
    EdgePan(crate::app::edge_pan::EdgePanMsg),
    /// Left-click at world coordinates — triggers hit-testing or tool action.
    Clicked {
        world_x: f64,
        world_y: f64,
    },
    /// Ctrl+Left-click for multi-select.
    CtrlClicked {
        world_x: f64,
        world_y: f64,
    },
    /// Alt+Left-click: a Notebook badge lists its blocks (#3211); anywhere
    /// else it is a plain click.
    AltClicked {
        world_x: f64,
        world_y: f64,
    },
    /// Double-click at world coordinates.
    DoubleClicked {
        world_x: f64,
        world_y: f64,
        screen_x: f32,
        screen_y: f32,
    },
    /// Box selection — select all items within the rectangle (world coords).
    BoxSelect {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        /// Which way the box was dragged (#1257).
        direction: BoxDirection,
    },
    /// Drag-move completed — move all selected items by delta (world coords).
    MoveSelected {
        dx: f64,
        dy: f64,
        /// How this gesture treats wires (#1266).
        connections: MoveConnections,
    },
    /// Click-click move picked up at this world point (#271).
    MovePicked {
        world_x: f64,
        world_y: f64,
    },
    /// A grip drag dropped one end of a selected wire (its start when
    /// `start`) at `(x, y)`, snapped (world coords).
    WireEndDragged {
        wire: uuid::Uuid,
        start: bool,
        x: f64,
        y: f64,
        /// How this gesture treats wires (#1266).
        connections: MoveConnections,
    },
    /// A handle drag dropped a Bezier with these four points (world coords).
    BezierPointsDragged {
        drawing: uuid::Uuid,
        points: [signex_types::schematic::Point; 4],
    },
}

mod gesture;

#[cfg(test)]
mod active_bar_hit;
#[cfg(test)]
mod app_loop_bench_tests;
#[cfg(test)]
mod background_reuse_tests;
#[cfg(test)]
mod drag_invalidation_tests;
#[cfg(test)]
mod draw_order_tests;
#[cfg(test)]
mod ghost_split_tests;
#[cfg(test)]
mod ghost_tests;
#[cfg(test)]
mod gpu_mount_drag_tests;
#[cfg(test)]
pub(crate) mod gpu_mount_tests;
#[cfg(test)]
mod gpu_text_reuse_tests;
#[cfg(test)]
pub(crate) mod grid_order_tests;
#[cfg(test)]
mod halo_cache_tests;
#[cfg(test)]
mod hit_cache_tests;
#[cfg(test)]
mod middle_zoom_tests;
#[cfg(test)]
mod notebook_badge_pixel_tests;
#[cfg(test)]
pub(crate) mod overlay_camera_tests;
#[cfg(test)]
mod pan_bench_tests;
#[cfg(test)]
pub(crate) mod pan_reuse_pixel_tests;
#[cfg(test)]
mod pan_reuse_tests;
#[cfg(test)]
pub(crate) mod render_bench_tests;
#[cfg(test)]
mod rotated_label_pixel_tests;
#[cfg(test)]
mod rotated_text_reuse_tests;
#[cfg(test)]
mod sheet_color_tests;
#[cfg(test)]
mod view_gesture_tests;
#[cfg(test)]
mod wire_grip_tests;

#[cfg(test)]
mod tests {
    use super::*;

    static NO_CLASS_STYLES: std::sync::LazyLock<crate::schematic_runtime::WireClassStyles> =
        std::sync::LazyLock::new(Default::default);

    /// Minimal render settings for the tests below. `update_pending_fit`
    /// only touches the camera, so the values here just have to exist —
    /// #631 moved the method onto the borrowing view, which needs both
    /// halves to be constructed.
    pub(super) fn test_prefs<'a>(
        overrides: &'a std::collections::HashMap<uuid::Uuid, signex_types::theme::Color>,
        filters: &'a std::collections::HashSet<crate::active_bar::SelectionFilter>,
    ) -> CanvasViewPrefs<'a> {
        test_prefs_styled(overrides, filters, &NO_CLASS_STYLES)
    }

    /// [`test_prefs`] with a net-class style map, for the tests of what the
    /// canvas does with one (hit areas).
    pub(super) fn test_prefs_styled<'a>(
        overrides: &'a std::collections::HashMap<uuid::Uuid, signex_types::theme::Color>,
        filters: &'a std::collections::HashSet<crate::active_bar::SelectionFilter>,
        class_styles: &'a crate::schematic_runtime::WireClassStyles,
    ) -> CanvasViewPrefs<'a> {
        let colors =
            signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteLight);
        CanvasViewPrefs {
            grid_visible: true,
            theme_bg: crate::render_config::to_iced(&colors.background),
            theme_grid: crate::render_config::to_iced(&colors.grid),
            theme_paper: crate::render_config::to_iced(&colors.paper),
            canvas_colors: colors,
            graphite: GraphiteCanvasInk::from_tokens(&signex_types::theme::theme_tokens(
                signex_types::theme::ThemeId::GraphiteLight,
            )),
            canvas_ink: crate::kit::canvas_ink::CanvasInk::for_theme(
                signex_types::theme::ThemeId::GraphiteLight,
            ),
            snap_enabled: true,
            snap_grid_mm: 1.27,
            snap_hotspots: false,
            unit: signex_types::coord::Unit::Mm,
            wire_tool_active: false,
            visible_grid_mm: 1.27,
            grid_style: crate::render_config::GridStyle::Dots,
            auto_focus: false,
            zoom_step: 1.1,
            trackpad_pan: false,
            wheel_mode: WheelMode::Zoom,
            move_keeps_wires: true,
            corner_rule: Default::default(),
            drag_wiring: Default::default(),
            current_tool: crate::app::Tool::Select,
            active_bar_span: crate::active_bar::BarSpan::window(1400.0),
            active_bar_size: crate::active_bar::ActiveBarSize::Small,
            swallow_right_release: false,
            wire_color_overrides: overrides,
            wire_class_styles: class_styles,
            wire_class_revision: 0,
            schematic_defaults: Default::default(),
            designator_standard: None,
            selection_filters: filters,
            placement: None,
            off_sheet: Default::default(),
            power_port_pending: false,
            unions: crate::schematic_runtime::unions::UnionView {
                hidden: &[],
                ink: crate::schematic_runtime::unions::UnionInk::from_tokens(
                    &signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight),
                ),
            },
            notebook_badges: Default::default(),
            rich_notes: None,
            device_px_per_logical_px: 1.0,
            antialiasing: false,
            pipeline_check: None,
            image_cache: None,
            timing: None,
        }
    }

    #[test]
    fn a_sheet_fit_waits_for_a_viewport_larger_than_the_padding() {
        let canvas = CanvasSlot::new();
        canvas.fit_to_sheet();
        let before = canvas.live_camera();
        let zero = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(0.0, 0.0));
        assert!(!canvas.resolve_pending_fit(zero));
        assert_eq!(canvas.live_camera(), before);
        let real = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1200.0, 800.0));
        assert!(canvas.resolve_pending_fit(real), "the fit was kept");
    }

    #[test]
    fn cancel_pending_fit_clears_both_requests() {
        let canvas = CanvasSlot::new();
        canvas.fit_to_sheet();
        canvas.pending_fit.set(Some(Rectangle::new(
            iced::Point::ORIGIN,
            iced::Size::new(10.0, 10.0),
        )));
        canvas.cancel_pending_fit();
        let real = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1200.0, 800.0));
        assert!(!canvas.resolve_pending_fit(real));
    }

    /// #632 regression. The camera used to live in `CanvasState` (the
    /// `Program::State`) and be republished into a
    /// `live_camera: Cell<(f32, f32, f32)>` from `draw`, because `view(&self)`
    /// cannot reach a `Program::State`. Two homes, one of them refreshed only
    /// when a frame was drawn. Mutating the camera the way `Program::update`
    /// does must now be visible through `live_camera()` immediately — there is
    /// no second copy that could lag. Mirrors the same guard on `PcbCanvas`.
    #[test]
    fn live_camera_reflects_the_single_source_after_a_mutation() {
        // Arrange
        let canvas = CanvasSlot::new();
        let (x0, y0, s0) = canvas.live_camera();

        // Act — what `update_cursor_moved` does on a pan drag.
        canvas.camera_mut().pan(12.0, -7.0);

        // Assert
        let (x1, y1, s1) = canvas.live_camera();
        assert_eq!(x1, x0 + 12.0);
        assert_eq!(y1, y0 - 7.0);
        assert_eq!(s1, s0, "pan must not change scale");
    }

    /// #1333 — ERC markers share layer 3 with the selection overlay, so the
    /// layer must draw when there are markers and nothing is selected.
    #[test]
    fn erc_markers_draw_with_nothing_selected() {
        let mut canvas = CanvasSlot::new();
        let (overrides, filters) = Default::default();
        assert!(
            !SchematicCanvas::new(&canvas, test_prefs(&overrides, &filters))
                .selection_layer_needed(),
            "nothing selected and no markers: the layer has nothing to draw"
        );
        canvas.erc_markers.push(ErcMarker {
            x: 10.0,
            y: 10.0,
            severity: ErcMarkerSeverity::Error,
            net_level: false,
            caption: None,
            harness_entry: None,
            sheet_entry: None,
        });
        let view = SchematicCanvas::new(&canvas, test_prefs(&overrides, &filters));
        assert!(view.selected.is_empty());
        assert!(
            view.selection_layer_needed(),
            "an ERC marker must be drawn even when nothing is selected"
        );
        // Pin the draw path too, not only the predicate it consults.
        let sheet = signex_types::schematic::SchematicSheet::default();
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(400.0, 300.0));
        assert!(
            view.draw_selection(
                &crate::layout_probe::headless_renderer(),
                bounds,
                Some(&sheet),
                None
            )
            .is_some(),
            "the selection layer must produce geometry for the ERC marker"
        );
    }

    /// #632 — a fit request used to travel `CanvasSlot::pending_fit` →
    /// `CanvasState::pending_fit` → camera, two `take()`s deep, because the
    /// camera lived in the state the first hop was reaching. With one camera
    /// home the middle hop has no reader, so the request must be consumed and
    /// applied in a single `update_pending_fit` call.
    #[test]
    fn a_pending_fit_reaches_the_camera_in_one_hop() {
        // Arrange
        let canvas = CanvasSlot::new();
        let before = canvas.live_camera();
        canvas.pending_fit.set(Some(Rectangle::new(
            iced::Point::new(0.0, 0.0),
            iced::Size::new(100.0, 50.0),
        )));

        // Act
        let (overrides, filters) = Default::default();
        let view = SchematicCanvas::new(&canvas, test_prefs(&overrides, &filters));
        let action = view.update_pending_fit(Rectangle::new(
            iced::Point::new(0.0, 0.0),
            iced::Size::new(800.0, 600.0),
        ));

        // Assert
        assert!(
            action.is_some(),
            "consuming a fit must publish a redraw, or the new camera never reaches the screen"
        );
        assert!(
            canvas.pending_fit.get().is_none(),
            "the request must be consumed, not left to re-fire on the next event"
        );
        assert_ne!(
            canvas.live_camera(),
            before,
            "the fit must land on the camera `view` and `draw` read"
        );
    }

    /// #1771 — the status bar read a copy refreshed only by cursor events, so
    /// it showed 100% after a fit until the first interaction. It now reads
    /// the camera, which a fit has already moved.
    #[test]
    fn the_zoom_readout_follows_a_fit_without_any_cursor_event() {
        // Arrange
        let canvas = CanvasSlot::new();
        canvas.pending_fit.set(Some(Rectangle::new(
            iced::Point::new(0.0, 0.0),
            iced::Size::new(100.0, 50.0),
        )));
        let (overrides, filters) = Default::default();
        let view = SchematicCanvas::new(&canvas, test_prefs(&overrides, &filters));

        // Act
        let _ = view.update_pending_fit(Rectangle::new(
            iced::Point::new(0.0, 0.0),
            iced::Size::new(800.0, 600.0),
        ));

        // Assert
        let scale = f64::from(canvas.live_camera().2);
        let expected = scale / f64::from(signex_types::schematic::SCHEMATIC_ZOOM_100_SCALE) * 100.0;
        assert!((canvas.zoom_percent() - expected).abs() < 1e-9);
        assert!(
            (canvas.zoom_percent() - 100.0).abs() > 1.0,
            "a fit moves the zoom"
        );
    }

    /// A second consecutive call has nothing to consume. Before #632 the
    /// second `take()` (from `CanvasState`) made this ambiguous; now the
    /// absence of a pending request must simply be a no-op, so a fit does not
    /// keep re-applying and fighting the user's pan on every later event.
    #[test]
    fn a_consumed_fit_does_not_re_apply() {
        // Arrange
        let canvas = CanvasSlot::new();
        let bounds = Rectangle::new(iced::Point::new(0.0, 0.0), iced::Size::new(800.0, 600.0));
        canvas.pending_fit.set(Some(Rectangle::new(
            iced::Point::new(0.0, 0.0),
            iced::Size::new(100.0, 50.0),
        )));
        let (overrides, filters) = Default::default();
        let view = SchematicCanvas::new(&canvas, test_prefs(&overrides, &filters));
        let _ = view.update_pending_fit(bounds);
        let after_fit = canvas.live_camera();

        // Act — the user pans, then another event arrives.
        canvas.camera_mut().pan(5.0, 5.0);
        let action = view.update_pending_fit(bounds);

        // Assert
        assert!(action.is_none(), "no pending request, no action");
        assert_eq!(
            canvas.live_camera(),
            (after_fit.0 + 5.0, after_fit.1 + 5.0, after_fit.2),
            "the pan must survive — a stale fit must not snap the camera back"
        );
    }
}
