//! The values a board placement tool places with (#2393), shown in
//! Properties while the tool is armed. A value nobody set follows the board:
//! its via size, track width and clearance (`PcbSetup`), the net of the
//! copper under the point, the active layer. Values set in the panel stay the tool's for
//! the session.
//!
//! Tab (`placement_properties`) pauses placing and focuses the panel; Enter
//! in a field or Tab again goes on placing with the values; Esc puts back
//! the values the pause began with.

use iced::Task;
use iced::widget::operation;
use signex_engine::pcb::draw::{self, ArcMode, TrackStyle};
use signex_engine::pcb::primitive_edit::{
    PrimitiveEditRefusal, ZoneEdit, apply_zone_edit, zone_layer_allowed,
};
use signex_i18n::{MessageId, ids, t};
use signex_types::format::{mm_as_stored_nm, pcb_layer_token};
use signex_types::pcb::{PadShape, PcbBoard, Point, Segment, Via, Zone};
use signex_types::pcb_dimension_style::DimensionStyle;
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::zone_keepout::KEEPOUT_FILL;
use signex_types::zone_pour_shape::{PourCorners, PourFillMode};
use uuid::Uuid;

use crate::app::handlers::pcb_primitive::{PrimitiveEdit, zone_edit};
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::{Message, PcbViewMsg, Signex};
use crate::ignore::IgnoreResult;
use crate::panels::pcb_primitive_properties::{
    PLACEMENT_INPUT_ID, PrimitiveField as F, PrimitiveTarget,
};

/// The values the placement tools place with; `None` follows the board (or
/// the tool's own default).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoardToolDefaults {
    pub via_diameter_mm: Option<f64>,
    pub via_hole_mm: Option<f64>,
    /// 0 is no net.
    pub via_net: Option<u32>,
    pub track_width_mm: Option<f64>,
    /// 0 is no net.
    pub track_net: Option<u32>,
    /// How the tracks, arcs and lines the tools place end (#3332); Round
    /// until set in the form.
    pub track_end_cap: EndCap,
    pub arc_end_cap: EndCap,
    pub line_end_cap: EndCap,
    /// The net of a Fill, Solid Region or Polygon Pour; 0 is no net.
    pub area_net: Option<u32>,
    /// A pour's clearance; 0 follows the board's.
    pub pour_clearance_mm: Option<f64>,
    /// A pour's own board-edge clearance (#4380); `None` follows the
    /// board's edge rule.
    pub pour_edge_clearance_mm: Option<f64>,
    pub pour_min_thickness_mm: Option<f64>,
    /// How the Arc tool's clicks make an arc (#2373).
    pub arc_mode: ArcMode,
    pub arc_width_mm: Option<f64>,
    /// A copper arc's net; 0 is no net.
    pub arc_net: Option<u32>,
    /// A free pad's designator, shape, size, hole, turn and net (#2373).
    pub pad_designator: Option<String>,
    pub pad_shape: Option<PadShape>,
    pub pad_size_x_mm: Option<f64>,
    pub pad_size_y_mm: Option<f64>,
    pub pad_hole_mm: Option<f64>,
    pub pad_rotation: Option<f64>,
    /// 0 is no net.
    pub pad_net: Option<u32>,
    /// A string's text, height and turn (#2373).
    pub text: Option<String>,
    pub text_height_mm: Option<f64>,
    pub text_rotation: Option<f64>,
    /// A dimension's line width, text height and decimals (#2373).
    pub dimension_line_width_mm: Option<f64>,
    pub dimension_text_height_mm: Option<f64>,
    pub dimension_precision: Option<u8>,
    /// A dimension's arrows, text, extension lines and number format, and
    /// its Manual text point (#2868); `None` follows Preferences.
    pub dimension_style: Option<DimensionStyle>,
    pub dimension_text_at: Option<Point>,
    /// A pour's priority and island rules (#2216).
    pub pour_priority: Option<f64>,
    pub pour_min_island_mm2: Option<f64>,
    /// A pour's neck width (#4371).
    pub pour_neck_width_mm: Option<f64>,
    pub pour_remove_dead_islands: Option<bool>,
    /// A pour's corners and size (#2578), fill mode and hatch (#2579).
    pub pour_corners: Option<PourCorners>,
    pub pour_corner_size_mm: Option<f64>,
    pub pour_fill: Option<PourFillMode>,
    pub pour_hatch_width_mm: Option<f64>,
    pub pour_hatch_gap_mm: Option<f64>,
    /// A pour's thermal relief switch, spoke width and air gap (#2580).
    pub pour_thermal_relief: Option<bool>,
    pub pour_thermal_width_mm: Option<f64>,
    pub pour_thermal_gap_mm: Option<f64>,
    /// The line width of a drawing the Graphics tools place (#2424).
    pub graphic_width_mm: Option<f64>,
    /// A text frame's text; `None` reads the catalog's new-frame text.
    pub frame_text: Option<String>,
    pub frame_text_height_mm: Option<f64>,
}

