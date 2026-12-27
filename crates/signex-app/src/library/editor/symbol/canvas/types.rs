//! Canvas surface types — the upward action enum, the rotate-pivot
//! mode, the tool enum, and the Program `State` struct. Pure code
//! motion out of `mod.rs`; re-exported there (`pub use types::…`) so
//! external consumers (`standalone.rs`, `documents.rs`) keep importing
//! them from `…::symbol::canvas`.

use super::super::state::{GraphicHandle, SnapHit, SymbolContextTarget, SymbolSelection};

/// The actions a [`SymbolCanvas`](super::SymbolCanvas) can emit upward.
#[derive(Debug, Clone)]
pub enum CanvasAction {
    AddPin {
        x: f64,
        y: f64,
    },
    /// Place an axis-aligned rectangle spanning the two opposite
    /// corners `(from_x, from_y)` and `(to_x, to_y)` (both grid-snapped
    /// mm world positions). Emitted on the second click of a two-click
    /// draw flow (1st click = first corner, 2nd click = opposite
    /// corner); the handler normalizes the corners.
    AddRectangle {
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
    },
    /// Place a line segment from `from` to `to` (both grid-snapped
    /// mm world positions). Emitted on the second click of a
    /// two-click draw flow.
    AddLine {
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
    },
    /// Place a circle with center `(cx, cy)` and the given radius.
    /// Emitted on the second click of a two-click draw flow
    /// (1st click = center, 2nd click = edge defines radius).
    AddCircle {
        cx: f64,
        cy: f64,
        radius: f64,
    },
    /// Place an arc with center, radius, and start/end angles in degrees
    /// (0° = right, 90° = up in world coords). Emitted on the third
    /// click of a three-click draw flow.
    AddArc {
        cx: f64,
        cy: f64,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    },
    /// The three-click Place Arc gesture's third click swept >= 360°
    /// (unwrapped `end - start`) — a full turn or more, which the
    /// commit-normalization swap would collapse to `start == end` (an
    /// invisible, unselectable point-arc that still saves to disk).
    /// Emitted instead of `AddArc`; the gesture's `CanvasState` fields
    /// are left untouched so the third click is effectively ignored
    /// and the user can keep dragging toward a valid sweep.
    ArcSweepRejected,
    /// Place a pie wedge: the three-click Arc gesture, closed to its center.
    AddPie {
        cx: f64,
        cy: f64,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    },
    /// Place an elliptical arc; emitted on the fifth click. Angles are
    /// geometric and may be a raw clockwise drag, normalised on commit.
    AddEllipticalArc {
        cx: f64,
        cy: f64,
        radius_x: f64,
        radius_y: f64,
        start_deg: f64,
        end_deg: f64,
    },
    /// Place a round rectangle on two opposite corners (second click).
    AddRoundRectangle {
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
    },
    /// One click of the four-click Bezier gesture (start, C1, C2, end),
    /// collected in `SymbolEditorView::polygon_vertices`; the fourth places
    /// the curve. Esc / right-click cancel through `PolygonCancel`.
    BezierClick {
        x: f64,
        y: f64,
    },
    /// Stamp a default text label "Text" anchored at `(x, y)`.
    AddText {
        x: f64,
        y: f64,
    },
    /// Append one grid-snapped vertex to the Place Polygon stash
    /// (`SymbolEditorView::polygon_vertices`). Emitted on a plain
    /// click while the `PlacePolygon` tool is active and the click
    /// doesn't match a close gesture.
    PolygonClick {
        x: f64,
        y: f64,
    },
    /// Commit the Place Polygon stash: pushes a closed-polygon graphic
    /// when it holds a valid ring (>= 3 vertices after normalising),
    /// otherwise silently discards it. Emitted by any of the close
    /// gestures — click on the first vertex, double-click, or Enter.
    PolygonCommit,
    /// Discard the Place Polygon stash with no commit. Emitted by Esc
    /// or a right-click while a polygon placement is in flight.
    PolygonCancel,
    Select(SymbolSelection),
    Deselect,
    Move {
        x: f64,
        y: f64,
    },
    /// Shift every pin and graphic by `(dx, dy)` mm.
    /// Emitted while the user drags with `SymbolSelection::All`.
    MoveAll {
        dx: f64,
        dy: f64,
    },
    /// Drag-to-resize a graphic handle. Fired continuously while the
    /// user drags the handle of a placed graphic in the Select tool.
    MoveGraphicHandle {
        idx: usize,
        handle: GraphicHandle,
        x: f64,
        y: f64,
    },
    // ── View / camera ──
    /// Pan the camera by `(dx, dy)` screen pixels. Fired by a right-button
    /// drag.
    Pan {
        dx: f32,
        dy: f32,
    },
    /// Zoom centred on `(sx, sy)` (canvas-local pixels). Positive
    /// `delta` zooms in.
    Zoom {
        sx: f32,
        sy: f32,
        delta: f32,
    },
    /// Zoom centred on `(sx, sy)` by an absolute scale `factor` (a trackpad
    /// pinch or a middle-button drag). Greater than 1 zooms in.
    ZoomFactor {
        sx: f32,
        sy: f32,
        factor: f32,
    },
    /// Fit the symbol bbox into the viewport (Home key).
    Fit,
    /// The canvas measured its real size while a Fit / centre-origin
    /// camera request was queued, or at a size other than the last one.
    ViewportMeasured {
        width: f32,
        height: f32,
        /// The event's own action, so measuring never swallows it.
        then: Option<Box<CanvasAction>>,
    },
    /// Cursor world position update — drives the status footer.
    /// `None` clears the readout when the cursor leaves bounds.
    CursorAt {
        x_mm: Option<f64>,
        y_mm: Option<f64>,
    },
    /// Emitted on `ButtonReleased(Left)` when a drag was in progress.
    /// The dispatcher uses this to close the draft's move run so the next drag
    /// starts a fresh undo snapshot group.
    DragCommit,
    /// Undo — Ctrl+Z while the canvas has keyboard focus.
    Undo,
    /// Redo — Ctrl+Y / Ctrl+Shift+Z while the canvas has keyboard focus.
    Redo,
    /// A right-release-without-pan-motion — open the context menu at
    /// window-absolute `(x, y)`. `target` is what the release-time
    /// hit-test found (pin / graphic / empty canvas).
    ShowContextMenu {
        x: f32,
        y: f32,
        target: SymbolContextTarget,
    },
    /// A right-release without pan motion, with nothing in flight,
    /// while a placement tool is active: return to Select. The right
    /// button backs out in the same two steps as Esc — the first click
    /// cancels an in-flight gesture, the next leaves the tool (#170).
    LeaveTool,
    /// An in-flight right-drag just crossed the pan motion threshold
    /// while the context menu was open — close it (the context menu
    /// and a pan can't coexist; mirrors the footprint canvas's
    /// `pan_on_cursor_moved`).
    CloseContextMenu,
}

