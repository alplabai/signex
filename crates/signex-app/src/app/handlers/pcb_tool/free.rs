//! The Pad, Arc and Dimension tools (#2373), each placing as one undo step:
//! - Pad: each click places a free pad on the net under it, a surface pad
//!   on the active top or bottom copper, else through-hole;
//! - Arc: on the active layer, by centre, by edge or at any angle
//!   (`cycle_arc_mode`); a copper arc takes the net under its start;
//! - Dimension: two clicks for the points it measures, a third for where
//!   its line stands, aligned, across or up by its kind; a radial one
//!   (#2507), a diameter or a centre mark (#2906) is one click on the arc
//!   or circle it measures (`free_dimension_circle`); angular, baseline,
//!   datum and leader take their own clicks (`free_dimension_angular`,
//!   `free_dimension_listed`).
//!
//! What each places follows the values set in Properties (#2393,
//! `BoardToolDefaults`).

use std::path::Path;

use signex_engine::pcb::BoardItem;
use signex_engine::pcb::draw::{self, ArcMode};
use signex_i18n::{MessageId, ids, t};
use signex_types::object_id::IdSource;
use signex_types::pcb::{BoardText, Pad, PadNet, PcbBoard, Point};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::pcb_layer::PcbLayer;
use uuid::Uuid;

use super::outline_preview::open_outline;
use super::{BoardToolDefaults, BoardToolSession};
use crate::app::Signex;
use crate::app::pcb_tools::BoardPlaceTool;

/// The id of a dimension only previewed, never placed: nil.
pub(super) struct PreviewId;

impl IdSource for PreviewId {
    fn next_id(&mut self) -> Uuid {
        Uuid::nil()
    }
}

/// The sentence of the Arc hint that says how `mode` draws.
pub(crate) fn arc_mode_hint(mode: ArcMode) -> MessageId {
    match mode {
        ArcMode::Centre => ids::PCB_ARC_MODE_CENTRE,
        ArcMode::Edge => ids::PCB_ARC_MODE_EDGE,
        ArcMode::AnyAngle => ids::PCB_ARC_MODE_ANY,
    }
}

impl BoardToolDefaults {
    /// The free pad the Pad tool places at `at` on `board` with `layer`
    /// active: a surface pad on the top or bottom copper, else through-hole
    /// (Caner 2026-11-21).
    pub fn pad(&self, board: &PcbBoard, id: Uuid, at: Point, layer: PcbLayer) -> Pad {
        let number = self.pad_designator.clone().unwrap_or_else(|| "1".into());
        let mut pad = draw::new_free_pad_on(board, id, at, number, layer);
        if let Some(shape) = self.pad_shape {
            pad.shape = shape;
        }
        pad.size.x = self.pad_size_x_mm.unwrap_or(pad.size.x);
        pad.size.y = self.pad_size_y_mm.unwrap_or(pad.size.y);
        pad.rotation = self.pad_rotation.unwrap_or(pad.rotation);
        if let (Some(hole), Some(drill)) = (self.pad_hole_mm, pad.drill.as_mut()) {
            drill.diameter = hole;
        }
        match self.pad_net {
            Some(0) => pad.net = None,
            Some(number) => {
                let name = board
                    .nets
                    .iter()
                    .find(|n| n.number == number)
                    .map(|n| n.name.clone())
                    .unwrap_or_default();
                pad.net = Some(PadNet { number, name });
            }
            None => {}
        }
        pad
    }

    /// The arc through `points` the Arc tool places on `layer`.
    pub fn arc(
        &self,
        board: &PcbBoard,
        id: Uuid,
        points: (Point, Point, Point),
        layer: PcbLayer,
    ) -> Option<TrackArc> {
        let width = self
            .arc_width_mm
            .unwrap_or_else(|| draw::default_track_width(board));
        let mut arc = draw::new_arc(board, id, points, layer, width)?;
        if let Some(net) = self.arc_net.filter(|_| layer.is_copper()) {
            arc.net = net;
        }
        arc.end_cap = self.arc_end_cap;
        Some(arc)
    }

