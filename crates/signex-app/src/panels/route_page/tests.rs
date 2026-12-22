//! Mockup row 223 (#3497): the routing page as drawn, in both Graphite
//! themes. The header names the net and the layer; one half of a pair gets
//! the notice and Route as pair; the sections come in the mockup's order;
//! the arc corner styles take no press; each key is shown beside its control.

use std::path::PathBuf;

use signex_drc_dsl::table::catalog::Domain;
use signex_engine::pcb::route::RouteMode;
use signex_engine::pcb::via_types::ViaTypeKey;
use signex_types::pcb::ViaType;
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_via_protection::{PlugSide, ViaFill};
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::app::Signex;
use crate::app::{RouteField, RouteToggles};
use crate::layout_probe::{find, lay_out_texts, messages_on_click};
use crate::panels::PanelContext;

const DOCK: iced::Size = iced::Size::new(320.0, 2400.0);

fn context(theme: ThemeId) -> PanelContext {
    let (app, _boot) = Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx.theme_id = theme;
    ctx
}

fn field(field: RouteField, value_mm: f64, rule_mm: f64) -> FieldFacts {
    FieldFacts {
        field,
        value_mm,
        rule_mm,
        overridden: value_mm != rule_mm,
        draft: None,
    }
}

fn through() -> ViaTypeKey {
    ViaTypeKey {
        kind: ViaType::Through,
        top: CopperLayer::Top,
        bottom: CopperLayer::Bottom,
        tented_top: false,
        tented_bottom: false,
        fill: ViaFill::default(),
        plug_from: PlugSide::default(),
        capped: false,
    }
}

/// The single route tool on I2C_SDA (mockup's Light panel), or on one half
/// of the pair USB_D when `half` is set.
fn facts(half: bool) -> RoutePageFacts {
    let style = ViaStyleChoice {
        key: through(),
        label: "Thru 1:4 · Standard".into(),
    };
    RoutePageFacts {
        board: PathBuf::from("sensor-node.snxpcb"),
        is_pair_tool: false,
        net: Some(if half { "USB_D+" } else { "I2C_SDA" }.into()),
        pair_nets: None,
        half_of_pair: half.then(|| "USB_D".into()),
        layer: CopperLayer::Top,
        layer_name: "L1 (Top)".into(),
        paused: false,
        preview_hidden: false,
        width: field(RouteField::Width, 0.25, 0.2),
        gap: None,
        via_diameter: field(RouteField::ViaDiameter, 0.45, 0.45),
        via_hole: field(RouteField::ViaHole, 0.2, 0.2),
        via_styles: vec![style.clone()],
        via_style: Some(style),
        section: SectionFacts {
            copper: vec![
                ("L1".into(), CopperLayer::Top, 0.079),
                ("L2".into(), CopperLayer::Bottom, 0.0),
            ],
            span: (0, 1),
            is_micro: false,
            style_name: "Thru 1:2".into(),
            depth_mm: 0.15,
            stack_mm: 1.6,
            protection: Some(Default::default()),
        },
        modes: RouteMode::ALL
            .into_iter()
            .map(|mode| ModeChoice {
                mode,
                label: format!("{mode:?}"),
            })
            .collect(),
        conflict_mode: RouteMode::Walkaround,
        conflict_menu_open: false,
        corner: CornerStyle::Angle45,
        toggles: RouteToggles::default(),
        gloss: Default::default(),
        keys: RouteKeys {
            conflict: "Shift+W".into(),
            corner: "Shift+Space".into(),
            clearance: "Shift+K".into(),
            gauge: "Shift+L".into(),
        },
        rules: vec![RuleFacts {
            kind: RuleKind::Width,
            value: "0.200".into(),
            source: RuleSource::Class("I2C".into()),
            override_mm: Some(0.25),
            is_context: false,
            domain: Domain::Physical,
            rule: None,
        }],
        folded: Vec::new(),
    }
}

