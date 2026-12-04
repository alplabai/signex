//! The left column of the rule editor: the "Severity per rule" header with
//! the Changed-only chip and the name filter, then the rules under their
//! group subheads, each with its severity control.

use iced::widget::{Column, Space, column, container, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_erc::{RuleKind, Severity};
use signex_i18n::{ids, t};
use signex_widgets::chips::{ChipMetrics, chip};
use signex_widgets::{button, raw, text, text_input};

use super::severity_control::{SEVERITY_COL, severity_control};
use super::{RuleEditor, RuleRow, TS, rule_sections, section_heading};
use crate::styles::tokens::{ResolvedTokens, resolve};
use crate::styles::{ChromeMetrics, Radii, Spacing, ti};

const SP: Spacing = Spacing::DEFAULT;
const CM: ChromeMetrics = ChromeMetrics::DEFAULT;

// Graphite sizes at the 12 px body, kept as ratios of the body size.
const FILTER_W: f32 = TS.body * 180.0 / 12.0;
const ROW_H: f32 = TS.body * 28.0 / 12.0;
const DOT: f32 = TS.body * 6.0 / 12.0;
const ICON: f32 = TS.body * 13.0 / 12.0;

/// The header row and the grouped rule list.
pub(super) fn view<M: Clone + 'static>(editor: &RuleEditor<'_, M>) -> Element<'static, M> {
    let tokens = editor.tokens;
    let i18n = editor.i18n;
    let r = resolve(tokens);
    let changed = super::changed_rule_count(editor.severity, editor.shipped);

    let chip_style = crate::styles::chip_style(tokens);
    let changed_chip = chip(
        t!(i18n, ids::DIALOG_RULES_CHANGED_ONLY),
        Some(u32::try_from(changed).unwrap_or(u32::MAX)),
        editor.changed_only,
        chip_style,
        ChipMetrics::from_text_size(TS.body),
        i18n,
        Some((editor.on_changed_only)(!editor.changed_only)),
    );
    let is_page = editor.on_open_rule.is_some();
    let lead: Element<'static, M> = if is_page {
        Space::new().width(Length::Fill).boxed()
    } else {
        container(section_heading(
            i18n,
            ids::DIALOG_RULES_SEVERITY_HEADING,
            tokens,
        ))
        .width(Length::Fill)
        .clip(true)
        .boxed()
    };
    let header = row![lead, changed_chip, filter_field(editor, &r),]
        .spacing(SP.s * 1.5)
        .align_y(Alignment::Center)
        .padding(Padding {
            top: SP.m,
            right: SP.l,
            bottom: SP.s,
            left: SP.l,
        });

    let mut list: Column<Element<'static, M>> = Column::new().padding(Padding {
        top: 0.0,
        right: SP.s * 1.5,
        bottom: SP.m,
        left: SP.s * 1.5,
    });
    let sections = rule_sections(
        editor.severity,
        editor.shipped,
        editor.changed_only,
        editor.filter,
        i18n,
    );
    if sections.is_empty() {
        list = list.push(
            container(
                text(t!(i18n, ids::DIALOG_RULES_NO_MATCH))
                    .size(TS.caption)
                    .color(r.ink3),
            )
            .padding([SP.l, SP.m])
            .boxed(),
        );
    }
    for section in sections {
        list = list.push(
            container(section_heading(
                i18n,
                super::group_heading(section.group),
                tokens,
            ))
            .padding(Padding {
                top: SP.m,
                right: SP.m,
                bottom: SP.xs * 1.5,
                left: SP.m,
            })
            .boxed(),
        );
        for rule_row in section.rows {
            list = list.push(rule_line(editor, &r, rule_row));
        }
    }

    let mut pane = column![header].width(Length::Fill);
    if is_page {
        pane = pane.push(table_head(editor));
    }
    pane.push(list.boxed()).boxed()
}

/// The Rule / Severity head of the page's table (mockup row 148).
fn table_head<M: Clone + 'static>(editor: &RuleEditor<'_, M>) -> Element<'static, M> {
    let tokens = editor.tokens;
    let (fill, edge, ink) = (
        ti(tokens.toolbar_bg),
        ti(tokens.border),
        ti(tokens.text_secondary),
    );
    container(
        row![
            text(t!(editor.i18n, ids::DIALOG_RULES_COLUMN_RULE))
                .size(TS.body)
                .color(ink)
                .width(Length::Fill),
            text(t!(editor.i18n, ids::DIALOG_RULES_COLUMN_SEVERITY))
                .size(TS.body)
                .color(ink)
                .width(SEVERITY_COL),
        ]
        .align_y(Alignment::Center),
    )
    .padding([SP.s, SP.l])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: crate::styles::HAIRLINE,
            color: edge,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// One rule alone, as the editor opened for it shows it.
