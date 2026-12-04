//! What the routing page shows (#3497), read from the router's state, the
//! board, the compiled rules and the page's own model, so the page and the
//! router cannot disagree: each value is the one the next leg routes with.

use std::path::Path;

use signex_drc::{DrcRules, LimitKind};
use signex_drc_dsl::table::catalog::Domain;
use signex_engine::pcb::draw::TrackStyle;
use signex_engine::pcb::route::{PairNets, RouteMode, diff_pair_of, pair_name};
use signex_engine::pcb::via_types::{ViaTypeDef, via_types};
use signex_i18n::{I18n, t};
use signex_types::format::parse_pcb_layer;
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::pcb::{PcbBoard, Via, ViaType};
use signex_types::pcb_copper_order::CopperOrder;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_stack::{LayerStack, StackLayerKind, copper_at};
use uuid::Uuid;

use super::super::router::{rule_via, rule_width};
use super::super::side_by_side::{BusAsk, bus_style, net_name};
use super::RouteField;
use crate::app::Signex;
use crate::app::handlers::pcb_primitive::type_choice;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::panels::route_page::{
    CornerStyle, FieldFacts, ModeChoice, RouteKeys, RoutePageFacts, RuleFacts, RuleKind,
    RuleSource, SectionFacts, ViaStyleChoice, mode_name,
};

/// The route tools the page belongs to.
pub(crate) fn has_route_page(tool: BoardPlaceTool) -> bool {
    matches!(
        tool,
        BoardPlaceTool::InteractiveRouting | BoardPlaceTool::DiffPairRouting
    )
}

/// What the rules and the page give the route: the rule's value and the one
/// the route uses.
#[derive(Debug, Clone)]
struct Sizes {
    width: (f64, f64),
    gap: Option<(f64, f64)>,
    via: (Via, Via),
}

impl Signex {
    /// The routing page of the board at `path`, while Interactive Routing or
    /// Differential Pair Routing is armed there; `None` otherwise.
    pub(crate) fn route_page_facts(&self, path: &Path, board: &PcbBoard) -> Option<RoutePageFacts> {
        let session = self
            .own_board_tool()
            .filter(|s| s.path.as_path() == path && has_route_page(s.tool))?;
        let is_pair_tool = session.tool == BoardPlaceTool::DiffPairRouting;
        let layer = self.active_copper_layer().unwrap_or(CopperLayer::Top);
        let classes = self.board_net_classes(path);
        let rules = match session.router.as_ref() {
            Some(router) => router.rules.clone(),
            None => self.board_design_rules(path, board).ok()?.0,
        };
        let net = self.route_page_net(board);
        let pair = (net != 0)
            .then(|| diff_pair_of(board, classes, net))
            .flatten();
        let page = &self.interaction_state.route_page;
        let sizes = self.route_sizes(board, (classes, &rules), (net, layer), pair);
        let i18n = &*self.ui_state.i18n;
        let net_shown = (net != 0).then(|| net_name(board, net));
        let pair_shown = pair.map(|p| pair_label(board, p));
        let field = |field: RouteField, (rule, value): (f64, f64)| FieldFacts {
            field,
            value_mm: value,
            rule_mm: rule,
            overridden: page.overrides.get(field).is_some(),
            draft: page
                .draft(field)
                .map(|(t, refused)| (t.to_string(), refused)),
        };
        let (styles, picked, def) = self.via_style_choices(board);
        let keymap = &self.ui_state.active_keymap;
        Some(RoutePageFacts {
            board: path.to_path_buf(),
            is_pair_tool,
            net: if is_pair_tool {
                pair_shown.clone().or(net_shown.clone())
            } else {
                net_shown.clone()
            },
            pair_nets: is_pair_tool
                .then(|| pair.map(|p| (net_name(board, p.positive), net_name(board, p.negative))))
                .flatten(),
            half_of_pair: (!is_pair_tool).then(|| pair_shown.clone()).flatten(),
            layer,
            layer_name: layer_name(i18n, board, layer),
            paused: session.paused.is_some(),
            preview_hidden: page.preview_hidden,
            width: field(RouteField::Width, sizes.width),
            gap: is_pair_tool
                .then(|| sizes.gap.map(|gap| field(RouteField::Gap, gap)))
                .flatten(),
            via_diameter: field(
                RouteField::ViaDiameter,
                (sizes.via.0.diameter, sizes.via.1.diameter),
            ),
            via_hole: field(RouteField::ViaHole, (sizes.via.0.drill, sizes.via.1.drill)),
            via_styles: styles,
            via_style: picked,
            section: section_facts(i18n, board, def.as_ref()),
            modes: RouteMode::ALL
                .into_iter()
                .map(|mode| ModeChoice {
                    mode,
                    label: t!(i18n, mode_name(mode)).into_string(),
                })
                .collect(),
            conflict_mode: self.interaction_state.route_mode,
            conflict_menu_open: page.conflict_menu_open,
            corner: CornerStyle::of(self.interaction_state.board_corner_rule().mode),
            toggles: page.toggles,
            gloss: page.gloss,
            keys: RouteKeys {
                conflict: keymap.shortcut_label_for_id("cycle_route_mode"),
                corner: keymap.shortcut_label_for_id("rotate_clockwise"),
                clearance: keymap.shortcut_label_for_id("toggle_route_clearance"),
                gauge: keymap.shortcut_label_for_id("toggle_route_length_gauge"),
            },
            rules: route_rules(
                board,
                (classes, &rules),
                (net, layer, pair, is_pair_tool),
                &sizes,
                page,
            ),
            folded: page.folded.clone(),
        })
    }