/// #3618: the side view draws the via style's protection per face: a
/// style tented on top closes the top mask over the via and opens the
/// bottom one round the ring.
#[test]
fn the_side_view_draws_the_styles_tenting_per_face() {
    use signex_types::pcb_via_protection::ViaProtection;
    use signex_widgets::property_illustration::Primitive;
    let ctx = context(ThemeId::GraphiteLight);
    let mut f = facts(false);
    f.section.protection = Some(ViaProtection {
        tented_top: true,
        ..ViaProtection::default()
    });
    let spec = super::preview::side_spec(&ctx, &f);
    assert_eq!(spec.protection.map(|p| p.protection.tented_top), Some(true));
    let g = crate::kit::section_geometry(&spec);
    let (vx, first, last) = (g.via_x[0], g.rows_y[0], g.rows_y[1]);
    let masks: Vec<(f32, f32, f32)> = crate::kit::route_drawing::via_section_illustration(&spec)
        .visible_parts()
        .filter_map(|p| match &p.primitive {
            Primitive::Line { from, to } if from.y == to.y && (from.y < first || from.y > last) => {
                Some((from.y, from.x, to.x))
            }
            _ => None,
        })
        .collect();
    let crosses = |top: bool| {
        masks
            .iter()
            .any(|&(y, a, b)| (y < first) == top && a < vx && b > vx)
    };
    assert!(crosses(true), "the top is tented: {masks:?}");
    assert!(!crosses(false), "the bottom opens: {masks:?}");
    assert!(masks.iter().any(|m| m.0 > last), "the bottom mask is drawn");
}

/// #3635: the routing page's side view draws the bottom face's mask in
/// Solder Mask Bottom's colour and the top's in Solder Mask Top's.
#[test]
fn the_side_view_masks_each_face_in_its_layers_colour() {
    use crate::pcb_canvas::layer_style::layer_colour;
    use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
    use signex_types::pcb_via_protection::ViaProtection;
    use signex_widgets::property_illustration::{Paint, Primitive};
    let ctx = context(ThemeId::GraphiteLight);
    let mut f = facts(false);
    f.section.protection = Some(ViaProtection::default());
    let spec = super::preview::side_spec(&ctx, &f);
    let g = crate::kit::section_geometry(&spec);
    let (first, last) = (g.rows_y[0], *g.rows_y.last().expect("rows"));
    let face_paints = |top: bool| -> Vec<Paint> {
        crate::kit::route_drawing::via_section_illustration(&spec)
            .visible_parts()
            .filter_map(|p| match &p.primitive {
                Primitive::Line { from, to } if from.y == to.y => {
                    let beyond = if top { from.y < first } else { from.y > last };
                    beyond.then_some(p.style.stroke?.paint)
                }
                _ => None,
            })
            .collect()
    };
    let colour = |t| Paint::Document(layer_colour(PcbLayer::Technical(t), &ctx.tokens));
    let (top, bottom) = (face_paints(true), face_paints(false));
    assert!(!top.is_empty() && !bottom.is_empty(), "{top:?} {bottom:?}");
    let top_colour = colour(TechnicalLayer::SolderMaskTop);
    let bottom_colour = colour(TechnicalLayer::SolderMaskBottom);
    assert!(top.iter().all(|p| *p == top_colour), "{top:?}");
    assert!(bottom.iter().all(|p| *p == bottom_colour), "{bottom:?}");
}

/// The header names the page, the net and the layer; the sections follow
/// in the mockup's order; each key shows beside its control.
#[test]
fn the_page_reads_as_the_mockup_in_both_themes() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = context(theme);
        let f = facts(false);
        let laid = lay_out_texts(view(&ctx, &f), DOCK);
        let y = |s: &str| find(&laid, s).bounds.y;
        let title = y("Interactive Routing");
        assert!(
            (y("I2C_SDA") - title).abs() < 4.0,
            "{theme:?}: net on the header line"
        );
        assert!(
            (y("L1 (Top)") - title).abs() < 4.0,
            "{theme:?}: layer on the header line"
        );
        let order = [
            "PREVIEW",
            "CONFLICT RESOLUTION",
            "CORNER STYLE",
            "BEHAVIOUR",
        ];
        for pair in order.windows(2) {
            assert!(y(pair[0]) < y(pair[1]), "{theme:?}: {pair:?}");
        }
        for key in ["Shift+W", "Shift+Space", "Shift+K", "Shift+L"] {
            assert!(laid.iter().any(|l| l.text == key), "{theme:?}: {key}");
        }
        assert!(laid.iter().all(|l| l.text != "Route as pair"), "{theme:?}");
    }
}

