//! The Net Parameters section of a power port (#3482), in both Graphite
//! themes: the directives on the net listed read-only per tab, Go to, and
//! the Add menu, with the messages they send.

use super::{
    NetParametersRow, NetParamsTab, OrphanNetParameters, ParameterRowView, PortNetParams,
    PortNetParamsMsg,
};
use crate::layout_probe::{
    Capture, LaidOutText, lay_out_inputs, lay_out_texts, messages_for_events,
};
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
        sheet: None,
        owner: port(),
        net: "+3V3".to_string(),
        tab,
        add_open,
        directives,
        parameters: Vec::new(),
        name_draft: None,
    }
}

/// `panel` with the parameters `rows`: (name, value, sheet, overridden by).
fn with_parameters(
    mut panel: PortNetParams,
    rows: &[(&str, &str, &str, Option<&str>)],
) -> PortNetParams {
    panel.parameters = rows
        .iter()
        .map(|(name, value, sheet, over)| ParameterRowView {
            name: (*name).to_string(),
            value: (*value).to_string(),
            sheet: (*sheet).to_string(),
            overridden_by: over.map(str::to_string),
            here: *sheet == "here.snxsch",
        })
        .collect();
    panel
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
    messages_for_events(
        view_panel(PanelKind::Properties, ctx),
        WINDOW,
        over,
        &events,
    )
}

/// The listed directive reads per tab: All shows rules and classes, Rules
/// only the rules, Classes only the classes, Parameters the empty card.
#[test]
fn each_tab_lists_what_it_names() {
    for theme in THEMES {
        let shown = texts(&context(theme, panel(NetParamsTab::All, false, true)));
        for label in [
            "Net Parameters directive",
            "Go to directive",
            "0.37",
            "HV_CLASS",
        ] {
            assert!(has(&shown, label), "All lacks {label:?} in {theme:?}");
        }
        assert!(!has(&shown, "No Parameters"), "{theme:?}");

        let shown = texts(&context(theme, panel(NetParamsTab::Rules, false, true)));
        assert!(has(&shown, "0.37") && !has(&shown, "HV_CLASS"), "{theme:?}");
        assert!(has(&shown, "Go to directive"), "{theme:?}");

        let shown = texts(&context(theme, panel(NetParamsTab::Classes, false, true)));
        assert!(has(&shown, "HV_CLASS") && !has(&shown, "0.37"), "{theme:?}");

        let shown = texts(&context(
            theme,
            panel(NetParamsTab::Parameters, false, true),
        ));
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
        assert!(
            go_to.bounds.x > heading.bounds.x + heading.bounds.width,
            "{theme:?}"
        );
        assert!(
            go_to.bounds.x + go_to.bounds.width <= WINDOW.width,
            "{theme:?}"
        );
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

/// Parameters of another sheet are read-only lines with where they come
/// from; this sheet's row that a root sheet overrides keeps its boxes and
/// Remove, marked overridden (#3529). The Rules tab lists none of them.
#[test]
fn another_sheets_parameters_are_read_only_with_their_source() {
    let rows = [
        ("Impedance", "50", "root.snxsch", None),
        ("Voltage", "3.3 V", "root.snxsch", None),
        ("Voltage", "5 V", "here.snxsch", Some("root.snxsch")),
    ];
    for theme in THEMES {
        let all = with_parameters(panel(NetParamsTab::Parameters, false, false), &rows);
        let ctx = context(theme, all);
        let shown = texts(&ctx);
        for label in [
            "Impedance",
            "50",
            "3.3 V",
            "from root.snxsch",
            "overridden by root.snxsch",
        ] {
            assert!(
                has(&shown, label),
                "{label:?} missing in {theme:?}: {shown:#?}"
            );
        }
        let removes = shown.iter().filter(|t| t.text == "Remove").count();
        assert_eq!(removes, 1, "only this sheet's row in {theme:?}");
        let boxes: Vec<String> = lay_out_inputs(view_panel(PanelKind::Properties, &ctx), WINDOW)
            .into_iter()
            .map(|t| t.text)
            .collect();
        for value in ["Voltage", "5 V"] {
            assert!(
                boxes.iter().any(|b| b == value),
                "{value:?} in {theme:?}: {boxes:?}"
            );
        }
        assert!(!boxes.iter().any(|b| b == "Impedance"), "{theme:?}");
        let sent = click(&ctx, "Remove");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::PortNetParams(PortNetParamsMsg::ParameterRemoveClicked { name, .. })
                    if name == "Voltage"
            )),
            "{theme:?}: {sent:?}"
        );
        assert!(!has(&shown, "No Parameters"), "{theme:?}");

        let rules = with_parameters(panel(NetParamsTab::Rules, false, false), &rows);
        let shown = texts(&context(theme, rules));
        assert!(!has(&shown, "Impedance"), "{theme:?}");
        assert!(has(&shown, "No Parameters"), "{theme:?}");
    }
}

