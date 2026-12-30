//! Differential Pair Routing and Multi-Route (#2389): several nets routed
//! side by side on the active copper layer. The first click picks the nets
//! (the pair of the net under it; the nets of the selected copper) and
//! starts each at its copper nearest the click; each later click routes
//! the centre line around other nets (`signex_engine::pcb::route::
//! route_bus_leg`) and redraws every member at its offset. A pair keeps
//! its net class's coupled width and gap, a bus the rule width a rule
//! clearance apart; never closer than the rules allow between the nets.
//! The route lands as one undo step like Interactive Routing's.

use pcb_geom::{ItemRef, layer_bit};
use signex_engine::pcb::route::{
    RouteDraft, RouteRefusal, bus_start, bus_tracks, copper_under, diff_pair_of,
};
use signex_i18n::{ids, t};
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::BoardToolSession;
use super::router::{BusRoute, RouterState};
use crate::app::Signex;
use crate::app::engine_ids::next_app_id;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::state::commands::board_route::bus::{
    BusAsk, bus_style, fit_bus_leg, member_starts, net_name,
};

impl Signex {
    /// A Differential Pair Routing or Multi-Route click at `at` (already on
    /// the grid or an object point).
    pub(super) fn bus_route_clicked(&mut self, tool: BoardPlaceTool, at: Point) {
        bus_route_clicked(self, tool, at)
    }

    /// The centre line with the leg from `anchor` to `at` added, and every
    /// member's tracks along it, checked against the board
    /// ([`fit_bus_leg`], as the operand form plans).
    fn bus_leg(&self, anchor: Point, at: Point) -> Result<(Vec<Point>, RouteDraft), RouteRefusal> {
        bus_leg(self, anchor, at)
    }

    /// The first click: the nets, their start points, width and pitch, and
    /// the board's rules. Why the route cannot start, when it cannot.
    fn start_bus_route(
        &mut self,
        tool: BoardPlaceTool,
        at: Point,
        layer: CopperLayer,
    ) -> Result<(), String> {
        start_bus_route(self, tool, at, layer)
    }

    /// The pair of the net under `at` on `layer`, positive first.
    fn pair_nets_at(
        &self,
        board: &PcbBoard,
        classes: &[NetClass],
        at: Point,
        layer: CopperLayer,
    ) -> Result<Vec<u32>, String> {
        pair_nets_at(self, board, classes, at, layer)
    }

    /// The nets of the copper selected on the board in view, each once.
    fn selected_copper_nets(&self) -> Vec<u32> {
        selected_copper_nets(self)
    }

    /// Say in Messages why `tool` did nothing.
    fn say_route_refused(&self, tool: BoardPlaceTool, why: String) {
        say_route_refused(self, tool, why)
    }

    /// Every member's tracks along the centre line with a straight leg to
    /// the pointer added, drawn into `preview` unchecked: where the next
    /// click routes.
    pub(super) fn bus_route_preview(&self, session: &BoardToolSession, preview: &mut PcbBoard) {
        bus_route_preview(self, session, preview)
    }
}

fn bus_route_clicked(app: &mut Signex, tool: BoardPlaceTool, at: Point) {
    let Some(layer) = app.tool_copper_layer(tool) else {
        return;
    };
    let Some(anchor) = app
        .own_board_tool()
        .map(|session| session.points.last().copied())
    else {
        return;
    };
    let Some(anchor) = anchor else {
        if let Err(why) = app.start_bus_route(tool, at, layer) {
            app.say_route_refused(tool, why);
        }
        return;
    };
    if app.clicks_run_end(at, anchor) {
        app.end_route_shape();
        return;
    }
    if let Err(why) = app.recheck_route() {
        if let Some(router) = app.own_router_mut() {
            router.refused = true;
        }
        let line = t!(app.ui_state.i18n, ids::PCB_ROUTE_STALE, "why" => why);
        crate::diagnostics::log_warning(line.into_string());
        return;
    }
    match app.bus_leg(anchor, at) {
        Ok((centre, draft)) => {
            if let Some(session) = app.own_board_tool_mut() {
                session.points = centre;
                if let Some(router) = session.router.as_mut() {
                    router.draft = draft;
                    router.refused = false;
                }
            }
        }
        Err(refusal) => app.say_route_refused(tool, refusal.to_string()),
    }
}

fn bus_leg(
    app: &Signex,
    anchor: Point,
    at: Point,
) -> Result<(Vec<Point>, RouteDraft), RouteRefusal> {
    let session = app.own_board_tool().ok_or(RouteRefusal::Blocked)?;
    let router = session.router.as_ref().ok_or(RouteRefusal::Blocked)?;
    let bus = router.bus.as_ref().ok_or(RouteRefusal::Blocked)?;
    let board = app
        .document_state
        .pcb_board(&session.path)
        .ok_or(RouteRefusal::BoardChanged)?;
    let corner = app.interaction_state.board_corner_rule();
    let mut centre = session.points.clone();
    if centre.last() != Some(&anchor) {
        centre.push(anchor);
    }
    let bus = (&bus.members[..], &bus.style, &bus.start_vias[..]);
    let to = (at, corner);
    fit_bus_leg(board, &router.rules, bus, &centre, to, next_app_id)
}

