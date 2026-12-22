//! The board placement tools (#2373): a tool picked from Place, the PCB
//! Active Bar, a key or the palette is armed on the board in view of the
//! window it was picked in. The pointer's point lands on an object point or
//! the grid; each click (or finished shape) is one board undo step through
//! `run_placement`, built by `signex_engine::pcb::draw`. What the next click
//! adds follows the pointer, drawn by the board renderer in its layer's
//! colour and dimmed. Esc or a right-click ends the shape being drawn, and
//! then the tool; a tab switch leaves it behind. Properties shows what the
//! next click places, and Tab pauses placing to edit it (`form`, #2393).
//! The Graphics tools draw on every layer but the keep-outs (`graphic`,
//! #2424, #2883).

use std::path::PathBuf;

use signex_engine::pcb::{BoardCommand, BoardItem, draw};
use signex_i18n::{ids, t};
use signex_renderer::pcb::PcbSnapshot;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use iced::Task;

use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::{Message, Signex};
use crate::pcb_canvas::{carried_board, snap_point};

/// With Snap off, how near the run's last point (screen px) a click counts
/// as on it and ends the run.
const END_RUN_PX: f64 = 2.0;

mod area;
mod bus_order;
mod copper_start;
mod form;
mod free;
mod free_dimension_angular;
mod free_dimension_circle;
mod free_dimension_listed;
mod free_form;
mod graphic;
mod graphic_copper;
mod net_order;
mod outline_preview;
mod pour_cut;
mod quick;
mod route;
mod route_end;
mod route_gloss;
mod route_loops;
mod route_options;
mod route_order;
mod route_page;
mod route_rats;
mod router;
mod side_by_side;
mod string;

pub(crate) use form::has_form;
pub use form::{BoardToolDefaults, PlacementPause};
pub(crate) use free_form::precision_of;
pub(crate) use net_order::{NetConnection, NetOrder, NetRouted};
pub(crate) use route_options::RouteOptionsEdit;
pub(crate) use route_order::{
    RouteCheck, RouteLanded, RouteMade, RouteOrder, ViaLanded, ViaOrder, tool_refusal,
};
pub use route_page::{
    RouteField, RouteOverrides, RoutePageState, RouteSection, RouteToggle, RouteToggles,
    RoutingPrefs,
};
pub use router::RouterState;

#[cfg(test)]
mod area_form_tests;
#[cfg(test)]
mod area_operand_tests;
#[cfg(test)]
mod area_tests;
#[cfg(test)]
mod dimension_defaults_tests;
#[cfg(test)]
mod end_cap_tests;
#[cfg(test)]
mod form_tests;
#[cfg(test)]
mod frame_text_tests;
#[cfg(test)]
mod free_dimension_kinds_tests;
#[cfg(test)]
mod free_dimension_pads_tests;
#[cfg(test)]
mod free_tests;
#[cfg(test)]
mod graphic_copper_tests;
#[cfg(test)]
mod graphic_tests;
#[cfg(test)]
mod layer_tests;
#[cfg(test)]
mod loop_removal_tests;
#[cfg(test)]
mod net_focus_tests;
#[cfg(test)]
mod net_order_tests;
#[cfg(test)]
mod new_board_tests;
#[cfg(test)]
mod outline_preview_tests;
#[cfg(test)]
mod pause_tests;
#[cfg(test)]
mod pour_cut_tests;
#[cfg(test)]
mod pour_shape_tests;
#[cfg(test)]
mod pour_tests;
#[cfg(test)]
mod route_gloss_tests;
#[cfg(test)]
mod route_options_tests;
#[cfg(test)]
mod route_order_tests;
#[cfg(test)]
mod route_page_tests;
#[cfg(test)]
mod route_profile_tests;
#[cfg(test)]
mod route_rats_job_tests;
#[cfg(test)]
mod route_rats_tests;
#[cfg(test)]
mod route_tests;
#[cfg(test)]
mod router_tests;
#[cfg(test)]
mod side_by_side_tests;
#[cfg(test)]
mod string_tests;
#[cfg(test)]
mod tests;