    /// The net the page is about: the route's, else the pair route's first
    /// member, else the net of the copper under the pointer.
    fn route_page_net(&self, board: &PcbBoard) -> u32 {
        let Some(session) = self.own_board_tool() else {
            return 0;
        };
        if let Some(bus) = session.router.as_ref().and_then(|r| r.bus.as_ref()) {
            return bus.members.first().map_or(0, |m| m.net);
        }
        match session.route {
            Some(route) => route.net,
            None => self.next_board_track(board).net,
        }
    }

    /// The width, the pair gap and the via the rules give a route of `net`
    /// on `layer`, and the ones the route uses with the page's overrides.
    fn route_sizes(
        &self,
        board: &PcbBoard,
        (classes, rules): (&[NetClass], &DrcRules),
        (net, layer): (u32, CopperLayer),
        pair: Option<PairNets>,
    ) -> Sizes {
        let defaults = &self.interaction_state.pcb_tool_defaults;
        let page = &self.interaction_state.route_page.overrides;
        let at = self.board_tool_cursor();
        let style = TrackStyle {
            net,
            ..defaults.track_style(board, at, layer)
        };
        let class_rule: &[NetClass] = if defaults.track_width_mm.is_some() {
            &[]
        } else {
            classes
        };
        let rule_w = rule_width(board, class_rule, rules, &style);
        let live = self
            .own_board_tool()
            .filter(|s| s.tool == BoardPlaceTool::InteractiveRouting)
            .and_then(|s| s.route)
            .map(|r| r.width_mm);
        let width = match page.width_mm {
            Some(w) => rule_width(
                board,
                &[],
                rules,
                &TrackStyle {
                    width_mm: w,
                    ..style
                },
            ),
            None => live.unwrap_or(rule_w),
        };
        // A pair's coupled width and gap: the rule's, and with the page's.
        let pair_styles = pair.map(|pair| {
            let nets = pair.nets();
            let ask = |overrides: super::RouteOverrides| BusAsk {
                tool: BoardPlaceTool::DiffPairRouting,
                nets: &nets,
                layer,
                width_mm: style.width_mm,
                overrides,
            };
            let rule = bus_style(board, classes, rules, &ask(Default::default()));
            let used = bus_style(board, classes, rules, &ask(*page));
            (rule, used)
        });
        let gap = pair_styles
            .map(|(rule, used)| (rule.pitch_mm - rule.width_mm, used.pitch_mm - used.width_mm));
        let width = match (pair_styles, self.route_is_pair()) {
            (Some((rule, used)), true) => (rule.width_mm, used.width_mm),
            _ => (rule_w, width),
        };
        let base = Via {
            net,
            ..defaults.via(board, Uuid::nil(), at)
        };
        let rule_via_now = rule_via(base.clone(), rules);
        let span = (CopperLayer::Top, CopperLayer::Bottom);
        let used = rule_via(self.page_via(board, base, span), rules);
        Sizes {
            width,
            gap,
            via: (rule_via_now, used),
        }
    }