fn start_bus_route(
    app: &mut Signex,
    tool: BoardPlaceTool,
    at: Point,
    layer: CopperLayer,
) -> Result<(), String> {
    let Some((path, board)) = app.active_tab_path().zip(app.active_pcb()) else {
        return Ok(());
    };
    let Some(revision) = app
        .document_state
        .board_engine(&path)
        .map(|engine| engine.revision())
    else {
        return Ok(());
    };
    let (rules, classes) = app.board_design_rules(&path, board)?;
    let nets = match tool {
        BoardPlaceTool::DiffPairRouting => app.pair_nets_at(board, &classes, at, layer)?,
        _ => app.selected_copper_nets(),
    };
    let i18n = &app.ui_state.i18n;
    if nets.len() < 2 {
        return Err(t!(i18n, ids::PCB_ROUTE_BUS_NEEDS_NETS).into_string());
    }
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let via_at = |anchor| defaults.via(board, next_app_id(), anchor);
    let (members, start_vias) =
        member_starts(board, &rules, (&nets, layer), at, via_at).map_err(|net| {
            let name = net_name(board, net);
            t!(i18n, ids::PCB_ROUTE_MEMBER_NO_COPPER, "net" => name).into_string()
        })?;
    let Some(start) = bus_start(&members) else {
        return Ok(());
    };
    let mut track = defaults.track_style(board, at, layer);
    // The routing page's Width and Gap for this route (#3497).
    let overrides = app.interaction_state.route_page.overrides;
    let ask = BusAsk {
        is_pair: tool == BoardPlaceTool::DiffPairRouting,
        nets: &nets,
        layer,
        width_mm: track.width_mm,
        route_width_mm: overrides.width_mm,
        route_gap_mm: overrides.gap_mm,
    };
    let style = bus_style(board, &classes, &rules, &ask);
    track.net = nets[0];
    track.width_mm = style.width_mm;
    if let Some(session) = app.own_board_tool_mut() {
        session.points = vec![start];
        session.route = Some(track);
        session.router = Some(RouterState {
            draft: RouteDraft::default(),
            rules,
            revision,
            refused: false,
            preview: None,
            bus: Some(BusRoute {
                members,
                style,
                start_vias,
            }),
            joined: Vec::new(),
            joined_lines: Vec::new(),
            gloss: Default::default(),
        });
    }
    Ok(())
}

fn pair_nets_at(
    app: &Signex,
    board: &PcbBoard,
    classes: &[NetClass],
    at: Point,
    layer: CopperLayer,
) -> Result<Vec<u32>, String> {
    let i18n = &app.ui_state.i18n;
    let mut net = signex_engine::pcb::draw::net_under(board, at, 1 << layer_bit(layer));
    if net == 0 {
        // Copper off the active layer: the pair starts there with vias.
        net = copper_under(board, at).map_or(0, |(_, net)| net);
    }
    if net == 0 {
        return Err(t!(i18n, ids::PCB_ROUTE_NO_NET).into_string());
    }
    let pair = diff_pair_of(board, classes, net).ok_or_else(|| {
        let name = net_name(board, net);
        t!(i18n, ids::PCB_ROUTE_NO_PAIR, "net" => name).into_string()
    })?;
    Ok(pair.nets().to_vec())
}

fn selected_copper_nets(app: &Signex) -> Vec<u32> {
    let Some(board) = app.active_pcb() else {
        return Vec::new();
    };
    let selection = &app.interaction_state.pcb_selection;
    let path = app.active_tab_path();
    if selection.document() != path.as_deref() {
        return Vec::new();
    }
    let mut nets: Vec<u32> = Vec::new();
    for item in selection.selection().items() {
        let net = match item {
            ItemRef::Track(_) | ItemRef::Via(_) | ItemRef::Pad { .. } => {
                pcb_geom::item_net(board, item)
            }
            _ => None,
        };
        if let Some(net) = net.filter(|&n| n != 0 && !nets.contains(&n)) {
            nets.push(net);
        }
    }
    nets
}

fn say_route_refused(app: &Signex, tool: BoardPlaceTool, why: String) {
    let i18n = &app.ui_state.i18n;
    let name = t!(i18n, tool.name()).into_string();
    let line = t!(i18n, ids::PCB_ROUTE_REFUSED, "tool" => name, "why" => why);
    crate::diagnostics::log_warning(line.into_string());
}

fn bus_route_preview(app: &Signex, session: &BoardToolSession, preview: &mut PcbBoard) {
    let Some(bus) = session.router.as_ref().and_then(|r| r.bus.as_ref()) else {
        return;
    };
    let mut centre = session.points.clone();
    let next = session.cursor.filter(|c| centre.last() != Some(c));
    centre.extend(next);
    // Trimmed against the board, as the click lays them (#2492).
    if let Some(board) = app.document_state.pcb_board(&session.path)
        && let Ok(tracks) = bus_tracks(board, &bus.members, &centre, &bus.style, Uuid::nil)
    {
        preview.segments.extend(tracks);
    }
    preview.vias.extend(bus.start_vias.iter().cloned());
}
