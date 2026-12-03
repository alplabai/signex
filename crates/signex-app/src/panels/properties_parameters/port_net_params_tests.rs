//! The Net Parameters section of a power port (#3482), in both Graphite
//! themes: the directives on the net listed read-only per tab, Go to, and
//! the Add menu, with the messages they send.

use super::{NetParamsTab, NetParametersRow, PortNetParams, PortNetParamsMsg};
use crate::layout_probe::{LaidOutText, lay_out_texts, messages_for_events};
use crate::panels::{PanelContext, PanelKind, PanelMsg, view_panel};
use signex_types::schematic::{NetRules, SelectedKind};
use signex_types::theme::{ThemeId, theme_tokens};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: iced::Size = iced::Size::new(360.0, 6000.0);

fn port() -> uuid::Uuid {
    uuid::Uuid::from_u128(7)
}

fn directive() -> uuid::Uuid {
    uuid::Uuid::from_u128(31)
}

/// One directive on the net: a 0.37 mm width and the class HV_CLASS.
fn panel(tab: NetParamsTab, add_open: bool, listed: bool) -> PortNetParams {
    let directives = if listed {
        vec![NetParametersRow {
            directive: directive(),
            net_class: Some("HV_CLASS".to_string()),
            diff_pair_class: None,
            rules: NetRules {
                width_mm: Some(0.37),
                ..NetRules::default()
            },
        }]
    } else {
        Vec::new()
    };
    PortNetParams {
        port: port(),
        net: "+3V3".to_string(),
        tab,
        add_open,
        directives,
    }
}

fn context(theme: ThemeId, panel: PortNetParams) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx.theme_id = theme;
    ctx.has_schematic = true;
    ctx.selection_count = 1;
    ctx.selected_uuid = Some(port());
    ctx.selected_kind = Some(SelectedKind::Symbol);
    ctx.selection_info = [
        ("Type", "Power Port"),
        ("Library ID", "power:bar"),
        ("Value", "+3V3"),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
    .collect();
    ctx.port_net_params = Some(Box::new(panel));
    ctx
}

fn texts(ctx: &PanelContext) -> Vec<LaidOutText> {
    lay_out_texts(view_panel(PanelKind::Properties, ctx), WINDOW)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn has(shown: &[LaidOutText], label: &str) -> bool {
    shown.iter().any(|t| t.text == label)
}

fn at<'t>(shown: &'t [LaidOutText], label: &str) -> &'t LaidOutText {
    shown
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("{label:?} missing from {shown:#?}"))
}

/// The messages a click on the text `label` sends.
fn click(ctx: &PanelContext, label: &str) -> Vec<PanelMsg> {
    let shown = texts(ctx);
    let target = at(&shown, label);
    let over = iced::Point::new(target.bounds.center_x(), target.bounds.center_y());
    let events = [
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ];
    messages_for_events(view_panel(PanelKind::Properties, ctx), WINDOW, over, &events)
}

/// The listed directive reads per tab: All shows rules and classes, Rules
/// only the rules, Classes only the classes, Parameters the empty card.
#[test]
fn each_tab_lists_what_it_names() {
    for theme in THEMES {
        let shown = texts(&context(theme, panel(NetParamsTab::All, false, true)));
        for label in ["Net Parameters directive", "Go to directive", "0.37", "HV_CLASS"] {
            assert!(has(&shown, label), "All lacks {label:?} in {theme:?}");
        }
        assert!(!has(&shown, "No Parameters"), "{theme:?}");

        let shown = texts(&context(theme, panel(NetParamsTab::Rules, false, true)));
        assert!(has(&shown, "0.37") && !has(&shown, "HV_CLASS"), "{theme:?}");
        assert!(has(&shown, "Go to directive"), "{theme:?}");

        let shown = texts(&context(theme, panel(NetParamsTab::Classes, false, true)));
        assert!(has(&shown, "HV_CLASS") && !has(&shown, "0.37"), "{theme:?}");

        let shown = texts(&context(theme, panel(NetParamsTab::Parameters, false, true)));
        assert!(has(&shown, "No Parameters"), "{theme:?}");
        assert!(!has(&shown, "Go to directive"), "{theme:?}");
    }
}

/// A net with no directive shows the empty card on every tab.
#[test]
fn a_net_with_no_directive_shows_the_empty_card() {
    for theme in THEMES {
        for tab in [
            NetParamsTab::All,
            NetParamsTab::Parameters,
            NetParamsTab::Rules,
            NetParamsTab::Classes,
        ] {
            let shown = texts(&context(theme, panel(tab, false, false)));
            assert!(has(&shown, "No Parameters"), "{tab:?} in {theme:?}");
            assert!(!has(&shown, "Go to directive"), "{tab:?} in {theme:?}");
        }
    }
}

/// The heading and its lines start at one inset; Go to sits right of the
/// heading, inside the panel.
#[test]
fn a_listed_directive_lines_up_and_stays_in_the_panel() {
    for theme in THEMES {
        let shown = texts(&context(theme, panel(NetParamsTab::All, false, true)));
        let heading = at(&shown, "Net Parameters directive");
        let width = at(&shown, "Width");
        let go_to = at(&shown, "Go to directive");
        assert!(
            (heading.bounds.x - width.bounds.x).abs() < 0.5,
            "{theme:?}: heading at {}, line at {}",
            heading.bounds.x,
            width.bounds.x
        );
        assert!(go_to.bounds.x > heading.bounds.x + heading.bounds.width, "{theme:?}");
        assert!(go_to.bounds.x + go_to.bounds.width <= WINDOW.width, "{theme:?}");
    }
}

/// Go to sends the listed directive's id; a tab sends its own.
#[test]
fn go_to_and_the_tabs_send_their_messages() {
    for theme in THEMES {
        let ctx = context(theme, panel(NetParamsTab::All, false, true));
        let sent = click(&ctx, "Go to directive");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::PortNetParams(PortNetParamsMsg::GoToDirectiveClicked(id))
                    if *id == directive()
            )),
            "{theme:?}: {sent:?}"
        );
        let sent = click(&ctx, "Classes");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::PortNetParams(PortNetParamsMsg::TabPicked(NetParamsTab::Classes))
            )),
            "{theme:?}: {sent:?}"
        );
    }
}

/// Add opens a menu with the Net Parameters directive item, which sends the
/// port's id.
#[test]
fn the_add_menu_offers_a_directive_for_this_port() {
    for theme in THEMES {
        let closed = context(theme, panel(NetParamsTab::All, false, false));
        assert!(!has(&texts(&closed), "Net Parameters directive"), "{theme:?}");
        let sent = click(&closed, "Add \u{25BE}");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::PortNetParams(PortNetParamsMsg::AddMenuToggled)
            )),
            "{theme:?}: {sent:?}"
        );

        let open = context(theme, panel(NetParamsTab::All, true, false));
        let sent = click(&open, "Net Parameters directive");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::PortNetParams(PortNetParamsMsg::DirectiveAddChosen(id))
                    if *id == port()
            )),
            "{theme:?}: {sent:?}"
        );
    }
}