impl BoardToolDefaults {
    /// `zone`, just made by an area tool, with the values set for the area
    /// tools. A value an area does not have (a keepout's net) leaves it.
    pub fn area(&self, board: &PcbBoard, mut zone: Zone) -> Zone {
        let edits = [
            self.area_net.map(ZoneEdit::Net),
            self.pour_clearance_mm.map(ZoneEdit::Clearance),
            self.pour_edge_clearance_mm
                .map(|mm| ZoneEdit::EdgeClearance(Some(mm))),
            self.pour_min_thickness_mm.map(ZoneEdit::MinThickness),
            self.pour_priority.map(ZoneEdit::Priority),
            self.pour_min_island_mm2.map(ZoneEdit::MinIslandArea),
            self.pour_neck_width_mm.map(ZoneEdit::NeckWidth),
            self.pour_remove_dead_islands
                .map(ZoneEdit::RemoveDeadIslands),
            self.pour_corners.map(ZoneEdit::Corners),
            self.pour_corner_size_mm.map(ZoneEdit::CornerSize),
            self.pour_fill.map(ZoneEdit::FillMode),
            self.pour_hatch_width_mm.map(ZoneEdit::HatchWidth),
            self.pour_hatch_gap_mm.map(ZoneEdit::HatchGap),
            // The switch first: switching on seeds the width and gap.
            self.pour_thermal_relief.map(ZoneEdit::ThermalRelief),
            self.pour_thermal_width_mm.map(ZoneEdit::ThermalSpokeWidth),
            self.pour_thermal_gap_mm.map(ZoneEdit::ThermalAirGap),
        ];
        for edit in edits.into_iter().flatten() {
            // Each value was checked by `apply_zone_edit` when it was set,
            // so none is refused here.
            apply_zone_edit(board, &mut zone, edit)
                .ignore("each value was checked when it was set");
        }
        zone
    }

    /// The via the Via tool places at `at` on `board`.
    pub fn via(&self, board: &PcbBoard, id: Uuid, at: Point) -> Via {
        let mut via = draw::new_via(board, id, at);
        if let Some(diameter) = self.via_diameter_mm {
            via.diameter = diameter;
        }
        via.drill = self.via_hole_mm.unwrap_or(via.drill).min(via.diameter);
        if let Some(net) = self.via_net {
            via.net = net;
        }
        via
    }

    /// The style of a track run starting at `at` on `layer`.
    pub fn track_style(&self, board: &PcbBoard, at: Point, layer: CopperLayer) -> TrackStyle {
        let mut style = TrackStyle::starting_at(board, at, layer);
        if let Some(width) = self.track_width_mm {
            style.width_mm = width;
        }
        if let Some(net) = self.track_net {
            style.net = net;
        }
        style.end_cap = self.track_end_cap;
        style
    }
}