/// A parameter of this sheet has a Remove button; the Add menu offers a
/// Parameter beside the directive.
#[test]
fn a_parameter_of_this_sheet_removes_and_the_menu_adds_one() {
    let rows = [("Voltage", "3.3 V", "here.snxsch", None)];
    for theme in THEMES {
        let list = with_parameters(panel(NetParamsTab::Parameters, false, false), &rows);
        let list = context(theme, list);
        let sent = click(&list, "Remove");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::PortNetParams(PortNetParamsMsg::ParameterRemoveClicked { net, name })
                    if net == "+3V3" && name == "Voltage"
            )),
            "{theme:?}: {sent:?}"
        );

        let open = context(theme, panel(NetParamsTab::All, true, false));
        let shown = texts(&open);
        assert!(has(&shown, "Parameter") && has(&shown, "Net Parameters directive"));
        let sent = click(&open, "Parameter");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::PortNetParams(PortNetParamsMsg::ParameterAddChosen)
            )),
            "{theme:?}: {sent:?}"
        );
    }
}

/// Parameters kept for a net that is not on the sheet are listed apart with
/// an orphan hint and a Remove button.
#[test]
fn orphan_parameters_are_listed_with_a_hint_and_remove() {
    for theme in THEMES {
        let mut ctx = context(theme, panel(NetParamsTab::All, false, false));
        ctx.orphan_net_parameters = vec![OrphanNetParameters {
            net: "OLDNET".to_string(),
            rows: vec![signex_types::schematic::NetParameter {
                name: "Voltage".to_string(),
                value: "1.8 V".to_string(),
            }],
        }];
        let muted = iced::Color::BLACK;
        let section = || super::orphan_parameters_section(&ctx, muted).expect("a section");
        let shown: Vec<_> = lay_out_texts(section(), WINDOW)
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
        for label in [
            "UNUSED NET PARAMETERS",
            "OLDNET",
            "orphan (net not on this sheet)",
            "1.8 V",
            "Remove",
        ] {
            assert!(shown.iter().any(|t| t == label), "{label:?}: {shown:?}");
        }
        ctx.orphan_net_parameters.clear();
        assert!(super::orphan_parameters_section(&ctx, muted).is_none());
    }
}

fn key(named: iced::keyboard::key::Named) -> iced::Event {
    use iced::keyboard;
    let key = keyboard::Key::Named(named);
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

fn press() -> [iced::Event; 2] {
    use iced::mouse;
    [
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]
}

/// The Properties panel of `ctx` with the box showing `shown` focused.
fn focused_box<'c>(ctx: &'c PanelContext, shown: &str) -> Capture<'c, PanelMsg> {
    let field = lay_out_inputs(view_panel(PanelKind::Properties, ctx), WINDOW)
        .into_iter()
        .find(|b| b.text == shown)
        .unwrap_or_else(|| panic!("no box shows {shown:?}"))
        .bounds
        .center();
    let mut view = Capture::new(view_panel(PanelKind::Properties, ctx), WINDOW);
    let _ = view.move_to(field);
    let _ = view.send(&press());
    view
}

fn is_name_left(m: &PanelMsg) -> bool {
    matches!(
        m,
        PanelMsg::PortNetParams(PortNetParamsMsg::ParameterNameSubmitted { name })
            if name == "Voltage"
    )
}

fn is_value_left(m: &PanelMsg) -> bool {
    matches!(
        m,
        PanelMsg::PortNetParams(PortNetParamsMsg::ParameterValueLeft)
    )
}

/// #3529: the name box keeps a typed name on Enter and on blur, and Esc
/// drops it ahead of the blur; the value box ends its run on Enter and blur.
#[test]
fn the_boxes_answer_enter_esc_and_blur() {
    use iced::keyboard::key::Named;
    let rows = [("Voltage", "3.3 V", "here.snxsch", None)];
    let away = iced::Point::new(2.0, WINDOW.height - 2.0);
    for theme in THEMES {
        let ctx = context(
            theme,
            with_parameters(panel(NetParamsTab::Parameters, false, false), &rows),
        );
        let sent = focused_box(&ctx, "Voltage").send(&[key(Named::Escape)]);
        assert!(
            matches!(
                sent.first(),
                Some(PanelMsg::PortNetParams(
                    PortNetParamsMsg::ParameterNameCancelled { name }
                )) if name == "Voltage"
            ),
            "{theme:?}: {sent:?}"
        );
        let sent = focused_box(&ctx, "Voltage").send(&[key(Named::Enter)]);
        assert!(sent.iter().any(is_name_left), "{theme:?}: {sent:?}");
        let mut view = focused_box(&ctx, "Voltage");
        let _ = view.move_to(away);
        let sent = view.send(&press());
        assert!(sent.iter().any(is_name_left), "{theme:?}: {sent:?}");

        let sent = focused_box(&ctx, "3.3 V").send(&[key(Named::Enter)]);
        assert!(sent.iter().any(is_value_left), "{theme:?}: {sent:?}");
        let mut view = focused_box(&ctx, "3.3 V");
        let _ = view.move_to(away);
        let sent = view.send(&press());
        assert!(sent.iter().any(is_value_left), "{theme:?}: {sent:?}");
    }
}

/// Add opens a menu with the Net Parameters directive item, which sends the
/// port's id.
#[test]
fn the_add_menu_offers_a_directive_for_this_port() {
    for theme in THEMES {
        let closed = context(theme, panel(NetParamsTab::All, false, false));
        assert!(
            !has(&texts(&closed), "Net Parameters directive"),
            "{theme:?}"
        );
        let sent = click(&closed, "Add \u{25BE}");
        assert!(
            sent.iter()
                .any(|m| matches!(m, PanelMsg::PortNetParams(PortNetParamsMsg::AddMenuToggled))),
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
