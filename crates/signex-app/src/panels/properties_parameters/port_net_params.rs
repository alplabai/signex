//! The Net Parameters section of a power port (#3482): the All / Parameters /
//! Rules / Classes tabs, the Net Parameters directives on the port's net
//! listed read-only with a Go to action each, and the Add menu that places a
//! new one. The Parameters tab is the empty "No Parameters" card until a net
//! carries a name/value parameter list.

use super::super::*;
use super::net_params::empty_section_row;
use crate::panels::element_properties::format_value;
use crate::styles::{Spacing, TypeScale};
use iced::Widget;
use signex_i18n::{MessageId, UserText, ids};
use signex_types::schematic::{NetRules, SchematicSheet};

/// The row inset as the float a padding pair takes.
const PAD_X: f32 = PROPERTY_ROW_PAD_X as f32;

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The tab of the Net Parameters section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetParamsTab {
    #[default]
    All,
    Parameters,
    Rules,
    Classes,
}

/// One Net Parameters directive on the port's net.
#[derive(Debug, Clone, PartialEq)]
pub struct NetParametersRow {
    pub directive: uuid::Uuid,
    pub net_class: Option<String>,
    pub diff_pair_class: Option<String>,
    pub rules: NetRules,
}

/// The selected power port's Net Parameters section; rebuilt with the
/// selection and every edit, keeping the tab and the open Add menu while the
/// same port stays selected.
#[derive(Debug, Clone, PartialEq)]
pub struct PortNetParams {
    pub port: uuid::Uuid,
    /// The net the port names.
    pub net: String,
    pub tab: NetParamsTab,
    pub add_open: bool,
    /// The directives on that net on this sheet, in sheet order.
    pub directives: Vec<NetParametersRow>,
}

/// What happened in a power port's Net Parameters section, under
/// `PanelMsg::PortNetParams`.
#[derive(Debug, Clone, PartialEq)]
pub enum PortNetParamsMsg {
    TabPicked(NetParamsTab),
    AddMenuToggled,
    /// The Net Parameters directive item of the Add menu, for this port.
    DirectiveAddChosen(uuid::Uuid),
    /// Go to directive, for this directive.
    GoToDirectiveClicked(uuid::Uuid),
}

impl PortNetParams {
    /// The section of power port `port` on `sheet`; `None` for any other
    /// object.
    pub fn build(sheet: &SchematicSheet, port: uuid::Uuid) -> Option<Self> {
        let symbol = sheet
            .symbols
            .iter()
            .find(|s| s.uuid == port && s.is_power)?;
        let net = symbol.value.clone();
        let netlist = signex_net::build_netlist(sheet);
        let directives = signex_net::net_parameters(sheet, &netlist)
            .into_iter()
            .filter(|on| on.net_name == net)
            .map(|on| NetParametersRow {
                directive: on.directive,
                net_class: on.net_class,
                diff_pair_class: on.diff_pair_class,
                rules: on.rules,
            })
            .collect();
        Some(Self {
            port,
            net,
            tab: NetParamsTab::default(),
            add_open: false,
            directives,
        })
    }
}

/// One read-only line of a listed directive: label, value, optional unit.
struct Line {
    label: MessageId,
    value: String,
    unit: Option<MessageId>,
}

fn rule_lines(rules: &NetRules) -> Vec<Line> {
    let mm = Some(ids::PANELS_NP_UNIT_MM);
    let part = |v: Option<f64>| v.map_or_else(|| "\u{2013}".to_string(), format_value);
    let via = (rules.via_diameter_mm.is_some() || rules.via_hole_mm.is_some())
        .then(|| format!("{} / {}", part(rules.via_diameter_mm), part(rules.via_hole_mm)));
    [
        (ids::PANELS_NP_WIDTH, rules.width_mm.map(format_value), mm),
        (
            ids::PANELS_NP_CLEARANCE,
            rules.clearance_mm.map(format_value),
            mm,
        ),
        (ids::PANELS_NP_VIA, via, mm),
        (
            ids::PANELS_NP_CURRENT,
            rules.current_a.map(format_value),
            Some(ids::PANELS_NP_UNIT_A),
        ),
    ]
    .into_iter()
    .filter_map(|(label, value, unit)| {
        Some(Line {
            label,
            value: value?,
            unit,
        })
    })
    .collect()
}

fn class_lines(row: &NetParametersRow) -> Vec<Line> {
    [
        (ids::PROPERTIES_NET_CLASS, &row.net_class),
        (ids::PANELS_NP_DIFF_PAIR_CLASS, &row.diff_pair_class),
    ]
    .into_iter()
    .filter_map(|(label, class)| {
        Some(Line {
            label,
            value: class.clone()?,
            unit: None,
        })
    })
    .collect()
}

/// The lines `tab` shows of `row`; All shows rules, then classes.
fn lines_for(tab: NetParamsTab, row: &NetParametersRow) -> Vec<Line> {
    match tab {
        NetParamsTab::Rules => rule_lines(&row.rules),
        NetParamsTab::Classes => class_lines(row),
        NetParamsTab::All => {
            let mut lines = rule_lines(&row.rules);
            lines.extend(class_lines(row));
            lines
        }
        NetParamsTab::Parameters => Vec::new(),
    }
}