/// A pause for editing: the values and active layer it began with, which
/// Esc puts back. The sheet and footprint twin is
/// `state::SheetPlacementPause`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacementPause {
    pub defaults: BoardToolDefaults,
    pub active_layer: PcbLayer,
    /// The width and net of the run being drawn, which a width or net
    /// edit while paused changes too.
    pub route: Option<TrackStyle>,
    /// The routing page's overrides for the route (#3497).
    pub route_overrides: super::RouteOverrides,
}

/// Whether Properties shows a form for `tool` while it is armed: every tool
/// that can be armed on a board but Differential Pair Routing and
/// Multi-Route, whose width and gap come from the rules (#2389).
pub(crate) fn has_form(tool: BoardPlaceTool) -> bool {
    matches!(tool, BoardPlaceTool::Via)
        || is_one_track(tool)
        || is_area(tool)
        || is_free(tool)
        || tool.graphic_kind().is_some()
}

/// Whether `tool` draws one track run whose width and net the form sets.
fn is_one_track(tool: BoardPlaceTool) -> bool {
    matches!(
        tool,
        BoardPlaceTool::Track | BoardPlaceTool::InteractiveRouting | BoardPlaceTool::QuickRoute
    )
}

/// Whether `tool` places a free pad, arc, string or dimension (#2373),
/// whose values `free_form` sets.
pub(super) fn is_free(tool: BoardPlaceTool) -> bool {
    matches!(
        tool,
        BoardPlaceTool::Pad
            | BoardPlaceTool::Arc
            | BoardPlaceTool::TextString
            | BoardPlaceTool::Dimension(_)
    )
}

impl Signex {
    /// The via the tool armed on the board in view places next, at the
    /// pointer.
    pub(crate) fn next_board_via(&self, board: &PcbBoard) -> Via {
        next_board_via(self, board)
    }

    /// The track the tool armed on the board in view places next, as a
    /// point at the pointer: the run's style mid-run, else the tool's.
    pub(crate) fn next_board_track(&self, board: &PcbBoard) -> Segment {
        next_board_track(self, board)
    }

    pub(super) fn board_tool_cursor(&self) -> Point {
        board_tool_cursor(self)
    }

    /// A tool with a form was armed: Properties comes to the front on what
    /// the next click places, as on a sheet. The canvas keeps the keyboard,
    /// so a Properties window of its own is left where it is.
    pub(crate) fn raise_board_tool_form(&mut self) -> Task<Message> {
        raise_board_tool_form(self)
    }

    /// Tab while a tool is armed on the board in view: pause it for its
    /// values to be edited, or go on placing when paused. `None` when no
    /// tool with a form is armed there.
    pub(crate) fn toggle_board_tool_pause(&mut self) -> Option<Task<Message>> {
        toggle_board_tool_pause(self)
    }

    /// Go on placing with the values in the panel: text typed and not yet
    /// applied is applied first.
    pub(crate) fn resume_board_tool(&mut self) {
        resume_board_tool(self)
    }

    /// Esc while paused: the values and active layer the pause began with
    /// come back, and placing goes on. Whether a pause took the key.
    pub(super) fn revert_board_tool_pause(&mut self) -> bool {
        revert_board_tool_pause(self)
    }

    /// Whether the tool armed on the board in view is paused.
    pub(crate) fn is_board_tool_paused(&self) -> bool {
        is_board_tool_paused(self)
    }

    /// Whether a paused tool is armed on the board `window_id` shows: the
    /// Placement Paused banner is drawn over that canvas.
    pub(crate) fn board_tool_paused_in_window(&self, window_id: iced::window::Id) -> bool {
        board_tool_paused_in_window(self, window_id)
    }

    /// An edit in the panel of the object about to be placed: it sets the
    /// armed tool's value. A refused value changes nothing and says why.
    pub(crate) fn edit_board_tool_value(&mut self, edit: &PrimitiveEdit, what: MessageId) {
        edit_board_tool_value(self, edit, what)
    }

    /// An edit of the area an area tool places next, checked on that area
    /// the way an edit of a placed area is.
    fn edit_area_tool_value(&mut self, edit: &PrimitiveEdit, what: MessageId) {
        edit_area_tool_value(self, edit, what)
    }
}