    /// Whether the armed tool routes a pair.
    fn route_is_pair(&self) -> bool {
        self.own_board_tool()
            .is_some_and(|s| s.tool == BoardPlaceTool::DiffPairRouting)
    }

    /// The board's via types as the Via Style dropdown lists them, the one
    /// the route takes (the page's pick, else the through type), and its
    /// definition.
    fn via_style_choices(
        &self,
        board: &PcbBoard,
    ) -> (
        Vec<ViaStyleChoice>,
        Option<ViaStyleChoice>,
        Option<ViaTypeDef>,
    ) {
        let i18n = &*self.ui_state.i18n;
        let defs = via_types(board);
        let choices: Vec<ViaStyleChoice> = defs
            .iter()
            .map(|def| {
                let choice = type_choice(i18n, def);
                ViaStyleChoice {
                    key: choice.key,
                    label: choice.label,
                }
            })
            .collect();
        let wanted = self.interaction_state.route_page.overrides.via_style;
        let def = defs
            .iter()
            .find(|d| Some(d.key()) == wanted)
            .or_else(|| defs.iter().find(|d| d.kind == ViaType::Through))
            .cloned();
        let picked = def
            .as_ref()
            .and_then(|d| choices.iter().find(|c| c.key == d.key()).cloned());
        (choices, picked, def)
    }
}

/// The pair's name, `USB_D`.
fn pair_label(board: &PcbBoard, pair: PairNets) -> String {
    pair_name(
        &net_name(board, pair.positive),
        &net_name(board, pair.negative),
    )
}

/// `layer` as the board's stack names it, `L1 (Top)`.
fn layer_name(i18n: &I18n, board: &PcbBoard, layer: CopperLayer) -> String {
    let order = CopperOrder::from_layers(signex_renderer::pcb::board_copper_layers(&board.layers));
    crate::pcb_canvas::layer_style::copper_name(i18n, &order, layer).into_string()
}

/// The side view of the via style `def` on the board's stack (its stored
/// stack, else the one derived from its layers): each copper layer, the
/// dielectric under it, the drilled span and its depth.
pub(crate) fn section_facts(
    i18n: &I18n,
    board: &PcbBoard,
    def: Option<&ViaTypeDef>,
) -> SectionFacts {
    let stack = board
        .stackup
        .clone()
        .unwrap_or_else(|| LayerStack::derived(&board.layers, board.thickness));
    let rows: Vec<_> = stack.layers.iter().collect();
    let copper_rows: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind.is_copper())
        .map(|(i, _)| i)
        .collect();
    let count = copper_rows.len();
    let copper = copper_rows
        .iter()
        .enumerate()
        .map(|(n, &row)| {
            let layer = parse_pcb_layer(&rows[row].layer)
                .and_then(PcbLayer::copper)
                .or_else(|| copper_at(n, count))
                .unwrap_or(CopperLayer::Top);
            let below: f64 = copper_rows
                .get(n + 1)
                .map(|&next| {
                    rows[row + 1..next]
                        .iter()
                        .filter(|r| r.kind == StackLayerKind::Dielectric)
                        .map(|r| r.thickness_mm)
                        .sum()
                })
                .unwrap_or(0.0);
            (format!("L{}", n + 1), layer, below)
        })
        .collect::<Vec<_>>();
    let last = count.saturating_sub(1);
    let span = def.map_or((0, last), |d| {
        (
            d.span.0.saturating_sub(1).min(last),
            d.span.1.saturating_sub(1).min(last),
        )
    });
    let depth_mm = match (copper_rows.get(span.0), copper_rows.get(span.1)) {
        (Some(&a), Some(&b)) if b >= a => rows[a..=b].iter().map(|r| r.thickness_mm).sum(),
        _ => 0.0,
    };
    let style_name = match def {
        Some(d) => type_choice(i18n, d).name,
        None => String::new(),
    };
    SectionFacts {
        copper,
        span,
        is_micro: def.is_some_and(|d| d.kind == ViaType::Micro),
        style_name,
        depth_mm,
        stack_mm: stack.total_thickness_mm(),
    }
}

