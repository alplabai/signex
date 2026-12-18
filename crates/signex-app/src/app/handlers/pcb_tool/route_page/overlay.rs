//! What the routing page's display switches draw over the board (#3497):
//! the clearance boundary round the route (Display clearance boundaries,
//! Shift+K; only round the leg on the pointer with Reduce clearance display
//! area) and the length gauge beside the pointer (Show length gauge,
//! Shift+L): the net's length with the route, and the leg on the pointer.

use pcb_geom::Shape;
use signex_i18n::{ids, t};
use signex_types::pcb::{Point, Segment};

use crate::app::Signex;
use crate::app::pcb_tools::BoardPlaceTool;

/// The routed tracks a boundary or the gauge is drawn for.
struct Drawn<'a> {
    route: Vec<&'a Segment>,
    leg: Vec<&'a Segment>,
}

impl Signex {
    /// The route's tracks and the leg on the pointer, while Interactive
    /// Routing draws a route on the board in view.
    fn drawn_route(&self) -> Option<Drawn<'_>> {
        drawn_route(self)
    }

    /// The clearance boundary: each track of the route (or only the leg on
    /// the pointer) grown by the clearance its net keeps from every other
    /// net. Empty while the switch is off or no route is drawn.
    pub(crate) fn router_clearance_shapes(&self) -> Vec<Shape> {
        router_clearance_shapes(self)
    }

    /// The length gauge: where it sits (the pointer) and what it says (the
    /// net's routed length with the route and the leg, then the leg's).
    /// `None` while the switch is off or no route is drawn.
    pub(crate) fn router_length_gauge(&self) -> Option<(Point, String)> {
        router_length_gauge(self)
    }
}

fn drawn_route(app: &Signex) -> Option<Drawn<'_>> {
    let session = app
        .own_board_tool()
        .filter(|s| s.tool == BoardPlaceTool::InteractiveRouting)?;
    let router = session.router.as_ref()?;
    let leg = router
        .preview
        .as_ref()
        .and_then(|p| p.leg.as_ref())
        .map(|leg| leg.tracks.iter().collect())
        .unwrap_or_default();
    Some(Drawn {
        route: router.draft.tracks.iter().collect(),
        leg,
    })
}

fn router_clearance_shapes(app: &Signex) -> Vec<Shape> {
    let toggles = app.interaction_state.route_page.toggles;
    if !toggles.clearance_boundaries {
        return Vec::new();
    }
    let Some(drawn) = app.drawn_route() else {
        return Vec::new();
    };
    let Some(router) = app.own_board_tool().and_then(|s| s.router.as_ref()) else {
        return Vec::new();
    };
    let tracks = if toggles.reduce_clearance_area {
        drawn.leg
    } else {
        drawn.route.into_iter().chain(drawn.leg).collect()
    };
    tracks
        .into_iter()
        .filter_map(|track| {
            let clearance = router.rules.net_pair_clearance(track.net, 0);
            match pcb_geom::track_shape(track).ok()? {
                Shape::Capsule { a, b, radius } => Some(Shape::Capsule {
                    a,
                    b,
                    radius: radius + clearance,
                }),
                _ => None,
            }
        })
        .collect()
}

fn router_length_gauge(app: &Signex) -> Option<(Point, String)> {
    if !app.interaction_state.route_page.toggles.length_gauge {
        return None;
    }
    let drawn = app.drawn_route()?;
    let session = app.own_board_tool()?;
    let at = session.cursor?;
    let net = session.route?.net;
    let board = app.document_state.pcb_board(&session.path)?;
    let on_board = pcb_geom::net_routed_length_mm(board, net).unwrap_or(0.0);
    let route = pcb_geom::tracks_length_mm(drawn.route.iter().copied()).unwrap_or(0.0);
    let leg = pcb_geom::tracks_length_mm(drawn.leg.iter().copied()).unwrap_or(0.0);
    let line = t!(
        app.ui_state.i18n,
        ids::ROUTE_PAGE_GAUGE_LINE,
        "total" => format!("{:.2}", on_board + route + leg),
        "leg" => format!("{leg:.2}")
    );
    Some((at, line.into_string()))
}