    /// The string the String tool places at `at` on `layer`; `None` on a
    /// layer that takes no text. `fallback` is the catalog's new-string text.
    pub fn text(
        &self,
        id: Uuid,
        at: Point,
        layer: PcbLayer,
        fallback: String,
    ) -> Option<BoardText> {
        let words = self.text.clone().unwrap_or(fallback);
        let mut text = draw::new_text(id, at, layer, words)?;
        text.font_size = self.text_height_mm.unwrap_or(text.font_size);
        text.rotation = self.text_rotation.unwrap_or(text.rotation);
        Some(text)
    }

    /// The dimension of `kind` the Dimension tool places from `start` to
    /// `end`, its line through `through` (#2507; `None` for a kind on a
    /// circle, see [`Self::circle_dimension`], and an angular one): the PCB
    /// defaults of Preferences (#2868), then the values set in the tool's
    /// form.
    pub fn dimension(
        &self,
        kind: DimensionKind,
        base: &DimensionDefaults,
        id: Uuid,
        points: (Point, Point, Point),
        layer: PcbLayer,
    ) -> Option<BoardDimension> {
        let dimension = draw::new_kind_dimension(kind, id, points, layer)?;
        Some(self.styled_dimension(base, dimension))
    }

    /// The dimension of `kind` (radial, #2507; diameter or centre mark,
    /// #2906) its tool places on the arc or circle of `board` nearest `at`,
    /// styled as [`Self::dimension`] styles one; `None` for another kind or
    /// with no arc or circle there.
    pub fn circle_dimension(
        &self,
        kind: DimensionKind,
        board: &PcbBoard,
        base: &DimensionDefaults,
        ids: &mut dyn IdSource,
        at: Point,
        layer: PcbLayer,
    ) -> Option<BoardDimension> {
        let dimension = draw::new_circle_dimension(kind, board, ids.next_id(), at, layer)?;
        Some(self.styled_dimension(base, dimension))
    }

    /// `dimension` with the PCB defaults of `base`, then the values set in
    /// the tool's form.
    pub(super) fn styled_dimension(
        &self,
        base: &DimensionDefaults,
        dimension: BoardDimension,
    ) -> BoardDimension {
        let mut dimension = dimension.with_defaults(base);
        dimension.line_width = self.dimension_line_width_mm.unwrap_or(dimension.line_width);
        dimension.text_height = self
            .dimension_text_height_mm
            .unwrap_or(dimension.text_height);
        dimension.precision = self.dimension_precision.unwrap_or(dimension.precision);
        if let Some(style) = &self.dimension_style {
            dimension.style = style.clone();
        }
        dimension.text_at = self
            .dimension_text_at
            .unwrap_or_else(|| dimension.above_text_at());
        dimension
    }
}

impl Signex {
    /// The layer the board in view has active.
    pub(super) fn active_board_layer(&self) -> Option<PcbLayer> {
        active_board_layer(self)
    }

    /// A Pad click at `at`: place a free pad there.
    pub(super) fn pad_clicked(&mut self, at: Point) {
        pad_clicked(self, at)
    }

    /// An Arc click at `at`: one more point of the arc, or its last, which
    /// places it.
    pub(super) fn arc_clicked(&mut self, at: Point) {
        arc_clicked(self, at)
    }

    /// A click of the Dimension tool of `kind` at `at`: a measured point, or
    /// where the line stands, which places it; for a kind on a circle
    /// (#2507, #2906), the arc or circle it measures, which places it; the
    /// other #2906 kinds take their own clicks.
    pub(super) fn dimension_clicked(&mut self, kind: DimensionKind, at: Point) {
        dimension_clicked(self, kind, at)
    }

    /// Place `dimension` as one undo step named for its kind's tool.
    pub(super) fn place_dimension(&mut self, kind: DimensionKind, dimension: BoardDimension) {
        place_dimension(self, kind, dimension)
    }

    /// The clicks of the shape with `at` added once it has `needed` of
    /// them, which starts the next shape; `None` while it needs more, after
    /// keeping `at` (a click on the last point adds nothing).
    fn next_clicks(&mut self, at: Point, needed: usize) -> Option<Vec<Point>> {
        next_clicks(self, at, needed)
    }

    /// What the next click of the Pad, Arc or Dimension tool adds, drawn
    /// into `preview`.
    pub(super) fn free_preview(
        &self,
        session: &BoardToolSession,
        board: &PcbBoard,
        cursor: Point,
        preview: &mut PcbBoard,
    ) {
        free_preview(self, session, board, cursor, preview)
    }