/// One half of a pair: the notice, and Route as pair sends its event.
#[test]
fn one_half_of_a_pair_shows_the_notice_and_route_as_pair() {
    let ctx = context(ThemeId::GraphiteLight);
    let f = facts(true);
    let laid = lay_out_texts(view(&ctx, &f), DOCK);
    assert!(laid.iter().any(|l| l.text.contains("USB_D")), "the notice");
    let sent = messages_on_click(view(&ctx, &f), DOCK, "Route as pair");
    let pressed = sent
        .iter()
        .any(|m| matches!(m, PanelMsg::RoutePage(RoutePageMsg::RouteAsPairPressed)));
    assert!(pressed, "{sent:?}");
}

/// The arc corner styles are drawn and take no press; 90° does.
#[test]
fn the_arc_corner_styles_take_no_press() {
    let ctx = context(ThemeId::GraphiteLight);
    let f = facts(false);
    assert!(messages_on_click(view(&ctx, &f), DOCK, "90° arc").is_empty());
    let sent = messages_on_click(view(&ctx, &f), DOCK, "90°");
    let picked = sent.iter().any(|m| {
        matches!(
            m,
            PanelMsg::RoutePage(RoutePageMsg::CornerPicked(CornerStyle::Ortho90))
        )
    });
    assert!(picked, "{sent:?}");
}

/// Hide folds the drawings only: the fields stay.
#[test]
fn hide_folds_the_drawings_only() {
    let ctx = context(ThemeId::GraphiteLight);
    let mut f = facts(false);
    let shown = lay_out_texts(view(&ctx, &f), DOCK).len();
    f.preview_hidden = true;
    let laid = lay_out_texts(view(&ctx, &f), DOCK);
    assert!(laid.iter().any(|l| l.text == "Show"));
    assert!(
        laid.iter().any(|l| l.text == "Via Style"),
        "the fields stay"
    );
    assert!(laid.len() <= shown);
}

/// Mockup row 223: the Conflict Resolution list holds the four modes, then
/// each Phase B mode as its own greyed row with its reason; only the four
/// can be picked, and a press on a Phase B row sends nothing.
#[test]
fn each_phase_b_mode_is_its_own_greyed_row_with_its_reason() {
    let ctx = context(ThemeId::GraphiteLight);
    let f = facts(false);
    let items = super::sections::conflict_items(&ctx, &f.modes);
    let picked: Vec<RouteMode> = items
        .iter()
        .filter_map(|item| item.pickable().copied().flatten())
        .collect();
    assert_eq!(picked, RouteMode::ALL.to_vec());
    let reasons = items.iter().filter(|item| item.reason().is_some()).count();
    assert_eq!(reasons, 3, "Hug and push and the two auto-route modes");
    let window = iced::Size::new(320.0, 400.0);
    let list = |ctx: &PanelContext| {
        let items = super::sections::conflict_items(ctx, &f.modes);
        crate::kit::dropdown::menu_list(&ctx.tokens, ctx.text_scale, items, |m| m)
    };
    let laid = lay_out_texts(list(&ctx), window);
    for row in [
        "Hug and push",
        "Auto-route on this layer",
        "Auto-route across layers",
    ] {
        assert!(laid.iter().any(|l| l.text == row), "{row}");
        assert!(
            messages_on_click(list(&ctx), window, row).is_empty(),
            "{row}"
        );
    }
    let pushed = messages_on_click(list(&ctx), window, "Shove");
    assert_eq!(pushed, vec![Some(RouteMode::Shove)]);
}