/// A placement tool armed on one board in one window, and the shape it is
/// drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardToolSession {
    pub tool: BoardPlaceTool,
    /// The board the tool is armed on; another tab leaves it behind.
    pub path: PathBuf,
    /// The undocked window it was armed in (`None`: the main window).
    pub window: Option<iced::window::Id>,
    /// The points placed so far of the shape being drawn.
    pub points: Vec<Point>,
    /// Whether `points` were placed with a copper layer active: a Graphics
    /// Line or Arc drops them when the active layer flips between copper
    /// and not (#2869), as tracks and drawings are drawn differently.
    pub points_on_copper: bool,
    /// Where the next click lands; `None` until the pointer is over the
    /// board.
    pub cursor: Option<Point>,
    /// The layer, width and net of the track run being drawn.
    pub route: Option<draw::TrackStyle>,
    /// The route of a routing tool not yet on the board, and its rules.
    pub router: Option<RouterState>,
    /// Tab paused placing for the values to be edited in Properties (#2393);
    /// what Esc puts back.
    pub paused: Option<PlacementPause>,
    /// Why the last click added nothing, for the status bar; the next click
    /// clears it.
    pub note: Option<String>,
}

impl BoardToolSession {
    /// Whether the tool belongs to the board at `path` shown in `window`.
    pub fn is_for(&self, path: Option<&std::path::Path>, window: Option<iced::window::Id>) -> bool {
        path == Some(self.path.as_path()) && window == self.window
    }

    /// Whether a track run or a route is being drawn: Space and
    /// Shift+Space bend it.
    pub fn is_routing(&self) -> bool {
        matches!(
            self.tool,
            BoardPlaceTool::Track
                | BoardPlaceTool::InteractiveRouting
                | BoardPlaceTool::DiffPairRouting
                | BoardPlaceTool::QuickRoute
                | BoardPlaceTool::MultiRoute
        ) && !self.points.is_empty()
    }
}

impl Signex {
    /// Whether an undocked window other than `window` (`None`: main) shows a
    /// board.
    pub(crate) fn board_shown_in_another_window(&self, window: Option<iced::window::Id>) -> bool {
        board_shown_in_another_window(self, window)
    }

    /// Whether `window` (`None`: main) shows a board, read-only or not.
    pub(crate) fn window_shows_board(&self, window: Option<iced::window::Id>) -> bool {
        window_shows_board(self, window)
    }

    /// Arm `tool` on the board in view, ending a Move, paste or part on the
    /// cursor and a net pick. Nothing without a board in view, or for
    /// Component, which puts a picked part on the cursor instead (#2505).
    pub(crate) fn arm_board_tool(&mut self, tool: BoardPlaceTool) {
        arm_board_tool(self, tool)
    }

    /// What the Messages panel says when `tool` is armed; the Arc hint
    /// names how its clicks make an arc.
    fn board_tool_hint(&self, tool: BoardPlaceTool) -> String {
        board_tool_hint(self, tool)
    }

    /// The tool armed on the board this window shows.
    pub(crate) fn own_board_tool(&self) -> Option<&BoardToolSession> {
        own_board_tool(self)
    }

    fn own_board_tool_mut(&mut self) -> Option<&mut BoardToolSession> {
        own_board_tool_mut(self)
    }

    /// End the tool armed on the board this window shows.
    pub(crate) fn end_board_tool(&mut self) {
        end_board_tool(self)
    }

    /// End whatever tool is armed, on any board, for a Move, paste or part
    /// on the cursor: a route being drawn lands first, or is discarded with
    /// a Messages line when it no longer fits the board.
    pub(crate) fn release_board_tool(&mut self) {
        release_board_tool(self)
    }

    /// Esc or a right-click: undo the edits of a pause and go on placing,
    /// else drop the shape being drawn (a route lands on the board as one
    /// step, or stays drawn once when it no longer fits; a baseline, datum
    /// or leader dimension with enough clicks is placed, #2906), or end the
    /// tool when none is. Whether a tool took it.
    pub(crate) fn step_back_board_tool(&mut self) -> bool {
        step_back_board_tool(self)
    }

    /// Forget the shape or route being drawn; the tool stays armed.
    fn drop_board_shape(&mut self) {
        drop_board_shape(self)
    }

    /// The active layer of the board in view, when it is copper: where a
    /// track or a copper area is drawn.
    fn active_copper_layer(&self) -> Option<CopperLayer> {
        active_copper_layer(self)
    }