fn tabs<'a>(ctx: &PanelContext, current: NetParamsTab) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let options: [(NetParamsTab, MessageId); 4] = [
        (NetParamsTab::All, ids::PROPERTIES_TAB_ALL),
        (NetParamsTab::Parameters, ids::PROPERTIES_TAB_PARAMETERS),
        (NetParamsTab::Rules, ids::PROPERTIES_TAB_RULES),
        (NetParamsTab::Classes, ids::PROPERTIES_TAB_CLASSES),
    ];
    let options = options
        .into_iter()
        .map(|(tab, label)| (tab, signex_widgets::Label::from(signex_i18n::t!(i18n, label))));
    let style = crate::styles::tokens::resolve(&ctx.tokens)
        .segmented(TS.body)
        .fill_width(true);
    let strip = signex_widgets::segmented::segmented(options, current, style, |tab| {
        PanelMsg::PortNetParams(PortNetParamsMsg::TabPicked(tab))
    });
    container(strip)
        .padding([SP.xs, PAD_X])
        .width(Length::Fill)
        .boxed()
}

fn line_row<'a>(ctx: &PanelContext, line: Line, muted: Color) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let mut cells = row![
        text(signex_i18n::t!(i18n, line.label))
            .size(TS.body)
            .color(muted),
        Space::new().width(Length::Fill),
        text(UserText::new(line.value)).size(TS.body),
    ]
    .spacing(SP.xs)
    .align_y(iced::Alignment::Center);
    if let Some(unit) = line.unit {
        cells = cells.push(
            text(signex_i18n::t!(i18n, unit))
                .size(TS.caption)
                .color(muted)
                .boxed(),
        );
    }
    container(cells)
        .padding([SP.xs, PAD_X])
        .width(Length::Fill)
        .boxed()
}

/// A listed directive: its heading with the Go to button, then its lines.
fn directive_block<'a>(
    ctx: &PanelContext,
    row_data: &NetParametersRow,
    lines: Vec<Line>,
    muted: Color,
) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let go_to = signex_widgets::button(
        text(signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_GO_TO)).size(TS.caption),
    )
    .padding([SP.xs, SP.s])
    .on_press(PanelMsg::PortNetParams(
        PortNetParamsMsg::GoToDirectiveClicked(row_data.directive),
    ))
    .style(crate::panels::form_look::ghost_button);
    let heading = container(
        row![
            text(signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_DIRECTIVE)).size(TS.body),
            Space::new().width(Length::Fill),
            go_to,
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center),
    )
    .padding([SP.xs, PAD_X])
    .width(Length::Fill);
    let mut block: Column<Element<'a, PanelMsg>> =
        Column::new().width(Length::Fill).push(heading.boxed());
    for line in lines {
        block = block.push(line_row(ctx, line, muted));
    }
    block.boxed()
}

/// The Add button, and under it the menu while it is open.
fn add_bar<'a>(ctx: &PanelContext, panel: &PortNetParams) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let add = signex_widgets::button(
        text(signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_ADD)).size(TS.body),
    )
    .padding([SP.s, SP.l])
    .on_press(PanelMsg::PortNetParams(PortNetParamsMsg::AddMenuToggled))
    .style(crate::panels::form_look::ghost_button);
    let mut bar: Column<Element<'a, PanelMsg>> = Column::new().width(Length::Fill).push(
        container(row![Space::new().width(Length::Fill), add].align_y(iced::Alignment::Center))
            .padding([SP.s, PAD_X])
            .width(Length::Fill)
            .boxed(),
    );
    if panel.add_open {
        let item = signex_widgets::button(
            text(signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_DIRECTIVE)).size(TS.body),
        )
        .padding([SP.s, SP.l])
        .width(Length::Fill)
        .on_press(PanelMsg::PortNetParams(
            PortNetParamsMsg::DirectiveAddChosen(panel.port),
        ))
        .style(crate::panels::form_look::ghost_button);
        bar = bar.push(
            container(item)
                .padding([SP.xs, PAD_X])
                .width(Length::Fill)
                .boxed(),
        );
    }
    bar.boxed()
}

/// The body of the Net Parameters section of power port `port`.
pub fn port_net_params_body<'a>(
    ctx: &'a PanelContext,
    port: uuid::Uuid,
    muted: Color,
    border_c: Color,
) -> Column<Element<'a, PanelMsg>> {
    let fallback;
    let panel = match ctx.port_net_params.as_deref().filter(|p| p.port == port) {
        Some(panel) => panel,
        None => {
            fallback = PortNetParams {
                port,
                net: String::new(),
                tab: NetParamsTab::default(),
                add_open: false,
                directives: Vec::new(),
            };
            &fallback
        }
    };
    let mut body = Column::new()
        .width(Length::Fill)
        .push(tabs(ctx, panel.tab));
    let blocks: Vec<Element<'a, PanelMsg>> = panel
        .directives
        .iter()
        .filter_map(|row_data| {
            let lines = lines_for(panel.tab, row_data);
            // Rules and Classes list only the directives that set one.
            let listed = panel.tab == NetParamsTab::All || !lines.is_empty();
            let listed = listed && panel.tab != NetParamsTab::Parameters;
            listed.then(|| directive_block(ctx, row_data, lines, muted))
        })
        .collect();
    if blocks.is_empty() {
        body = body.push(empty_section_row(
            signex_i18n::t!(&ctx.i18n, ids::PROPERTIES_NET_NO_PARAMETERS),
            muted,
            border_c,
        ));
    }
    for block in blocks {
        body = body.push(block);
    }
    body.push(add_bar(ctx, panel))
}
