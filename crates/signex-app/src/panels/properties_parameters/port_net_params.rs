//! The Net Parameters section of a selected net (#3482): shown for a power
//! port, a net label or a wire of the net. Its All / Parameters / Rules /
//! Classes tabs list the net's name/value parameters (editable on this sheet,
//! read-only from another), and the Net Parameters directives on the net
//! (read-only, each with a Go to action). The Add menu adds a parameter or
//! places a directive. Entries kept for a net that is not on the sheet are
//! listed apart, see [`orphan_parameters_section`].

use super::super::*;
use super::net_params::empty_section_row;
use crate::panels::element_properties::format_value;
use crate::styles::{Spacing, TypeScale};
use iced::Widget;
use signex_i18n::{MessageId, UserText, ids};
use signex_types::schematic::{NetParameter, NetRules, SchematicSheet};
use signex_widgets::focused_escape::FocusedEscape;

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

/// One Net Parameters directive on the net.
#[derive(Debug, Clone, PartialEq)]
pub struct NetParametersRow {
    pub directive: uuid::Uuid,
    pub net_class: Option<String>,
    pub diff_pair_class: Option<String>,
    pub rules: NetRules,
}

/// One name/value parameter of the net, as the project reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterRowView {
    pub name: String,
    pub value: String,
    /// The sheet holding it.
    pub sheet: String,
    /// The sheet whose value wins, when an earlier sheet gives the name.
    pub overridden_by: Option<String>,
    /// Whether this sheet holds it (so it can be edited here).
    pub here: bool,
}

/// The selected net's Net Parameters section; rebuilt with the selection and
/// every edit, keeping the tab, the open Add menu and a name being typed
/// while the same object on the same sheet stays selected.
#[derive(Debug, Clone, PartialEq)]
pub struct PortNetParams {
    /// The sheet the section was built on; a typed name is kept only there.
    pub sheet: Option<std::path::PathBuf>,
    /// The selected object: a power port, a net label or a wire.
    pub owner: uuid::Uuid,
    /// The net it names or lies on.
    pub net: String,
    pub tab: NetParamsTab,
    pub add_open: bool,
    /// The directives on that net on this sheet, in sheet order.
    pub directives: Vec<NetParametersRow>,
    /// The parameters of the net over the project's sheets.
    pub parameters: Vec<ParameterRowView>,
    /// A parameter name being typed: the stored name and the text so far.
    pub name_draft: Option<(String, String)>,
}

/// Parameters kept for a net that is not on this sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrphanNetParameters {
    pub net: String,
    pub rows: Vec<NetParameter>,
}

/// What happened in a net's Net Parameters section, under
/// `PanelMsg::PortNetParams`.
#[derive(Debug, Clone, PartialEq)]
pub enum PortNetParamsMsg {
    TabPicked(NetParamsTab),
    AddMenuToggled,
    /// The Net Parameters directive item of the Add menu, for this object.
    DirectiveAddChosen(uuid::Uuid),
    /// The Parameter item of the Add menu.
    ParameterAddChosen,
    /// A parameter's value, as typed so far.
    ParameterValueTyped {
        name: String,
        value: String,
    },
    /// Enter in a value box, or the box left: its typing run ends.
    ParameterValueLeft,
    /// A parameter's name, as typed so far (a draft until Enter or blur).
    ParameterNameTyped {
        name: String,
        text: String,
    },
    /// Enter in a name box, or the box left: the draft is kept.
    ParameterNameSubmitted {
        name: String,
    },
    /// Esc in a name box: the draft is dropped.
    ParameterNameCancelled {
        name: String,
    },
    ParameterRemoveClicked {
        net: String,
        name: String,
    },
    /// Go to directive, for this directive.
    GoToDirectiveClicked(uuid::Uuid),
}

/// The net the selected object names or lies on, on `sheet`.
pub fn net_of_object(sheet: &SchematicSheet, owner: uuid::Uuid) -> Option<String> {
    if let Some(port) = sheet.symbols.iter().find(|s| s.uuid == owner) {
        return port.is_power.then(|| port.value.clone());
    }
    if let Some(label) = sheet.labels.iter().find(|l| l.uuid == owner) {
        return Some(label.text.clone());
    }
    named_net_of_wire(sheet, owner)
}

/// The name a label or power port gives the net of wire `wire`, as the carry
/// follows it ([`signex_net::sheet_net_members`]), pins or not; `None` for a
/// net nothing names, whose `N$k` renumbers (#3529).
fn named_net_of_wire(sheet: &SchematicSheet, wire: uuid::Uuid) -> Option<String> {
    signex_net::sheet_net_members(sheet)
        .into_iter()
        .find(|net| net.holds_element(wire))
        .map(|net| net.name)
}