fn next_board_via(app: &Signex, board: &PcbBoard) -> Via {
    let at = app.board_tool_cursor();
    app.interaction_state
        .pcb_tool_defaults
        .via(board, Uuid::nil(), at)
}

fn next_board_track(app: &Signex, board: &PcbBoard) -> Segment {
    let at = app.board_tool_cursor();
    let layer = app.pcb_active_layer();
    let style = app
        .own_board_tool()
        .and_then(|s| s.route)
        .unwrap_or_else(|| {
            app.interaction_state
                .pcb_tool_defaults
                .track_style(board, at, layer)
        });
    Segment {
        uuid: Uuid::nil(),
        start: at,
        end: at,
        width: style.width_mm,
        layer: pcb_layer_token(PcbLayer::Copper(layer)),
        net: style.net,
        unknown_columns: Default::default(),
        attributes: style.attributes(),
        locked: false,
    }
}

fn board_tool_cursor(app: &Signex) -> Point {
    app.own_board_tool()
        .and_then(|s| s.cursor)
        .unwrap_or(Point::new(0.0, 0.0))
}

fn raise_board_tool_form(app: &mut Signex) -> Task<Message> {
    let armed = app.own_board_tool().is_some_and(|s| has_form(s.tool));
    let kind = crate::panels::PanelKind::Properties;
    let docked = app.document_view.dock.locate(kind).is_some();
    if !armed || (!docked && app.is_panel_open(kind)) {
        return Task::none();
    }
    app.show_panel(kind)
}

fn toggle_board_tool_pause(app: &mut Signex) -> Option<Task<Message>> {
    let session = app.own_board_tool()?;
    if !has_form(session.tool) {
        return None;
    }
    if session.paused.is_some() {
        app.resume_board_tool();
        return Some(Task::none());
    }
    let pause = PlacementPause {
        defaults: app.interaction_state.pcb_tool_defaults.clone(),
        active_layer: app.pcb_layer_view(&session.path).active(),
        route: session.route,
        route_overrides: app.interaction_state.route_page.overrides,
    };
    if let Some(session) = app.own_board_tool_mut() {
        session.paused = Some(pause);
    }
    app.refresh_pcb_highlight();
    let show = app.show_panel(crate::panels::PanelKind::Properties);
    let input = PLACEMENT_INPUT_ID.clone();
    Some(Task::batch([
        show,
        operation::focus(input.clone()),
        operation::text_input::select_all(input),
    ]))
}

fn resume_board_tool(app: &mut Signex) {
    let Some(session) = app.own_board_tool() else {
        return;
    };
    let target = PrimitiveTarget::placement(session.path.clone());
    let panel = &mut app.interaction_state.pcb_primitive;
    if panel.draft_target.as_ref() == Some(&target) {
        panel.draft_target = None;
        let drafts = std::mem::take(&mut panel.drafts);
        for (field, text) in drafts {
            app.submit_primitive_text(&target, field, &text);
        }
    }
    // The routing page's typed values apply too (#3497).
    app.submit_route_page_drafts();
    if let Some(session) = app.own_board_tool_mut() {
        session.paused = None;
        forget_routed_leg(session);
    }
    app.refresh_pcb_highlight();
}

fn revert_board_tool_pause(app: &mut Signex) -> bool {
    let Some(session) = app.own_board_tool_mut() else {
        return false;
    };
    let Some(pause) = session.paused.take() else {
        return false;
    };
    session.route = pause.route;
    forget_routed_leg(session);
    let window = session.window;
    let path = session.path.clone();
    app.interaction_state.pcb_tool_defaults = pause.defaults;
    app.interaction_state.pcb_primitive.drop_drafts_of(&path);
    let page = &mut app.interaction_state.route_page;
    page.overrides = pause.route_overrides;
    page.drafts.clear();
    if app.pcb_layer_view(&path).active() != pause.active_layer {
        app.apply_pcb_view_event(window, PcbViewMsg::ActiveLayerPicked(pause.active_layer));
    }
    app.refresh_pcb_highlight();
    true
}