/// The rules the router applies to `net`, from the compiled `rules`: the
/// width, the pair gap (for a pair net), the via and the clearance.
fn route_rules(
    board: &PcbBoard,
    (classes, rules): (&[NetClass], &DrcRules),
    (net, layer, pair, is_pair_tool): (u32, CopperLayer, Option<PairNets>, bool),
    sizes: &Sizes,
    page: &super::RoutePageState,
) -> Vec<RuleFacts> {
    let layers = 1 << pcb_geom::layer_bit(layer);
    let name = (net != 0).then(|| net_name(board, net));
    let class = name
        .as_deref()
        .and_then(|n| first_matching_class(classes, n));
    let written = |kind| rules.written_limit(kind, net, layers).map(|(_, rule)| rule);
    let physical = |set: bool, kind| match (written(kind), class) {
        (Some(rule), _) => (RuleSource::Rule(rule.clone()), Some(rule)),
        (None, Some(class)) if set => (RuleSource::Class(class.name.clone()), None),
        _ => (RuleSource::Board, None),
    };
    let mut out = Vec::new();
    let class_width = class.is_some_and(|c| c.trace_width > 0.0);
    let (source, rule) = physical(class_width, LimitKind::MinTrackWidth);
    out.push(RuleFacts {
        kind: RuleKind::Width,
        value: mm(sizes.width.0),
        source,
        override_mm: page.overrides.width_mm.map(|_| sizes.width.1),
        is_context: false,
        domain: Domain::Physical,
        rule,
    });
    if let (Some(pair), Some(gap)) = (pair, sizes.gap) {
        out.push(RuleFacts {
            kind: RuleKind::PairGap,
            value: mm(gap.0),
            source: RuleSource::Pair(pair_label(board, pair)),
            override_mm: page
                .overrides
                .gap_mm
                .filter(|_| is_pair_tool)
                .map(|_| gap.1),
            is_context: !is_pair_tool,
            domain: Domain::Physical,
            rule: None,
        });
    }
    let (source, rule) = physical(false, LimitKind::MinViaDiameter);
    let via_set = page.overrides.via_diameter_mm.is_some() || page.overrides.via_hole_mm.is_some();
    out.push(RuleFacts {
        kind: RuleKind::Via,
        value: format!("{} / {}", mm(sizes.via.0.diameter), mm(sizes.via.0.drill)),
        source,
        override_mm: via_set.then_some(sizes.via.1.diameter),
        is_context: false,
        domain: Domain::Physical,
        rule,
    });
    let scope = class.map(|c| c.name.clone()).or(name).unwrap_or_default();
    out.push(RuleFacts {
        kind: RuleKind::Clearance,
        value: mm(pcb_geom::nm_to_mm(rules.net_pair_clearance(net, 0))),
        source: RuleSource::Clearance(scope),
        override_mm: None,
        is_context: false,
        domain: Domain::Clearance,
        rule: written(LimitKind::MinClearance),
    });
    out
}

fn mm(value: f64) -> String {
    format!("{value:.3}")
}