pub(super) fn one_rule<M: Clone + 'static>(
    editor: &RuleEditor<'_, M>,
    rule: RuleKind,
) -> Element<'static, M> {
    let r = resolve(editor.tokens);
    let current = super::effective_severity(editor.severity, rule);
    row![
        container(rule_name(editor, rule))
            .width(Length::Fill)
            .clip(true),
        control_cell(editor, &r, rule, current),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .height(ROW_H)
    .boxed()
}

/// A rule's name on one line.
fn rule_name<M: 'static>(editor: &RuleEditor<'_, M>, rule: RuleKind) -> Element<'static, M> {
    // raw: the rule names come from signex-erc (#2062).
    text(raw(rule.label().to_string()))
        .size(TS.body)
        .color(ti(editor.tokens.text))
        .wrapping(iced::widget::text::Wrapping::None)
        .boxed()
}

/// The "Filter rules" field: a search glyph and the input on the field fill.
fn filter_field<M: Clone + 'static>(
    editor: &RuleEditor<'_, M>,
    r: &ResolvedTokens,
) -> Element<'static, M> {
    let tokens = editor.tokens;
    let (ink, ink4) = (ti(tokens.text), r.ink4);
    let icon = svg(crate::icons::icon_chrome_search(
        signex_types::theme::ThemeId::GraphiteDark,
    ))
    .width(ICON)
    .height(ICON)
    .style(move |_: &Theme, _| svg::Style {
        color: Some(ink4),
        ..Default::default()
    });
    let input = text_input(
        t!(editor.i18n, ids::DIALOG_RULES_FILTER_PLACEHOLDER),
        editor.filter.to_owned(),
    )
    .on_input(editor.on_filter)
    .padding(Padding::ZERO)
    .size(TS.body)
    .width(Length::Fill)
    .style(move |_: &Theme, _| iced::widget::text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: ink4,
        value: ink,
        selection: Color { a: 0.4, ..ink },
    });
    container(
        row![icon, input]
            .spacing(SP.s * 1.5)
            .align_y(Alignment::Center),
    )
    .padding([0.0, SP.m])
    .width(FILTER_W)
    .height(CM.field)
    .align_y(iced::alignment::Vertical::Center)
    .style(crate::styles::field(tokens, false))
    .boxed()
}

/// One rule: the changed dot, the rule's name and its severity control.
fn rule_line<M: Clone + 'static>(
    editor: &RuleEditor<'_, M>,
    r: &ResolvedTokens,
    rule_row: RuleRow,
) -> Element<'static, M> {
    let accent = ti(editor.tokens.accent);
    let dot_fill = if rule_row.changed {
        accent
    } else {
        Color::TRANSPARENT
    };
    let dot = container(Space::new())
        .width(DOT)
        .height(DOT)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(dot_fill)),
            border: Border {
                radius: (DOT / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    // Clipped to its column: a long name never runs under the control.
    let name = container(rule_name(editor, rule_row.rule))
        .width(Length::Fill)
        .clip(true);
    let name: Element<'static, M> = match editor.on_open_rule {
        Some(open) => button(name)
            .padding(0)
            .width(Length::Fill)
            .on_press(open(rule_row.rule))
            .style(crate::styles::ghost_button(editor.tokens))
            .boxed(),
        None => name.boxed(),
    };
    row![
        dot,
        name,
        control_cell(editor, r, rule_row.rule, rule_row.severity),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .height(ROW_H)
    .padding([0.0, SP.m])
    .boxed()
}

/// A rule's severity control; an on/off-only rule's On / Off comes after
/// its matrix link (mockup row 148).
fn control_cell<M: Clone + 'static>(
    editor: &RuleEditor<'_, M>,
    r: &ResolvedTokens,
    rule: RuleKind,
    current: Severity,
) -> Element<'static, M> {
    let control = severity_control(editor, r, rule, current);
    match super::matrix_link(rule) {
        Some(label) => row![matrix_link(editor, r, label), control]
            .spacing(SP.m)
            .align_y(Alignment::Center)
            .boxed(),
        None => control,
    }
}

/// The words that say the matrix sets a rule's severity: a link to the
/// matrix half where the caller has one, else a caption (the matrix is
/// beside the list).
fn matrix_link<M: Clone + 'static>(
    editor: &RuleEditor<'_, M>,
    r: &ResolvedTokens,
    label: signex_i18n::MessageId,
) -> Element<'static, M> {
    let words = text(t!(editor.i18n, label))
        .size(TS.caption)
        .wrapping(iced::widget::text::Wrapping::None);
    let Some(open) = editor.on_open_matrix.clone() else {
        return words.color(r.ink3).boxed();
    };
    button(words.color(ti(editor.tokens.accent)))
        .padding(0)
        .on_press(open)
        .style(crate::styles::ghost_button(editor.tokens))
        .boxed()
}