fn is_board_tool_paused(app: &Signex) -> bool {
    app.own_board_tool().is_some_and(|s| s.paused.is_some())
}

fn board_tool_paused_in_window(app: &Signex, window_id: iced::window::Id) -> bool {
    let Some(session) = app.interaction_state.pcb_tool.as_ref() else {
        return false;
    };
    let window = (app.ui_state.main_window_id != Some(window_id)).then_some(window_id);
    let shown = app
        .document_state
        .tab_shown_in_window(window_id, &app.ui_state)
        .map(|tab| tab.path.as_path());
    session.paused.is_some() && session.is_for(shown, window)
}

fn edit_board_tool_value(app: &mut Signex, edit: &PrimitiveEdit, what: MessageId) {
    let Some(session) = app.own_board_tool() else {
        return;
    };
    let (tool, window) = (session.tool, session.window);
    // A Graphics Line or Arc on copper sets the Track or Arc values.
    let tool = app.placing_tool(tool);
    if tool.graphic_kind().is_some() {
        app.edit_graphic_tool_value(edit, what);
        return;
    }
    let layer = match edit {
        PrimitiveEdit::Layer(layer) => Some(PcbLayer::Copper(*layer)),
        PrimitiveEdit::AreaLayer(layer) => Some(*layer),
        _ => None,
    };
    if let Some(layer) = layer {
        // What the tool draws goes on the active layer.
        let area = app.active_pcb().and_then(|b| app.next_board_area(b));
        // A dimension takes any layer, copper included (Caner, 2026-11-21).
        let text_tool = tool == BoardPlaceTool::TextString;
        if area.is_some_and(|zone| !zone_layer_allowed(&zone, layer))
            || (text_tool && !layer.takes_text())
        {
            app.refuse_primitive_edit(what, PrimitiveEditRefusal::LayerNotAllowed.to_string());
            return;
        }
        app.apply_pcb_view_event(window, PcbViewMsg::ActiveLayerPicked(layer));
        app.refresh_pcb_highlight();
        return;
    }
    if is_area(tool) {
        app.edit_area_tool_value(edit, what);
        return;
    }
    if is_free(tool) {
        app.edit_free_tool_value(tool, edit, what);
        return;
    }
    let size = match (tool, edit) {
        (BoardPlaceTool::Via, PrimitiveEdit::Number(F::Diameter | F::HoleSize, v)) => Some(*v),
        (tool, PrimitiveEdit::Number(F::Width, v)) if is_one_track(tool) => Some(*v),
        _ => None,
    };
    if size.is_some_and(|v| v <= 0.0) {
        let why = t!(app.ui_state.i18n, ids::PCB_PRIM_NOT_POSITIVE).into_string();
        app.refuse_primitive_edit(what, why);
        return;
    }
    // A size the board file cannot store would make every Save fail (#3044).
    if size.is_some_and(|v| mm_as_stored_nm(v).is_none()) {
        let why = t!(app.ui_state.i18n, ids::PCB_PRIM_OUT_OF_RANGE).into_string();
        app.refuse_primitive_edit(what, why);
        return;
    }
    let defaults = &mut app.interaction_state.pcb_tool_defaults;
    match (tool, edit) {
        (BoardPlaceTool::Via, PrimitiveEdit::Number(F::Diameter, v)) => {
            defaults.via_diameter_mm = Some(*v);
        }
        (BoardPlaceTool::Via, PrimitiveEdit::Number(F::HoleSize, v)) => {
            defaults.via_hole_mm = Some(*v);
        }
        (BoardPlaceTool::Via, PrimitiveEdit::Net(net)) => defaults.via_net = Some(*net),
        (tool, PrimitiveEdit::Number(F::Width, v)) if is_one_track(tool) => {
            defaults.track_width_mm = Some(*v);
        }
        (tool, PrimitiveEdit::Net(net)) if is_one_track(tool) => {
            defaults.track_net = Some(*net);
        }
        (tool, PrimitiveEdit::EndCap(cap)) if is_one_track(tool) => {
            defaults.track_end_cap = *cap;
        }
        // The location of what is not placed yet is the pointer's.
        _ => return,
    }
    // A run being drawn goes on with the new width, net and ends.
    let (width, net) = (defaults.track_width_mm, defaults.track_net);
    let end_cap = defaults.track_end_cap;
    if let Some(route) = app.own_board_tool_mut().and_then(|s| s.route.as_mut()) {
        route.width_mm = width.unwrap_or(route.width_mm);
        route.net = net.unwrap_or(route.net);
        route.end_cap = end_cap;
    }
    app.refresh_pcb_highlight();
}