    /// The dimension of `kind` the next click of its tool places, `clicks`
    /// the points placed so far and the pointer last: on the arc or circle
    /// under the pointer for a kind on a circle (#2507, #2906); the other
    /// #2906 kinds as their own modules preview them; else, before the
    /// second point, nothing, and before the third, the line lies on the
    /// measured one.
    fn dimension_preview(
        &self,
        kind: DimensionKind,
        base: &DimensionDefaults,
        board: &PcbBoard,
        clicks: &[Point],
        layer: PcbLayer,
    ) -> Option<BoardDimension> {
        dimension_preview(self, kind, base, board, clicks, layer)
    }

    /// `cycle_arc_mode`: the next arc is drawn the next way; Messages says
    /// how.
    pub(crate) fn step_arc_mode(&mut self) {
        step_arc_mode(self)
    }

    /// The pad the Pad tool places next, at the pointer, for its form.
    pub(crate) fn next_board_pad(&self, board: &PcbBoard) -> Pad {
        next_board_pad(self, board)
    }

    /// The arc the Arc tool places next, for its form: the arc being drawn
    /// when the pointer completes one, else a stand-in quarter circle at
    /// the pointer with the tool's values.
    pub(crate) fn next_board_arc(&self, board: &PcbBoard) -> Option<TrackArc> {
        next_board_arc(self, board)
    }

    /// The string the String tool places next, for its form; on a layer
    /// that takes no text, as it would read on the top overlay.
    pub(crate) fn next_board_text(&self) -> Option<BoardText> {
        next_board_text(self)
    }

    /// The dimension the Dimension tool places next, for its form: a
    /// stand-in of the armed kind 10 mm long at the pointer with the tool's
    /// values; for a kind on a circle (radial #2507, diameter and centre
    /// mark #2906) the one on the arc or circle under the pointer when
    /// there is one.
    pub(crate) fn next_board_dimension(&self) -> Option<BoardDimension> {
        next_board_dimension(self)
    }

    /// What a new dimension on the board at `board` starts from (#2868,
    /// Caner 2026-11-24): its project's dimension defaults; Preferences ▸
    /// PCB Defaults for a project that stores none or a board in no project.
    pub(crate) fn dimension_defaults_for(&self, board: &Path) -> DimensionDefaults {
        dimension_defaults_for(self, board)
    }

    /// [`Self::dimension_defaults_for`] the board the Dimension tool is
    /// armed on, else the board in view.
    pub(super) fn tool_dimension_defaults(&self) -> DimensionDefaults {
        tool_dimension_defaults(self)
    }
}

fn active_board_layer(app: &Signex) -> Option<PcbLayer> {
    let path = app.active_tab_path()?;
    Some(app.pcb_layer_view(&path).active())
}

fn pad_clicked(app: &mut Signex, at: Point) {
    let (Some(board), Some(layer)) = (app.active_pcb(), app.active_board_layer()) else {
        return;
    };
    let pad = app
        .interaction_state
        .pcb_tool_defaults
        .pad(board, Uuid::now_v7(), at, layer);
    let name = t!(app.ui_state.i18n, ids::PCB_TOOL_PAD).into_string();
    app.run_placement(&name, Ok(vec![draw::place_item(BoardItem::FreePad(pad))]));
}

fn arc_clicked(app: &mut Signex, at: Point) {
    let mode = app.interaction_state.pcb_tool_defaults.arc_mode;
    let Some(clicks) = app.next_clicks(at, mode.clicks()) else {
        return;
    };
    let (Some(board), Some(layer)) = (app.active_pcb(), app.active_board_layer()) else {
        return;
    };
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let arc = draw::arc_points(mode, &clicks)
        .and_then(|points| defaults.arc(board, Uuid::now_v7(), points, layer));
    match arc {
        Some(arc) => {
            let name = t!(app.ui_state.i18n, ids::PCB_TOOL_ARC).into_string();
            app.run_placement(&name, Ok(vec![draw::place_item(BoardItem::Arc(arc))]));
        }
        None => {
            let note = t!(app.ui_state.i18n, ids::PCB_TOOL_NO_ARC);
            crate::diagnostics::log_warning(note.into_string());
        }
    }
}