/// Canvas tools — Altium-style `Tool` enum scoped to this surface.
/// Mirrors the SchLib Place menu: Pin / Line / Rectangle / Ellipse
/// (Circle) / Arc / Text / Polygon / Bezier / Pie / Elliptical Arc /
/// Round Rectangle are the working tools (#2838).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolTool {
    Select,
    AddPin,
    PlaceRectangle,
    PlaceLine,
    PlaceCircle,
    PlaceArc,
    PlaceText,
    /// Click-collect closed polygon (>= 3 vertices) — see
    /// `SymbolEditorView::polygon_vertices` and the close gestures
    /// documented on `CanvasAction::PolygonClick` / `PolygonCommit` /
    /// `PolygonCancel`.
    PlacePolygon,
    /// Four clicks: start, C1, C2, end.
    PlaceBezier,
    /// The Arc gesture (center, radius + start, end), closed to the center.
    PlacePie,
    /// Five clicks: center, X radius, Y radius, start, end.
    PlaceEllipticalArc,
    /// The Rectangle's two clicks, with the default corner radius.
    PlaceRoundRectangle,
}

impl SymbolTool {
    pub fn label(self) -> &'static str {
        match self {
            SymbolTool::Select => "Select",
            SymbolTool::AddPin => "Add Pin",
            SymbolTool::PlaceRectangle => "Rectangle",
            SymbolTool::PlaceLine => "Line",
            SymbolTool::PlaceCircle => "Ellipse",
            SymbolTool::PlaceArc => "Arc",
            SymbolTool::PlaceText => "Text",
            SymbolTool::PlacePolygon => "Polygon",
            SymbolTool::PlaceBezier => "Bezier",
            SymbolTool::PlacePie => "Pie Chart",
            SymbolTool::PlaceEllipticalArc => "Elliptical Arc",
            SymbolTool::PlaceRoundRectangle => "Round Rectangle",
        }
    }
}