impl PortNetParams {
    /// The section of the object `owner` on `active` (file name `here`);
    /// `None` for an object with no net. `sheets` are the project's
    /// sheets root-most first, `active` among them.
    pub fn build(
        active: &SchematicSheet,
        here: &str,
        owner: uuid::Uuid,
        sheets: &[(String, &SchematicSheet)],
    ) -> Option<Self> {
        let net = net_of_object(active, owner)?;
        let netlist = signex_net::build_netlist(active);
        let directives = signex_net::net_parameters(active, &netlist)
            .into_iter()
            .filter(|on| on.net_name == net)
            .map(|on| NetParametersRow {
                directive: on.directive,
                net_class: on.net_class,
                diff_pair_class: on.diff_pair_class,
                rules: on.rules,
            })
            .collect();
        let ordered: Vec<(&str, &SchematicSheet)> =
            sheets.iter().map(|(name, s)| (name.as_str(), *s)).collect();
        let source: Vec<(&str, &SchematicSheet)> = if ordered.iter().any(|(name, _)| *name == here)
        {
            ordered
        } else {
            std::iter::once((here, active)).chain(ordered).collect()
        };
        let parameters = signex_net::net_parameter_rows(&net, here, source)
            .into_iter()
            .map(|row| ParameterRowView {
                here: row.sheet == here,
                name: row.name,
                value: row.value,
                sheet: row.sheet,
                overridden_by: row.overridden_by,
            })
            .collect();
        Some(Self {
            sheet: None,
            owner,
            net,
            tab: NetParamsTab::default(),
            add_open: false,
            directives,
            parameters,
            name_draft: None,
        })
    }

    /// The text of the name box of parameter `name`: the draft while typed.
    fn shown_name<'p>(&'p self, name: &'p str) -> &'p str {
        match &self.name_draft {
            Some((stored, text)) if stored == name => text,
            _ => name,
        }
    }
}

/// The nets of `sheet` that hold parameters and are not on it. A net is on
/// it when a label or power port names it, a pin on it or not.
pub fn orphan_parameters(sheet: &SchematicSheet) -> Vec<OrphanNetParameters> {
    if sheet.net_parameters.is_empty() {
        return Vec::new();
    }
    let nets = signex_net::sheet_net_members(sheet);
    sheet
        .net_parameters
        .iter()
        .filter(|(net, rows)| {
            // A list saved under VCC is on the net shown as " VCC " (#3682).
            !rows.is_empty()
                && !nets
                    .iter()
                    .any(|n| signex_types::schematic::same_net_name(&n.name, net))
        })
        .map(|(net, rows)| OrphanNetParameters {
            net: net.clone(),
            rows: rows.clone(),
        })
        .collect()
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
    let via = (rules.via_diameter_mm.is_some() || rules.via_hole_mm.is_some()).then(|| {
        format!(
            "{} / {}",
            part(rules.via_diameter_mm),
            part(rules.via_hole_mm)
        )
    });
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
    let options = options.into_iter().map(|(tab, label)| {
        (
            tab,
            signex_widgets::Label::from(signex_i18n::t!(i18n, label)),
        )
    });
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

/// A box that sends `on_leave` on Enter and when it loses the focus.
fn input<'a>(
    placeholder: signex_i18n::Localized,
    value: &str,
    on_input: impl Fn(String) -> PanelMsg + 'a,
    on_leave: PanelMsg,
) -> Element<'a, PanelMsg> {
    signex_widgets::text_input(placeholder, value.to_string())
        .on_input(on_input)
        .on_submit(on_leave.clone())
        .on_blur(on_leave)
        .size(TS.body)
        .padding(SP.s)
        .style(crate::panels::form_look::refusable_input_style(None))
        .width(Length::Fill)
        .boxed()
}