/// #3498: Behaviour holds Remove loops and, under it, Also with vias and
/// Remove net antennas; those two take no press while loops stay.
#[test]
fn the_loop_rows_show_and_grey_under_remove_loops() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = context(theme);
        let mut f = facts(false);
        let laid = lay_out_texts(view(&ctx, &f), DOCK);
        let y = |s: &str| find(&laid, s).bounds.y;
        assert!(y("Remove loops") < y("Also with vias"), "{theme:?}");
        assert!(y("Also with vias") < y("Remove net antennas"), "{theme:?}");
        // A toggle row takes its press on the switch (kit::toggle_row), so
        // each row's switch message is read from the row the page builds.
        let [loops, vias, antennas] = super::sections::loop_rows(&ctx, &f);
        let sent = loops.on_toggle.clone();
        let off = matches!(
            sent,
            Some(PanelMsg::RoutePage(RoutePageMsg::ToggleSet {
                toggle: crate::app::RouteToggle::RemoveLoops,
                on: false
            }))
        );
        assert!(off, "{theme:?}: {sent:?}");
        assert!(vias.on_toggle.is_some() && antennas.on_toggle.is_some());
        f.toggles.remove_loops = false;
        let [_, vias, antennas] = super::sections::loop_rows(&ctx, &f);
        assert!(vias.on_toggle.is_none(), "{theme:?}: greyed");
        assert!(antennas.on_toggle.is_none(), "{theme:?}: greyed");
        assert!(
            messages_on_click(view(&ctx, &f), DOCK, "Also with vias").is_empty(),
            "{theme:?}"
        );
    }
}

/// #3498: Behaviour holds Gloss route and Gloss pushed tracks, Off / Weak /
/// Strong each; Strong shows the corner-rule warning; for a pair the
/// efforts take no press and the reason shows.
#[test]
fn the_gloss_rows_pick_an_effort_and_grey_for_a_pair() {
    use signex_engine::pcb::route::GlossEffort;
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = context(theme);
        let mut f = facts(false);
        let laid = lay_out_texts(view(&ctx, &f), DOCK);
        let y = |s: &str| find(&laid, s).bounds.y;
        assert!(y("Gloss route") < y("Gloss pushed tracks"), "{theme:?}");
        let sent = messages_on_click(view(&ctx, &f), DOCK, "Strong");
        let strong = sent.iter().any(|m| {
            matches!(
                m,
                PanelMsg::RoutePage(RoutePageMsg::GlossPicked {
                    pushed: false,
                    effort: GlossEffort::Strong
                })
            )
        });
        assert!(strong, "{theme:?}: {sent:?}");
        f.gloss.route = GlossEffort::Strong;
        let laid = lay_out_texts(view(&ctx, &f), DOCK);
        let warned = laid.iter().any(|l| l.text.contains("corner rule"));
        assert!(warned, "{theme:?}: the Strong warning");
        f.is_pair_tool = true;
        assert!(
            messages_on_click(view(&ctx, &f), DOCK, "Weak").is_empty(),
            "{theme:?}"
        );
        let laid = lay_out_texts(view(&ctx, &f), DOCK);
        let reason = laid.iter().any(|l| l.text.contains("not glossed"));
        assert!(reason, "{theme:?}: the pair reason");
    }
}

/// #3547 item 5: under the single route tool on one net of a pair, both
/// gloss rows take no press and the reason shows, in both themes; on a
/// net of no pair they take it.
#[test]
fn the_gloss_rows_grey_for_one_net_of_a_pair() {
    let picks = |sent: &[PanelMsg]| {
        sent.iter()
            .any(|m| matches!(m, PanelMsg::RoutePage(RoutePageMsg::GlossPicked { .. })))
    };
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = context(theme);
        let plain = facts(false);
        assert!(picks(&messages_on_click(view(&ctx, &plain), DOCK, "Weak")));
        let f = facts(true);
        assert!(!f.is_pair_tool);
        for effort in ["Weak", "Strong"] {
            let sent = messages_on_click(view(&ctx, &f), DOCK, effort);
            assert!(!picks(&sent), "{theme:?} {effort}: {sent:?}");
        }
        let laid = lay_out_texts(view(&ctx, &f), DOCK);
        let reason = laid.iter().any(|l| l.text.contains("not glossed"));
        assert!(reason, "{theme:?}: the pair reason");
    }
}

/// The open field floats the list; a pick closes it through the page's
/// messages, and the field shows the current mode.
#[test]
fn the_conflict_field_opens_its_list() {
    let ctx = context(ThemeId::GraphiteDark);
    let f = facts(false);
    let sent = messages_on_click(view(&ctx, &f), DOCK, "Walkaround");
    let toggled = sent
        .iter()
        .any(|m| matches!(m, PanelMsg::RoutePage(RoutePageMsg::ConflictMenuToggled)));
    assert!(toggled, "{sent:?}");
}