/// Canvas-program ephemeral state — drag + pan tracking.
#[derive(Debug, Default)]
pub struct CanvasState {
    /// The bars of the symbol's overbar texts (#4317), laid out once and
    /// reused by every redraw; a cache, never read by `update`.
    pub(crate) overbars: std::cell::RefCell<crate::text_overbar::OverbarLayouts>,
    /// Ctrl/Cmd held, from `ModifiersChanged` (mouse events carry no
    /// modifiers); a modified scroll keeps zooming under "Two-finger scroll pans".
    pub zoom_modifier: bool,
    /// Shift held, from `ModifiersChanged`; Shift+wheel pans sideways in
    /// "Mouse wheel: Scroll" mode.
    pub shift_held: bool,
    /// True when the user is mid-drag of the currently-selected pin.
    pub dragging: bool,
    /// `(graphic_idx, handle)` while the user drags a graphic resize
    /// handle. `None` outside of a handle drag. Mutually exclusive
    /// with `dragging` — a click either lands on a pin or on a
    /// graphic handle, never both.
    pub dragging_handle: Option<(usize, GraphicHandle)>,
    /// Anchor offset (anchor - cursor) captured on drag start so
    /// selected items keep their click point while moving.
    pub drag_anchor_offset: Option<(f64, f64)>,
    /// Last world position during an All-selection drag. Used to
    /// compute delta-based `MoveAll` events since there is no single
    /// anchor to absolute-position against.
    pub last_drag_world_pos: Option<(f64, f64)>,
    /// True while the user holds the right button to pan.
    pub panning: bool,
    /// The middle-button drag zooming the view, while it is held.
    pub middle_zoom: Option<crate::canvas::middle_zoom::MiddleZoom>,
    /// A zoom was published: the next redraw re-tracks the pointer at the
    /// new camera, so a tool's preview stays under it.
    pub middle_zoom_follow: bool,
    /// Last cursor screen position during a pan, used to compute
    /// per-frame deltas.
    pub last_pan_pos: Option<iced::Point>,
    /// Fixed screen position of the secondary-button press that armed
    /// the current pan — the origin the cumulative pan-motion latch
    /// (`pan_moved_past_threshold`) measures against, distinct from
    /// `last_pan_pos` (which moves every frame). Cleared on release /
    /// cursor-left.
    pub secondary_press_pos: Option<iced::Point>,
    /// Set the first time a right-button drag's CUMULATIVE
    /// displacement from `secondary_press_pos` crosses the pan motion
    /// threshold (mirrors the footprint canvas's `pan_moved`). A
    /// right-release with this still `false` opens the context menu
    /// instead of having panned; cleared on release.
    pub pan_moved: bool,
    /// World-space anchor of a rubber-band box selection in progress.
    /// Set on `ButtonPressed(Left)` that hits empty space; cleared on
    /// `ButtonReleased(Left)`.
    pub box_select_origin: Option<(f64, f64)>,
    /// Current cursor world position while a box selection is being
    /// dragged. Updated every `CursorMoved`; used by `draw()` to
    /// paint the rubber band in real time. Direction:
    /// `current.x > origin.x` → Window (blue),
    /// `current.x < origin.x` → Crossing (green).
    pub box_select_current: Option<(f64, f64)>,
    /// First click world position while in the `PlaceLine` two-click
    /// draw flow. `None` = waiting for the first click;
    /// `Some((x, y))` = first point set, next click commits the line.
    pub line_from: Option<(f64, f64)>,
    /// Cursor position (snapped) updated every `CursorMoved` while
    /// `line_from.is_some()`, used to paint the rubber-band preview.
    pub line_cursor: Option<(f64, f64)>,
    /// First click corner while in the `PlaceRectangle` two-click draw
    /// flow. `None` = waiting for the first corner; `Some((x, y))` =
    /// first corner set, next click commits the opposite corner.
    pub rect_from: Option<(f64, f64)>,
    /// Cursor position (snapped) updated every `CursorMoved` while
    /// `rect_from.is_some()`, used to paint the rubber-band preview.
    pub rect_cursor: Option<(f64, f64)>,
    /// First click center while in the `PlaceCircle` two-click draw flow.
    pub circle_center: Option<(f64, f64)>,
    /// Live cursor (snapped) while `circle_center.is_some()`, used for
    /// the radius rubber-band preview.
    pub circle_cursor: Option<(f64, f64)>,
    /// First click center while in the `PlaceArc` three-click draw flow.
    pub arc_center: Option<(f64, f64)>,
    /// Second click: `(radius_mm, start_deg)` once the radius and start
    /// angle have been committed by the second click.
    pub arc_radius_start: Option<(f64, f64)>,
    /// Live cursor for arc rubber-band preview (both Phase 1 and 2).
    pub arc_cursor: Option<(f64, f64)>,
    /// Unwrapped (cumulative) end-angle in degrees, updated every
    /// `CursorMoved` while Phase 2 is active. Unlike a raw `atan2`
    /// result this never jumps at the ±180° boundary so arcs that
    /// cross 0° / 360° render continuously.
    pub arc_end_deg_unwrapped: Option<f64>,
    /// Live cursor (snapped) updated every `CursorMoved` while the
    /// Place Polygon stash (`SymbolEditorView::polygon_vertices`,
    /// NOT stored here — see that field's doc comment) is non-empty —
    /// the open end of the rubber-band preview polyline. Purely a
    /// view-layer readout, so it's harmless for this to be ephemeral
    /// per-widget-slot state that could in principle be stale right
    /// after a tab switch; it never drives a commit by itself.
    pub polygon_cursor: Option<(f64, f64)>,
    /// The Elliptical Arc clicks so far.
    pub ellipse: super::input::ellipse::EllipseGesture,
    /// Timestamp of the last `PlacePolygon` left-click — paired with
    /// `polygon_last_click_pos` to detect the close-by-double-click
    /// gesture (300 ms, same snapped vertex) without appending a
    /// duplicate vertex. Ephemeral click-timing only, not vertex data
    /// — see `polygon_cursor`'s doc comment for why that's safe to
    /// leave in this per-widget-slot state.
    pub polygon_last_click_time: Option<std::time::Instant>,
    /// Grid-snapped world position of the last `PlacePolygon`
    /// left-click, paired with `polygon_last_click_time` for the
    /// double-click check — the second click must land on the exact
    /// same snapped vertex, not just within a fixed mm radius, so a
    /// fine snap grid can't misread two adjacent-but-distinct clicks
    /// as a double-click.
    pub polygon_last_click_pos: Option<(f64, f64)>,
    /// Grid-snapped cursor position while the `AddPin` tool is active:
    /// the ghost-pin preview anchor, and where the pin lands when the
    /// button is released.
    pub pin_cursor: Option<(f64, f64)>,
    /// `AddPin` press seen, release pending: the pin is placed where
    /// the button is released, so press-drag-release positions it.
    pub pin_armed: bool,
    /// The snap target the dragged or drawn point last landed on (#3506);
    /// the canvas rings and names it.
    pub snap_hit: Option<SnapHit>,
    /// The `SymbolEditorView::tool_epoch` these gestures belong to.
    pub gesture_epoch: u64,
}

impl CanvasState {
    /// Drop every half-placed gesture when the document's tool changed.
    pub fn sync_tool_epoch(&mut self, epoch: u64) {
        if self.gesture_epoch == epoch {
            return;
        }
        self.gesture_epoch = epoch;
        self.line_from = None;
        self.line_cursor = None;
        self.rect_from = None;
        self.rect_cursor = None;
        self.circle_center = None;
        self.circle_cursor = None;
        self.arc_center = None;
        self.arc_radius_start = None;
        self.arc_cursor = None;
        self.arc_end_deg_unwrapped = None;
        self.polygon_cursor = None;
        self.polygon_last_click_time = None;
        self.polygon_last_click_pos = None;
        self.ellipse = Default::default();
        self.pin_cursor = None;
        self.pin_armed = false;
        self.snap_hit = None;
    }
}