    /// [`Self::active_copper_layer`], or `None` after saying in the Messages
    /// panel that `tool` draws on copper only.
    fn tool_copper_layer(&self, tool: BoardPlaceTool) -> Option<CopperLayer> {
        tool_copper_layer(self, tool)
    }

    /// Say why a click added nothing: in the Messages panel, and in the
    /// status bar until the next click.
    pub(super) fn note_board_tool(&mut self, line: String) {
        note_board_tool(self, line)
    }

    /// What the status bar says while a tool is armed on the board this
    /// window shows: paused, why the leg on the pointer or the last click
    /// adds nothing, that the tool needs a copper layer, or how to use it.
    pub(crate) fn board_tool_status(&self) -> Option<String> {
        board_tool_status(self)
    }

    /// Whether a click at `at` is on the run's last point `anchor`, which
    /// ends the run. With Snap off a hand's click never repeats a point
    /// exactly, so [`END_RUN_PX`] of the screen counts as on it.
    fn clicks_run_end(&self, at: Point, anchor: Point) -> bool {
        clicks_run_end(self, at, anchor)
    }

    /// Where a tool click at `at` lands on the board in view. A running
    /// pair or multi-track route places its centre line, which runs between
    /// its tracks: an object point would put one member on that object, so
    /// only the grid, guides and axes hold it. A running single route with
    /// a net snaps to that net only; one with no net snaps to any pad and
    /// takes its net (Caner, 2026-11-21). Its first click still finds its
    /// net from whatever is there.
    fn board_tool_point(&self, board: &PcbBoard, at: Point) -> Point {
        board_tool_point(self, board, at)
    }

    /// The pointer moved over the board: what the next click adds follows,
    /// unless Tab paused the tool, which holds it where it was.
    pub(crate) fn board_tool_followed(&mut self, at: Point) {
        board_tool_followed(self, at)
    }

    /// [`Self::board_tool_click`] for a test: whether the click belonged to
    /// the tool.
    #[cfg(test)]
    pub(crate) fn board_tool_clicked(&mut self, at: Point) -> bool {
        self.board_tool_click(at).is_some()
    }

    /// A click on the board while a tool is armed: add what it places.
    /// `Some` when the click belonged to the tool, with what the step it ran
    /// left to do.
    pub(crate) fn board_tool_click(&mut self, at: Point) -> Option<Task<Message>> {
        board_tool_click(self, at)
    }

    /// What the canvas draws on the cursor for the tool armed on the board
    /// in view: the board holding only what the next click adds, and the
    /// routed net's ratsnest line from the route's end (`route_rats`).
    pub(crate) fn board_tool_ghost(&self) -> Option<PcbSnapshot> {
        board_tool_ghost(self)
    }

    /// The board holding only what the next click of the tool armed on the
    /// board in view adds; `None` without a cursor over the board.
    fn board_tool_preview(&self) -> Option<PcbBoard> {
        board_tool_preview(self)
    }
}

fn board_shown_in_another_window(app: &Signex, window: Option<iced::window::Id>) -> bool {
    app.ui_state
        .windows
        .keys()
        .any(|id| Some(*id) != window && app.undocked_pcb_path(*id).is_some())
}

fn window_shows_board(app: &Signex, window: Option<iced::window::Id>) -> bool {
    match window.filter(|id| app.ui_state.main_window_id != Some(*id)) {
        Some(id) => app.undocked_pcb_path(id).is_some(),
        None => app.has_active_pcb(),
    }
}