fn dimension_clicked(app: &mut Signex, kind: DimensionKind, at: Point) {
    match kind {
        DimensionKind::Radial | DimensionKind::Diameter | DimensionKind::CenterMark => {
            app.circle_dimension_clicked(kind, at);
            return;
        }
        DimensionKind::Angular => {
            app.angular_dimension_clicked(at);
            return;
        }
        DimensionKind::Baseline | DimensionKind::Datum | DimensionKind::Leader => {
            app.listed_dimension_clicked(at);
            return;
        }
        DimensionKind::Aligned | DimensionKind::Horizontal | DimensionKind::Vertical => {}
    }
    let Some(clicks) = app.next_clicks(at, 3) else {
        return;
    };
    let Some(layer) = app.active_board_layer() else {
        return;
    };
    let base = app.tool_dimension_defaults();
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let points = (clicks[0], clicks[1], clicks[2]);
    match defaults.dimension(kind, &base, Uuid::now_v7(), points, layer) {
        Some(dimension) => app.place_dimension(kind, dimension),
        None => {
            let note = t!(app.ui_state.i18n, ids::PCB_TOOL_NO_DIMENSION);
            crate::diagnostics::log_warning(note.into_string());
        }
    }
}

fn place_dimension(app: &mut Signex, kind: DimensionKind, dimension: BoardDimension) {
    let tool = BoardPlaceTool::Dimension(kind);
    let name = t!(app.ui_state.i18n, tool.name()).into_string();
    let command = draw::place_item(BoardItem::Dimension(dimension));
    app.run_placement(&name, Ok(vec![command]));
}

fn next_clicks(app: &mut Signex, at: Point, needed: usize) -> Option<Vec<Point>> {
    let session = app.own_board_tool_mut()?;
    if session.points.len() + 1 < needed {
        if session.points.last() != Some(&at) {
            session.points.push(at);
        }
        return None;
    }
    let mut clicks = std::mem::take(&mut session.points);
    clicks.push(at);
    Some(clicks)
}

fn free_preview(
    app: &Signex,
    session: &BoardToolSession,
    board: &PcbBoard,
    cursor: Point,
    preview: &mut PcbBoard,
) {
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let Some(layer) = app.active_board_layer() else {
        return;
    };
    let clicks: Vec<Point> = session.points.iter().copied().chain([cursor]).collect();
    match session.tool {
        BoardPlaceTool::Pad => {
            preview
                .free
                .pads
                .push(defaults.pad(board, Uuid::nil(), cursor, layer));
        }
        BoardPlaceTool::Arc => {
            let arc = draw::arc_points(defaults.arc_mode, &clicks)
                .and_then(|points| defaults.arc(board, Uuid::nil(), points, layer));
            match arc {
                Some(arc) => preview.free.arcs.push(arc),
                // Before the arc is made, a line from its first click.
                None if clicks.len() > 1 => {
                    preview.segments.extend(open_outline(&clicks, layer));
                }
                None => {}
            }
        }
        BoardPlaceTool::Dimension(kind) => {
            let base = app.dimension_defaults_for(&session.path);
            let next = app.dimension_preview(kind, &base, board, &clicks, layer);
            preview.free.dimensions.extend(next);
        }
        _ => {}
    }
}

fn dimension_preview(
    app: &Signex,
    kind: DimensionKind,
    base: &DimensionDefaults,
    board: &PcbBoard,
    clicks: &[Point],
    layer: PcbLayer,
) -> Option<BoardDimension> {
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let cursor = *clicks.last()?;
    match kind {
        DimensionKind::Radial | DimensionKind::Diameter | DimensionKind::CenterMark => {
            defaults.circle_dimension(kind, board, base, &mut PreviewId, cursor, layer)
        }
        DimensionKind::Angular => defaults.angular_preview(board, base, clicks, layer),
        DimensionKind::Baseline | DimensionKind::Datum | DimensionKind::Leader => {
            defaults.listed_dimension(kind, base, &mut PreviewId, clicks, layer)
        }
        DimensionKind::Aligned | DimensionKind::Horizontal | DimensionKind::Vertical => {
            let through = clicks.get(2).copied().unwrap_or(clicks[0]);
            let points = (clicks[0], *clicks.get(1)?, through);
            defaults.dimension(kind, base, Uuid::nil(), points, layer)
        }
    }
}

