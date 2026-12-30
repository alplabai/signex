//! The routing page's events (#3497), applied to the state the router
//! reads: the conflict mode and the board's corner rule (the same the keys
//! set), the switches, and the route's own overrides, which a route being
//! drawn takes at once. Nothing here edits the board, so nothing here is an
//! undo step; the route lands as one step as before.

use iced::Task;
use signex_drc_dsl::table::catalog::Domain;
use signex_engine::pcb::draw::{TrackStyle, default_track_width};
use signex_engine::pcb::route::{GlossEffort, RouteDraft};
use signex_engine::pcb::via_types::{ViaTypeKey, via_types};
use signex_types::coord::Unit;
use signex_types::corner::{CornerMode, CornerRule};
use signex_types::format::pcb_layer_token;
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Via};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};

use super::{RouteField, RouteSection, RouteToggle};
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::state::commands::board_route::bus::{BusAsk, bus_style};
use crate::app::state::commands::board_route::rule_width;
use crate::app::{Message, Signex};
use crate::panels::pcb_primitive_properties::typed_length_mm;
use crate::panels::route_page::{CornerStyle, RoutePageMsg};

impl Signex {
    /// An event of the routing page.
    pub(crate) fn handle_route_page(&mut self, msg: &RoutePageMsg) -> Task<Message> {
        handle_route_page(self, msg)
    }

    /// Corner Style picked: the board's corner rule from now on, saved as
    /// the keys' pick is (#3495). 45° keeps the 45° bend in hand; an arc
    /// style is not drawn yet and changes nothing.
    pub(crate) fn pick_route_corner(&mut self, style: CornerStyle) {
        pick_route_corner(self, style)
    }

    /// A gloss effort picked: a route being drawn has its glossed copy made
    /// again at once, so the gloss drawn is the one that lands (#3547); a
    /// board changed since the last click still lands it unglossed.
    pub(crate) fn pick_route_gloss(&mut self, pushed: bool, effort: GlossEffort) {
        pick_route_gloss(self, pushed, effort)
    }

    /// A Behaviour switch set; the route on the pointer is drawn again.
    pub(crate) fn set_route_toggle(&mut self, toggle: RouteToggle, on: bool) {
        set_route_toggle(self, toggle, on)
    }

    /// `toggle_route_clearance` or `toggle_route_length_gauge` (Shift+K,
    /// Shift+L): the switch flips.
    pub(crate) fn flip_route_toggle(&mut self, toggle: RouteToggle) {
        flip_route_toggle(self, toggle)
    }

    fn fold_route_section(&mut self, section: RouteSection) {
        fold_route_section(self, section)
    }

    /// Enter in a field: a length above zero overrides the rule for this
    /// route; anything else stays typed, marked refused.
    fn submit_route_field(&mut self, field: RouteField) {
        submit_route_field(self, field)
    }

    /// The routing page's settings when they changed since `prefs.json` last
    /// held them, marked as saved. The board's one prefs write
    /// (`save_board_corner`, run by the update tail after every message)
    /// takes them, so the page, the keys and the command are each saved
    /// once.
    pub(crate) fn take_owed_routing_prefs(&mut self) -> Option<super::RoutingPrefs> {
        take_owed_routing_prefs(self)
    }

    /// Placing goes on after Tab: the page's typed values apply first.
    pub(crate) fn submit_route_page_drafts(&mut self) {
        submit_route_page_drafts(self)
    }

    /// Override `field` for this route (`None`: the rule's value again). A
    /// route being drawn goes on with it from its next leg.
    pub(crate) fn set_route_override(&mut self, field: RouteField, value: Option<f64>) {
        set_route_override(self, field, value)
    }

    /// The Via Style for this route's vias.
    fn pick_route_via_style(&mut self, key: ViaTypeKey) {
        pick_route_via_style(self, key)
    }

    /// The leg on the pointer is routed again with what changed.
    fn forget_route_preview(&mut self) {
        forget_route_preview(self)
    }

    /// A Width or Gap change reaches the route being drawn: a single route's
    /// next leg, a pair's coupled width and gap.
    fn restyle_live_route(&mut self, field: RouteField) {
        restyle_live_route(self, field)
    }

    /// `via`, a layer change from `from` to `to`, as the page sets it: the
    /// picked Via Style when it joins the two layers (its kind, span and
    /// size), then the overridden diameter and hole. The rules' minimums are
    /// applied after this, by the caller.
    pub(crate) fn page_via(
        &self,
        board: &PcbBoard,
        via: Via,
        (from, to): (CopperLayer, CopperLayer),
    ) -> Via {
        page_via(self, board, via, (from, to))
    }

    /// Route as pair: the diff-pair route tool from the route's start point.
    /// The single route's legs not landed yet are dropped; the pair is
    /// routed from the start.
    pub(crate) fn route_as_pair(&mut self) {
        route_as_pair(self)
    }