/// A parameter of this sheet: its name and value boxes and a Remove button,
/// with a note under them when a sheet nearer the root overrides it. A typed
/// name is kept on Enter or blur; Esc (sent ahead of the blur) drops it.
fn editable_parameter<'a>(
    ctx: &PanelContext,
    panel: &PortNetParams,
    param: &ParameterRowView,
    muted: Color,
) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let name = param.name.clone();
    let typed_name = name.clone();
    let submitted_name = name.clone();
    let cancelled_name = name.clone();
    let typed_value = name.clone();
    let remove = signex_widgets::button(
        text(signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_REMOVE)).size(TS.caption),
    )
    .padding([SP.xs, SP.s])
    .on_press(PanelMsg::PortNetParams(
        PortNetParamsMsg::ParameterRemoveClicked {
            net: panel.net.clone(),
            name: name.clone(),
        },
    ))
    .style(crate::panels::form_look::ghost_button);
    let name_box = input(
        signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_NAME_HINT),
        panel.shown_name(&name),
        move |text| {
            PanelMsg::PortNetParams(PortNetParamsMsg::ParameterNameTyped {
                name: typed_name.clone(),
                text,
            })
        },
        PanelMsg::PortNetParams(PortNetParamsMsg::ParameterNameSubmitted {
            name: submitted_name,
        }),
    );
    let name_box: Element<'a, PanelMsg> = FocusedEscape::new(
        name_box,
        PanelMsg::PortNetParams(PortNetParamsMsg::ParameterNameCancelled {
            name: cancelled_name,
        }),
    )
    .ahead_of_blur()
    .into();
    let value_box = input(
        signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_VALUE_HINT),
        &param.value,
        move |value| {
            PanelMsg::PortNetParams(PortNetParamsMsg::ParameterValueTyped {
                name: typed_value.clone(),
                value,
            })
        },
        PanelMsg::PortNetParams(PortNetParamsMsg::ParameterValueLeft),
    );
    let boxes = row![
        container(name_box).width(Length::FillPortion(2)),
        container(value_box).width(Length::FillPortion(3)),
        remove,
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    let mut cell: Column<Element<'a, PanelMsg>> = Column::new().push(boxes.boxed());
    if let Some(winner) = &param.overridden_by {
        let note = signex_i18n::t!(
            i18n,
            ids::PROPERTIES_NET_PARAMS_OVERRIDDEN,
            "sheet" => winner.as_str()
        );
        cell = cell.push(text(note).size(TS.caption).color(muted).boxed());
    }
    container(cell)
        .padding([SP.xs, PAD_X])
        .width(Length::Fill)
        .boxed()
}

/// A parameter another sheet holds: name and value read-only, with where it
/// comes from (or the sheet overriding it) underneath.
fn read_only_parameter<'a>(
    ctx: &PanelContext,
    param: &ParameterRowView,
    muted: Color,
) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let note = match &param.overridden_by {
        Some(winner) => signex_i18n::t!(
            i18n,
            ids::PROPERTIES_NET_PARAMS_OVERRIDDEN,
            "sheet" => winner.as_str()
        ),
        None => signex_i18n::t!(
            i18n,
            ids::PROPERTIES_NET_PARAMS_FROM,
            "sheet" => param.sheet.as_str()
        ),
    };
    let top = row![
        text(UserText::new(param.name.clone()))
            .size(TS.body)
            .color(muted),
        Space::new().width(Length::Fill),
        text(UserText::new(param.value.clone())).size(TS.body),
    ]
    .spacing(SP.xs)
    .align_y(iced::Alignment::Center);
    let mut cell: Column<Element<'a, PanelMsg>> = Column::new().push(top.boxed());
    cell = cell.push(text(note).size(TS.caption).color(muted).boxed());
    container(cell)
        .padding([SP.xs, PAD_X])
        .width(Length::Fill)
        .boxed()
}

fn parameter_row<'a>(
    ctx: &PanelContext,
    panel: &PortNetParams,
    param: &ParameterRowView,
    muted: Color,
) -> Element<'a, PanelMsg> {
    if param.here {
        editable_parameter(ctx, panel, param, muted)
    } else {
        read_only_parameter(ctx, param, muted)
    }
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
        let item = |label: MessageId, press: PortNetParamsMsg| {
            let button = signex_widgets::button(text(signex_i18n::t!(i18n, label)).size(TS.body))
                .padding([SP.s, SP.l])
                .width(Length::Fill)
                .on_press(PanelMsg::PortNetParams(press))
                .style(crate::panels::form_look::ghost_button);
            container(button)
                .padding([SP.xs, PAD_X])
                .width(Length::Fill)
                .boxed()
        };
        bar = bar.push(item(
            ids::PROPERTIES_NET_PARAMS_PARAMETER,
            PortNetParamsMsg::ParameterAddChosen,
        ));
        bar = bar.push(item(
            ids::PROPERTIES_NET_PARAMS_DIRECTIVE,
            PortNetParamsMsg::DirectiveAddChosen(panel.owner),
        ));
    }
    bar.boxed()
}