fn step_arc_mode(app: &mut Signex) {
    let defaults = &mut app.interaction_state.pcb_tool_defaults;
    defaults.arc_mode = defaults.arc_mode.next();
    let mode = defaults.arc_mode;
    let how = t!(app.ui_state.i18n, arc_mode_hint(mode)).into_string();
    let line = t!(app.ui_state.i18n, ids::PCB_TOOL_HINT_ARC, "mode" => how);
    crate::diagnostics::log_info(line.into_string());
    // The clicks of an arc begun another way do not carry over.
    if let Some(session) = app
        .own_board_tool_mut()
        .filter(|s| s.tool == BoardPlaceTool::Arc)
    {
        session.points.clear();
    }
    app.refresh_pcb_highlight();
}

fn next_board_pad(app: &Signex, board: &PcbBoard) -> Pad {
    let at = app.board_tool_cursor();
    let layer = app
        .active_board_layer()
        .unwrap_or(PcbLayer::Copper(app.pcb_active_layer()));
    app.interaction_state
        .pcb_tool_defaults
        .pad(board, Uuid::nil(), at, layer)
}

fn next_board_arc(app: &Signex, board: &PcbBoard) -> Option<TrackArc> {
    let at = app.board_tool_cursor();
    let layer = app.active_board_layer()?;
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let drawn = app.own_board_tool().and_then(|s| {
        let clicks: Vec<Point> = s.points.iter().copied().chain([at]).collect();
        match (s.tool, clicks.as_slice()) {
            // The Graphics Arc on copper (#2869): centre, start, end.
            (BoardPlaceTool::GraphicArc, &[centre, start, end]) => {
                draw::arc_points_about(centre, start, end)
            }
            (BoardPlaceTool::GraphicArc, _) => None,
            _ => draw::arc_points(defaults.arc_mode, &clicks),
        }
    });
    let stand_in = draw::arc_points(ArcMode::Edge, &[at, Point::new(at.x + 1.0, at.y)]);
    defaults.arc(board, Uuid::nil(), drawn.or(stand_in)?, layer)
}

fn next_board_text(app: &Signex) -> Option<BoardText> {
    let at = app.board_tool_cursor();
    let layer = app
        .active_board_layer()
        .filter(|l| l.takes_text())
        .unwrap_or(PcbLayer::Technical(
            signex_types::pcb_layer::TechnicalLayer::SilkscreenTop,
        ));
    let fallback = t!(app.ui_state.i18n, ids::PCB_TOOL_STRING_TEXT).into_string();
    let defaults = &app.interaction_state.pcb_tool_defaults;
    defaults.text(Uuid::nil(), at, layer, fallback)
}

fn next_board_dimension(app: &Signex) -> Option<BoardDimension> {
    let at = app.board_tool_cursor();
    let layer = app.active_board_layer()?;
    let kind = app
        .own_board_tool()
        .and_then(|session| session.tool.dimension_kind())
        .unwrap_or_default();
    let base = app.tool_dimension_defaults();
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let on_circle = kind
        .measures_circle()
        .then(|| app.active_pcb())
        .flatten()
        .and_then(|board| defaults.circle_dimension(kind, board, &base, &mut PreviewId, at, layer));
    if on_circle.is_some() {
        return on_circle;
    }
    let end = Point::new(at.x + 10.0, at.y);
    let aligned = DimensionKind::Aligned;
    let mut stand_in = defaults.dimension(aligned, &base, Uuid::nil(), (at, end, at), layer)?;
    stand_in.set_kind(kind);
    Some(stand_in)
}

fn dimension_defaults_for(app: &Signex, board: &Path) -> DimensionDefaults {
    let own = app
        .owning_project(board)
        .and_then(|project| project.data.project_defaults.dimension.as_ref());
    app.document_state
        .settings
        .effective_pcb_dimension_defaults(own)
}

fn tool_dimension_defaults(app: &Signex) -> DimensionDefaults {
    let board = app
        .own_board_tool()
        .map(|session| session.path.clone())
        .or_else(|| app.active_tab_path());
    match board {
        Some(board) => app.dimension_defaults_for(&board),
        None => app.document_state.settings.pcb_dimension_defaults.clone(),
    }
}