    /// A rule card's arrow: the board's project's Rules tab on the rule.
    fn open_route_rule(&mut self, domain: Domain, rule: Option<String>) -> Task<Message> {
        open_route_rule(self, domain, rule)
    }
}

fn handle_route_page(app: &mut Signex, msg: &RoutePageMsg) -> Task<Message> {
    match msg.clone() {
        RoutePageMsg::ConflictMenuToggled => {
            let page = &mut app.interaction_state.route_page;
            page.conflict_menu_open = !page.conflict_menu_open;
        }
        RoutePageMsg::ConflictMenuClosed => {
            app.interaction_state.route_page.conflict_menu_open = false;
        }
        RoutePageMsg::ConflictModePicked(mode) => {
            app.interaction_state.route_page.conflict_menu_open = false;
            app.set_route_mode(mode);
        }
        RoutePageMsg::CornerPicked(style) => app.pick_route_corner(style),
        RoutePageMsg::ToggleSet { toggle, on } => app.set_route_toggle(toggle, on),
        RoutePageMsg::FieldTyped { field, text } => {
            app.interaction_state
                .route_page
                .set_draft(field, text, false);
        }
        RoutePageMsg::FieldSubmitted(field) => app.submit_route_field(field),
        RoutePageMsg::FieldReset(field) => app.set_route_override(field, None),
        RoutePageMsg::ViaStylePicked(key) => app.pick_route_via_style(key),
        RoutePageMsg::PreviewHiddenToggled => {
            let page = &mut app.interaction_state.route_page;
            page.preview_hidden = !page.preview_hidden;
        }
        RoutePageMsg::SectionToggled(section) => app.fold_route_section(section),
        RoutePageMsg::RouteAsPairPressed => app.route_as_pair(),
        RoutePageMsg::GlossPicked { pushed, effort } => app.pick_route_gloss(pushed, effort),
        RoutePageMsg::RuleOpened { domain, rule } => return app.open_route_rule(domain, rule),
    }
    Task::none()
}

fn pick_route_corner(app: &mut Signex, style: CornerStyle) {
    let rule = app.interaction_state.board_corner_rule();
    let mode = match style {
        CornerStyle::Ortho90 => CornerMode::Ortho90,
        CornerStyle::Angle45 => match rule.mode {
            CornerMode::Angle45Start | CornerMode::Angle45End => rule.mode,
            _ => CornerRule::BOARD_ROUTING_DEFAULT.mode,
        },
        CornerStyle::AnyAngle => CornerMode::FreeAngle,
        CornerStyle::Arc90 | CornerStyle::Arc45 => return,
    };
    app.set_board_corner_rule(CornerRule { mode, ..rule });
}

fn pick_route_gloss(app: &mut Signex, pushed: bool, effort: GlossEffort) {
    let gloss = &mut app.interaction_state.route_page.gloss;
    if pushed {
        gloss.pushed = effort;
    } else {
        gloss.route = effort;
    }
    app.refresh_picked_gloss();
    if app.is_routing_board_track() {
        app.refresh_pcb_highlight();
    }
}

fn set_route_toggle(app: &mut Signex, toggle: RouteToggle, on: bool) {
    app.interaction_state.route_page.toggles.set(toggle, on);
    if app.is_routing_board_track() {
        app.refresh_pcb_highlight();
    }
}

fn flip_route_toggle(app: &mut Signex, toggle: RouteToggle) {
    let on = app.interaction_state.route_page.toggles.get(toggle);
    app.set_route_toggle(toggle, !on);
}

fn fold_route_section(app: &mut Signex, section: RouteSection) {
    let folded = &mut app.interaction_state.route_page.folded;
    if let Some(at) = folded.iter().position(|s| *s == section) {
        folded.remove(at);
    } else {
        folded.push(section);
    }
}

fn submit_route_field(app: &mut Signex, field: RouteField) {
    let Some((text, _)) = app.interaction_state.route_page.draft(field) else {
        return;
    };
    let text = text.to_string();
    match typed_length_mm(&text, Unit::Mm).filter(|mm| mm.is_finite() && *mm > 0.0) {
        Some(mm) => app.set_route_override(field, Some(mm)),
        None => app
            .interaction_state
            .route_page
            .set_draft(field, text, true),
    }
}

fn take_owed_routing_prefs(app: &mut Signex) -> Option<super::RoutingPrefs> {
    let page = &mut app.interaction_state.route_page;
    let prefs = page.prefs(app.interaction_state.route_mode);
    if page.saved == prefs {
        return None;
    }
    page.saved = prefs;
    Some(prefs)
}

fn submit_route_page_drafts(app: &mut Signex) {
    let fields: Vec<RouteField> = (app.interaction_state.route_page.drafts.iter())
        .map(|(field, _, _)| *field)
        .collect();
    for field in fields {
        app.submit_route_field(field);
    }
}