/// The body of the Net Parameters section of the selected object `owner`.
pub fn port_net_params_body<'a>(
    ctx: &'a PanelContext,
    owner: uuid::Uuid,
    muted: Color,
    border_c: Color,
) -> Column<Element<'a, PanelMsg>> {
    let fallback;
    let panel = match ctx.port_net_params.as_deref().filter(|p| p.owner == owner) {
        Some(panel) => panel,
        None => {
            fallback = PortNetParams {
                sheet: None,
                owner,
                net: String::new(),
                tab: NetParamsTab::default(),
                add_open: false,
                directives: Vec::new(),
                parameters: Vec::new(),
                name_draft: None,
            };
            &fallback
        }
    };
    let mut body = Column::new().width(Length::Fill).push(tabs(ctx, panel.tab));
    let mut blocks: Vec<Element<'a, PanelMsg>> = Vec::new();
    if matches!(panel.tab, NetParamsTab::All | NetParamsTab::Parameters) {
        for param in &panel.parameters {
            blocks.push(parameter_row(ctx, panel, param, muted));
        }
    }
    if panel.tab != NetParamsTab::Parameters {
        for row_data in &panel.directives {
            let lines = lines_for(panel.tab, row_data);
            // Rules and Classes list only the directives that set one.
            if panel.tab == NetParamsTab::All || !lines.is_empty() {
                blocks.push(directive_block(ctx, row_data, lines, muted));
            }
        }
    }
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

/// The collapsible Net Parameters section of the selected object `owner`.
pub fn net_params_section<'a>(
    ctx: &'a PanelContext,
    owner: uuid::Uuid,
    muted: Color,
    border_c: Color,
) -> Element<'a, PanelMsg> {
    ctx.collapsible(
        "sel_net_params",
        ids::PROPERTIES_SECTION_NET_PARAMS,
        &ctx.collapsed_sections,
        move || port_net_params_body(ctx, owner, muted, border_c),
    )
    .boxed()
}

/// [`net_params_section`] for a net label or wire: only when the object has
/// a net.
pub fn net_params_section_for_net<'a>(
    ctx: &'a PanelContext,
    owner: uuid::Uuid,
    muted: Color,
    border_c: Color,
) -> Option<Element<'a, PanelMsg>> {
    ctx.port_net_params
        .as_deref()
        .filter(|p| p.owner == owner)?;
    Some(net_params_section(ctx, owner, muted, border_c))
}

/// The parameters kept for nets that are not on this sheet, each with its
/// Remove button and an orphan hint; empty when there are none.
pub fn orphan_parameters_section<'a>(
    ctx: &'a PanelContext,
    muted: Color,
) -> Option<Element<'a, PanelMsg>> {
    if ctx.orphan_net_parameters.is_empty() {
        return None;
    }
    let i18n = &ctx.i18n;
    Some(
        ctx.collapsible(
            "sel_orphan_net_params",
            ids::PROPERTIES_NET_PARAMS_ORPHANS,
            &ctx.collapsed_sections,
            move || {
                let mut col = Column::new().width(Length::Fill);
                for orphan in &ctx.orphan_net_parameters {
                    let head = text(UserText::new(orphan.net.clone())).size(TS.body);
                    let hint = text(signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_ORPHAN))
                        .size(TS.caption)
                        .color(muted);
                    let title: Column<Element<'a, PanelMsg>> =
                        Column::new().push(head.boxed()).push(hint.boxed());
                    col = col.push(
                        container(title)
                            .padding([SP.xs, PAD_X])
                            .width(Length::Fill)
                            .boxed(),
                    );
                    for param in &orphan.rows {
                        let remove = signex_widgets::button(
                            text(signex_i18n::t!(i18n, ids::PROPERTIES_NET_PARAMS_REMOVE))
                                .size(TS.caption),
                        )
                        .padding([SP.xs, SP.s])
                        .on_press(PanelMsg::PortNetParams(
                            PortNetParamsMsg::ParameterRemoveClicked {
                                net: orphan.net.clone(),
                                name: param.name.clone(),
                            },
                        ))
                        .style(crate::panels::form_look::ghost_button);
                        col = col.push(
                            container(
                                row![
                                    text(UserText::new(param.name.clone()))
                                        .size(TS.body)
                                        .color(muted),
                                    Space::new().width(Length::Fill),
                                    text(UserText::new(param.value.clone())).size(TS.body),
                                    remove,
                                ]
                                .spacing(SP.s)
                                .align_y(iced::Alignment::Center),
                            )
                            .padding([SP.xs, PAD_X])
                            .width(Length::Fill)
                            .boxed(),
                        );
                    }
                }
                col
            },
        )
        .boxed(),
    )
}