fn arm_board_tool(app: &mut Signex, tool: BoardPlaceTool) {
    let Some(path) = app.active_tab_path().filter(|_| app.has_active_pcb()) else {
        // Said, not silent (#3848): in the gate's words when no board
        // is open anywhere.
        let i18n = &app.ui_state.i18n;
        let acting = app.interaction_state.acting_window;
        let line = if app.board_shown_in_another_window(acting) {
            t!(i18n, ids::PCB_TOOL_BOARD_IN_OTHER_WINDOW).into_string()
        } else {
            t!(i18n, ids::COMMAND_NEEDS_PCB).into_string()
        };
        crate::diagnostics::log_warning(line);
        return;
    };
    if tool == BoardPlaceTool::Component {
        return;
    }
    app.end_pcb_carry();
    // A route drawn on any board, this one or another window's, lands
    // (or is discarded, said in Messages) before the tool is replaced.
    app.finish_board_route(true);
    // A route's overrides end with it (#3497).
    app.interaction_state.route_page.end_route();
    app.interaction_state.pcb_primitive.net_pick = None;
    // A guide armed by the board panel's Place would take the first
    // click ahead of the tool (#2396).
    app.interaction_state.pcb_guide_place = None;
    // A tool takes the clicks Measure would (#2403).
    app.interaction_state.pcb_query.measure = None;
    app.interaction_state.pcb_arrange_box = None;
    // A copper tool started on a non-copper layer draws on copper (#3981).
    let note = draws_on_copper(tool)
        .then(|| app.make_copper_active_for(tool))
        .flatten();
    app.interaction_state.pcb_tool = Some(BoardToolSession {
        tool,
        path,
        window: app.interaction_state.acting_window,
        points: Vec::new(),
        points_on_copper: false,
        cursor: None,
        route: None,
        router: None,
        paused: None,
        note,
    });
    crate::diagnostics::log_info(app.board_tool_hint(tool));
    app.sync_route_ratsnest();
    app.refresh_pcb_highlight();
}

fn board_tool_hint(app: &Signex, tool: BoardPlaceTool) -> String {
    let i18n = &app.ui_state.i18n;
    if tool == BoardPlaceTool::Arc {
        let mode = app.interaction_state.pcb_tool_defaults.arc_mode;
        let how = t!(i18n, free::arc_mode_hint(mode)).into_string();
        return t!(i18n, tool.texts().1, "mode" => how).into_string();
    }
    t!(i18n, tool.texts().1).into_string()
}

fn own_board_tool(app: &Signex) -> Option<&BoardToolSession> {
    let path = app.active_tab_path();
    let window = app.interaction_state.acting_window;
    app.interaction_state
        .pcb_tool
        .as_ref()
        .filter(|session| session.is_for(path.as_deref(), window))
}

fn own_board_tool_mut(app: &mut Signex) -> Option<&mut BoardToolSession> {
    let path = app.active_tab_path();
    let window = app.interaction_state.acting_window;
    app.interaction_state
        .pcb_tool
        .as_mut()
        .filter(|session| session.is_for(path.as_deref(), window))
}

fn end_board_tool(app: &mut Signex) {
    if app.own_board_tool().is_some() {
        app.release_board_tool();
        app.refresh_pcb_highlight();
    }
}

fn release_board_tool(app: &mut Signex) {
    app.finish_board_route(true);
    app.interaction_state.route_page.end_route();
    app.interaction_state.pcb_tool = None;
    app.sync_route_ratsnest();
}

fn step_back_board_tool(app: &mut Signex) -> bool {
    if app.revert_board_tool_pause() {
        return true;
    }
    let Some(session) = app.own_board_tool() else {
        return false;
    };
    if session.points.is_empty() {
        app.end_board_tool();
    } else if !app.finish_listed_dimension() {
        app.end_route_shape();
    }
    app.sync_route_ratsnest();
    true
}

fn drop_board_shape(app: &mut Signex) {
    if let Some(session) = app.own_board_tool_mut() {
        session.points.clear();
        session.route = None;
        session.router = None;
    }
    // The route ended: its overrides go with it (#3497).
    app.interaction_state.route_page.end_route();
    app.sync_route_ratsnest();
    app.refresh_pcb_highlight();
}

fn active_copper_layer(app: &Signex) -> Option<CopperLayer> {
    let path = app.active_tab_path()?;
    app.pcb_layer_view(&path).active().copper()
}

fn tool_copper_layer(app: &Signex, tool: BoardPlaceTool) -> Option<CopperLayer> {
    let layer = app.active_copper_layer();
    if layer.is_none() {
        let i18n = &app.ui_state.i18n;
        let name = t!(i18n, tool.name()).into_string();
        let note = t!(i18n, ids::PCB_TOOL_NEEDS_COPPER, "tool" => name.as_str());
        crate::diagnostics::log_warning(note.into_string());
    }
    layer
}

fn note_board_tool(app: &mut Signex, line: String) {
    crate::diagnostics::log_warning(&line);
    if let Some(session) = app.own_board_tool_mut() {
        session.note = Some(line);
    }
}