fn set_route_override(app: &mut Signex, field: RouteField, value: Option<f64>) {
    let page = &mut app.interaction_state.route_page;
    page.overrides.set(field, value);
    page.drop_draft(field);
    app.restyle_live_route(field);
    app.forget_route_preview();
}

fn pick_route_via_style(app: &mut Signex, key: ViaTypeKey) {
    app.interaction_state.route_page.overrides.via_style = Some(key);
    app.forget_route_preview();
}

fn forget_route_preview(app: &mut Signex) {
    if let Some(router) = app.own_router_mut() {
        router.preview = None;
    }
    app.refresh_pcb_highlight();
}

fn restyle_live_route(app: &mut Signex, field: RouteField) {
    if !matches!(field, RouteField::Width | RouteField::Gap) {
        return;
    }
    let Some((board, session)) = app.active_pcb().zip(app.own_board_tool()) else {
        return;
    };
    let Some(router) = session.router.as_ref() else {
        return;
    };
    let classes = app.board_net_classes(&session.path);
    let overrides = app.interaction_state.route_page.overrides;
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let (width, pair_style) = match (&router.bus, session.route) {
        (Some(bus), _) => {
            let nets: Vec<u32> = bus.members.iter().map(|m| m.net).collect();
            let ask = BusAsk {
                is_pair: session.tool == BoardPlaceTool::DiffPairRouting,
                nets: &nets,
                layer: bus.style.layer,
                width_mm: defaults.track_width_mm.unwrap_or(bus.style.width_mm),
                route_width_mm: overrides.width_mm,
                route_gap_mm: overrides.gap_mm,
            };
            let style = bus_style(board, classes, &router.rules, &ask);
            (style.width_mm, Some(style))
        }
        (None, Some(route)) => {
            // A width set here or in the Track form replaces the class's.
            let set = overrides.width_mm.or(defaults.track_width_mm);
            let classes: &[NetClass] = if set.is_some() { &[] } else { classes };
            let base = TrackStyle {
                width_mm: set.unwrap_or_else(|| default_track_width(board)),
                ..route
            };
            (rule_width(board, classes, &router.rules, &base), None)
        }
        (None, None) => return,
    };
    if let Some(session) = app.own_board_tool_mut() {
        if let Some(route) = session.route.as_mut() {
            route.width_mm = width;
        }
        let bus = session.router.as_mut().and_then(|r| r.bus.as_mut());
        if let (Some(style), Some(bus)) = (pair_style, bus) {
            bus.style = style;
        }
    }
}

fn page_via(
    app: &Signex,
    board: &PcbBoard,
    mut via: Via,
    (from, to): (CopperLayer, CopperLayer),
) -> Via {
    let overrides = &app.interaction_state.route_page.overrides;
    let (top, bottom) = (from.min(to), from.max(to));
    let style = overrides.via_style.and_then(|key| {
        via_types(board)
            .into_iter()
            .find(|def| def.key() == key && def.top <= top && def.bottom >= bottom)
    });
    if let Some(def) = style {
        via.via_type = def.kind;
        via.layers = vec![
            pcb_layer_token(PcbLayer::Copper(def.top)),
            pcb_layer_token(PcbLayer::Copper(def.bottom)),
        ];
        via.diameter = def.diameter;
        via.drill = def.drill;
    }
    if let Some(diameter) = overrides.via_diameter_mm {
        via.diameter = diameter;
    }
    if let Some(hole) = overrides.via_hole_mm {
        via.drill = hole;
    }
    via.drill = via.drill.min(via.diameter);
    via
}

fn route_as_pair(app: &mut Signex) {
    let Some(session) = app.own_board_tool() else {
        return;
    };
    if session.tool != BoardPlaceTool::InteractiveRouting {
        return;
    }
    let start = session.points.first().copied();
    if let Some(router) = app.own_router_mut() {
        router.draft = RouteDraft::default();
        router.joined.clear();
        router.joined_lines.clear();
    }
    app.arm_board_tool(BoardPlaceTool::DiffPairRouting);
    if let Some(start) = start {
        app.bus_route_clicked(BoardPlaceTool::DiffPairRouting, start);
    }
    app.refresh_pcb_highlight();
}

fn open_route_rule(app: &mut Signex, domain: Domain, rule: Option<String>) -> Task<Message> {
    let Some(project_id) = app.rules_project_for(None) else {
        return Task::none();
    };
    // A window cannot open a tab inside its swap: the main window does.
    if app.interaction_state.acting_window.is_some() {
        let open = crate::app::RulesTabMsg::OpenedAt {
            project_id,
            domain,
            rule,
        };
        return Task::done(Message::Project(crate::app::ProjectMsg::Rules(open)));
    }
    app.open_rules_on(project_id, domain, rule)
}