fn edit_area_tool_value(app: &mut Signex, edit: &PrimitiveEdit, what: MessageId) {
    let Some(zone_edit) = zone_edit(edit) else {
        return;
    };
    let Some(board) = app.active_pcb() else {
        return;
    };
    let Some(mut zone) = app.next_board_area(board) else {
        return;
    };
    if let Err(refusal) = apply_zone_edit(board, &mut zone, zone_edit) {
        app.refuse_primitive_edit(what, refusal.to_string());
        return;
    }
    let is_copper = zone.fill_type != KEEPOUT_FILL;
    let defaults = &mut app.interaction_state.pcb_tool_defaults;
    match zone_edit {
        ZoneEdit::Net(net) if is_copper => defaults.area_net = Some(net),
        ZoneEdit::Clearance(v) if zone.is_pour() => defaults.pour_clearance_mm = Some(v),
        ZoneEdit::EdgeClearance(v) if zone.is_pour() => defaults.pour_edge_clearance_mm = v,
        ZoneEdit::MinThickness(v) if zone.is_pour() => {
            defaults.pour_min_thickness_mm = Some(v);
        }
        ZoneEdit::Priority(v) if zone.is_pour() => defaults.pour_priority = Some(v),
        ZoneEdit::MinIslandArea(v) if zone.is_pour() => {
            defaults.pour_min_island_mm2 = Some(v);
        }
        ZoneEdit::NeckWidth(v) if zone.is_pour() => defaults.pour_neck_width_mm = Some(v),
        ZoneEdit::RemoveDeadIslands(on) if zone.is_pour() => {
            defaults.pour_remove_dead_islands = Some(on);
        }
        ZoneEdit::Corners(corners) if zone.is_pour() => {
            defaults.pour_corners = Some(corners);
        }
        ZoneEdit::CornerSize(v) if zone.is_pour() => defaults.pour_corner_size_mm = Some(v),
        ZoneEdit::FillMode(fill) if zone.is_pour() => defaults.pour_fill = Some(fill),
        ZoneEdit::HatchWidth(v) if zone.is_pour() => defaults.pour_hatch_width_mm = Some(v),
        ZoneEdit::HatchGap(v) if zone.is_pour() => defaults.pour_hatch_gap_mm = Some(v),
        ZoneEdit::ThermalRelief(on) if zone.is_pour() => {
            defaults.pour_thermal_relief = Some(on);
        }
        ZoneEdit::ThermalSpokeWidth(v) if zone.is_pour() => {
            defaults.pour_thermal_width_mm = Some(v);
        }
        ZoneEdit::ThermalAirGap(v) if zone.is_pour() => defaults.pour_thermal_gap_mm = Some(v),
        _ => return,
    }
    app.refresh_pcb_highlight();
}

/// Drop the leg routed for the pointer, so it is routed again with the
/// values the pause left: its key holds no width or net.
fn forget_routed_leg(session: &mut super::BoardToolSession) {
    if let Some(router) = session.router.as_mut() {
        router.preview = None;
    }
}

/// Whether `tool` draws an area.
pub(super) fn is_area(tool: BoardPlaceTool) -> bool {
    matches!(
        tool,
        BoardPlaceTool::Fill
            | BoardPlaceTool::SolidRegion
            | BoardPlaceTool::PolygonPour
            | BoardPlaceTool::Keepout
    )
}