fn board_tool_status(app: &Signex) -> Option<String> {
    let session = app.own_board_tool()?;
    let i18n = &app.ui_state.i18n;
    let name = t!(i18n, session.tool.name()).into_string();
    if session.paused.is_some() {
        return Some(t!(i18n, ids::PCB_TOOL_PAUSED, "tool" => name).into_string());
    }
    if let Some(why) = app.router_preview_refusal() {
        return Some(why.to_string());
    }
    // Ahead of a note: a non-copper layer chosen while the tool runs is
    // refused, whatever the last click said (#3981).
    if draws_on_copper(session.tool) && app.active_copper_layer().is_none() {
        let note = t!(i18n, ids::PCB_TOOL_NEEDS_COPPER, "tool" => name.as_str());
        return Some(note.into_string());
    }
    if let Some(note) = &session.note {
        return Some(note.clone());
    }
    // Mid-route the corner rule is said instead (`corner_status`).
    (!session.is_routing()).then(|| app.board_tool_hint(session.tool))
}

fn clicks_run_end(app: &Signex, at: Point, anchor: Point) -> bool {
    if at == anchor {
        return true;
    }
    !app.ui_state.snap_enabled
        && (at.x - anchor.x).hypot(at.y - anchor.y) * app.pcb_snap_view().px_per_mm <= END_RUN_PX
}

fn board_tool_point(app: &Signex, board: &PcbBoard, at: Point) -> Point {
    let mut view = app.pcb_snap_view();
    if let Some(session) = app
        .own_board_tool()
        .filter(|session| !session.points.is_empty())
    {
        match session.tool {
            BoardPlaceTool::DiffPairRouting | BoardPlaceTool::MultiRoute => {
                view = view.without_objects();
            }
            BoardPlaceTool::Track
            | BoardPlaceTool::InteractiveRouting
            | BoardPlaceTool::QuickRoute => {
                view.net = session
                    .route
                    .as_ref()
                    .map(|style| style.net)
                    .filter(|net| *net != 0);
            }
            _ => {}
        }
    }
    snap_point(board, at, view)
}

fn board_tool_followed(app: &mut Signex, at: Point) {
    let Some(board) = app
        .own_board_tool()
        .filter(|s| s.paused.is_none())
        .and(app.active_pcb())
    else {
        return;
    };
    let at = app.board_tool_point(board, at);
    if let Some(session) = app.own_board_tool_mut()
        && session.cursor != Some(at)
    {
        session.cursor = Some(at);
        app.refresh_pcb_highlight();
    }
}

fn board_tool_click(app: &mut Signex, at: Point) -> Option<Task<Message>> {
    let tool = app.own_board_tool().map(|s| s.tool)?;
    if app.is_board_tool_paused() {
        // A paused tool places nothing; the net pick of its form still
        // takes the click.
        let takes = app.interaction_state.pcb_primitive.net_pick.is_none();
        return takes.then(Task::none);
    }
    if let Some(session) = app.own_board_tool_mut() {
        session.note = None;
    }
    let board = app.active_pcb()?;
    let at = app.board_tool_point(board, at);
    // What a step run through the operand handler left to do.
    let mut left = Task::none();
    match tool {
        BoardPlaceTool::Via => {
            let defaults = &app.interaction_state.pcb_tool_defaults;
            let via = defaults.via(board, Uuid::now_v7(), at);
            let command = BoardCommand::AddItems {
                items: vec![BoardItem::Via(via)],
            };
            app.run_placement("Via", Ok(vec![command]));
        }
        BoardPlaceTool::Track => app.route_clicked(at),
        BoardPlaceTool::InteractiveRouting => app.router_clicked(at),
        BoardPlaceTool::QuickRoute => app.quick_route_clicked(at),
        BoardPlaceTool::DiffPairRouting | BoardPlaceTool::MultiRoute => {
            app.bus_route_clicked(tool, at);
        }
        BoardPlaceTool::TextString => app.string_clicked(at),
        BoardPlaceTool::Pad => app.pad_clicked(at),
        BoardPlaceTool::Arc => app.arc_clicked(at),
        BoardPlaceTool::Dimension(kind) => app.dimension_clicked(kind, at),
        BoardPlaceTool::PourCutout => app.pour_cutout_clicked(at),
        BoardPlaceTool::SlicePour => app.slice_pour_clicked(at),
        BoardPlaceTool::Fill
        | BoardPlaceTool::SolidRegion
        | BoardPlaceTool::PolygonPour
        | BoardPlaceTool::Keepout => {
            app.area_clicked(tool, at);
        }
        BoardPlaceTool::Line
        | BoardPlaceTool::GraphicArc
        | BoardPlaceTool::FullCircle
        | BoardPlaceTool::Rectangle
        | BoardPlaceTool::TextFrame => app.graphic_clicked(tool, at),
        // #2457: the first click is a corner; the second places the room
        // and ends the tool, so Properties shows the new room.
        BoardPlaceTool::Room => {
            let first = app.own_board_tool().and_then(|s| s.points.first().copied());
            match first {
                None => {
                    if let Some(session) = app.own_board_tool_mut() {
                        session.points.push(at);
                    }
                }
                Some(first) => {
                    let (placed, task) = app.place_drawn_room(first, at);
                    if placed {
                        app.end_board_tool();
                        return Some(task);
                    }
                    left = task;
                }
            }
        }
        _ => return None,
    }
    if let Some(session) = app.own_board_tool_mut() {
        session.cursor = Some(at);
    }
    app.sync_route_ratsnest();
    app.refresh_pcb_highlight();
    Some(left)
}

fn board_tool_ghost(app: &Signex) -> Option<PcbSnapshot> {
    let session = app.own_board_tool()?;
    let preview = app.board_tool_preview()?;
    let line = app.route_ratsnest_line(session, &preview);
    let snapshot = app.pcb_ghost_snapshot_for(&session.path, &preview);
    Some(match line {
        Some(line) => snapshot.with_ratsnest(&[line], &Default::default()),
        None => snapshot,
    })
}

fn board_tool_preview(app: &Signex) -> Option<PcbBoard> {
    let session = app.own_board_tool()?;
    let board = app.document_state.pcb_board(&session.path)?;
    let cursor = session.cursor?;
    let mut preview = carried_board(board, &Default::default(), &[], Point::new(0.0, 0.0));
    match session.tool {
        BoardPlaceTool::Via => {
            let defaults = &app.interaction_state.pcb_tool_defaults;
            preview.vias.push(defaults.via(board, Uuid::nil(), cursor));
        }
        BoardPlaceTool::Track => app.route_preview(session, board, cursor, &mut preview),
        BoardPlaceTool::InteractiveRouting
        | BoardPlaceTool::QuickRoute
        | BoardPlaceTool::DiffPairRouting
        | BoardPlaceTool::MultiRoute => {
            app.router_preview(session, &mut preview);
        }
        BoardPlaceTool::TextString => app.string_preview(cursor, &mut preview),
        BoardPlaceTool::Pad | BoardPlaceTool::Arc | BoardPlaceTool::Dimension(_) => {
            app.free_preview(session, board, cursor, &mut preview);
        }
        BoardPlaceTool::PourCutout | BoardPlaceTool::SlicePour => {
            app.pour_cut_preview(session, cursor, &mut preview);
        }
        BoardPlaceTool::Fill
        | BoardPlaceTool::SolidRegion
        | BoardPlaceTool::PolygonPour
        | BoardPlaceTool::Keepout => {
            app.area_preview(session, board, cursor, &mut preview);
        }
        BoardPlaceTool::Line
        | BoardPlaceTool::GraphicArc
        | BoardPlaceTool::FullCircle
        | BoardPlaceTool::Rectangle
        | BoardPlaceTool::TextFrame => app.graphic_preview(session, cursor, &mut preview),
        _ => return None,
    }
    Some(preview)
}

/// Whether `tool` draws on the active copper layer only.
fn draws_on_copper(tool: BoardPlaceTool) -> bool {
    matches!(
        tool,
        BoardPlaceTool::Track
            | BoardPlaceTool::InteractiveRouting
            | BoardPlaceTool::DiffPairRouting
            | BoardPlaceTool::QuickRoute
            | BoardPlaceTool::MultiRoute
            | BoardPlaceTool::Fill
            | BoardPlaceTool::SolidRegion
            | BoardPlaceTool::PolygonPour
            | BoardPlaceTool::PourCutout
            | BoardPlaceTool::SlicePour
    )
}
