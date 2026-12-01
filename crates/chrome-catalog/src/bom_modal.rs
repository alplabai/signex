//! Bill-of-materials export dialog sample (mockup row 112), built from the
//! `signex-widgets` pieces the app's dialog uses (#2614): the `segmented`
//! switches, the `icon_chip` issue chips, the house `text_input` filter, the
//! Graphite `pick_list` variant picker, and the constraint grid's
//! `GridStyle` / `GridMetrics` for the lines (#2608, `bom_modal_table`). The
//! catalog has no `signex-app` dependency, so the dialog frame is drawn here
//! as the app draws it. Words come from the message catalog; the lines,
//! variant names and project name are fixture data.
//!
//! Three states: issues (an error chip and a warnings chip, flagged and
//! selected lines, the first of the project's two variants), empty (a filter
//! that matches nothing, the second variant, no chip) and many lines (the
//! body scrolls). Static: presses are ignored.

use iced::widget::{Column, Row, Space, column, container, row, svg};
use iced::{Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::theme::{Color as ThemeColor, ThemeTokens};
use signex_widgets::chips::{ChipMetrics, ChipStyle, icon_chip};
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::theme_ext::{ChromeMetrics, HAIRLINE, TypeScale, readable_on};
use signex_widgets::{Label, SegmentedStyle, button, segmented, text, text_input};

use crate::catalog::Message;
use crate::icon::{error_handle, warn_handle, x_handle};
use crate::theme;

#[path = "bom_modal_table.rs"]
mod table;

const BODY: f32 = TypeScale::DEFAULT.body;
const CAPTION: f32 = TypeScale::DEFAULT.caption;
const SECTION: f32 = TypeScale::DEFAULT.section;
const TITLE: f32 = 13.0;
const MODAL_WIDTH: f32 = 1000.0;
const HEADER_HEIGHT: f32 = 28.0;
const SIDEBAR_WIDTH: f32 = 300.0;
const FILTER_W: f32 = 220.0;
const VARIANT_W: f32 = 150.0;
const GROUPING_W: f32 = 236.0;

/// The two variants the sample project defines, after Base.
const VARIANTS: [&str; 2] = ["Production", "Prototype"];

/// Fixture text: sample content, not catalog copy.
fn sample(s: impl Into<String>) -> Label<'static> {
    UserText::new(s.into()).into()
}

fn ext(token: Option<ThemeColor>, fallback: ThemeColor) -> Color {
    theme::color(token.unwrap_or(fallback))
}

fn ignore<V>(_: V) -> Message {
    Message::TreeInteracted
}

/// Which sample state a dialog shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BomState {
    /// Issue chips, flagged and selected lines, a named variant.
    Issues,
    /// A filter that matches no line.
    Empty,
    /// More lines than the body shows.
    ManyLines,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grouping {
    Grouped,
    Ungrouped,
    Flat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Csv,
    Xlsx,
    Html,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Columns,
    Rules,
}

/// The severity a line is flagged with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flag {
    Warning,
    Error,
}

/// One line of the sample table.
struct Line {
    designators: String,
    value: String,
    description: String,
    footprint: String,
    qty: u32,
    flag: Option<Flag>,
}

/// The ten grouped lines of the issues and empty states: two warnings and
/// one error.
fn grouped_lines() -> Vec<Line> {
    let rows = [
        ("BR1, BR2", "SBR1M100", "BRIDGE RECT 1P", "U-DFN3030", 2),
        ("C1, C28, C29, C34…", "10µF", "CAP CER 10UF 10V", "C0603", 5),
        ("C2, C3, C7, C8…", "0.1µF", "CAP CER 0.1UF", "C0603", 35),
        ("C4, C61, C65", "4.7µF", "CAP CER 4.7UF 6.3V", "C0603", 3),
        ("C5, C6", "30pF", "CAP CER 30PF 50V", "C0402", 2),
        ("C9, C10, C11, C12", "12nF", "CAP CER 12NF", "C0402", 4),
        ("C13, C14", "1nF", "CAP CER 1000PF 2KV", "", 2),
        ("C15, C25", "100µF", "CAP ALUM POLY 10V", "WCAP-PHGP", 2),
        ("C16, C52", "10µF", "CAP CER 10UF 10V", "C0805", 2),
        ("C19, C20, C21…", "10µF", "CAP CER 10UF 6.3V", "C0402", 16),
    ];
    let mut lines: Vec<Line> = rows
        .into_iter()
        .map(|(designators, value, description, footprint, qty)| Line {
            designators: designators.to_owned(),
            value: value.to_owned(),
            description: description.to_owned(),
            footprint: footprint.to_owned(),
            qty,
            flag: None,
        })
        .collect();
    lines[1].flag = Some(Flag::Warning);
    lines[6].flag = Some(Flag::Error);
    lines[8].flag = Some(Flag::Warning);
    lines
}

/// Sixty-four ungrouped resistor lines, one flagged.
fn many_lines() -> Vec<Line> {
    const VALUES: [&str; 4] = ["10k", "4.7k", "100R", "1M"];
    (1..=64u32)
        .map(|n| {
            let value = VALUES[n as usize % VALUES.len()];
            Line {
                designators: format!("R{n}"),
                value: value.to_owned(),
                description: format!("RES SMD {value} 1% 1/10W"),
                footprint: "R0603".to_owned(),
                qty: 1,
                flag: (n == 17).then_some(Flag::Warning),
            }
        })
        .collect()
}

/// What one dialog of the sample shows.
struct Sample {
    /// The variant picked; `None` is Base.
    variant: Option<&'static str>,
    grouping: Grouping,
    format: Format,
    filter: &'static str,
    lines: Vec<Line>,
    /// Indexes into `lines` the filter keeps, in display order.
    visible: Vec<usize>,
    selected: Option<usize>,
    height: f32,
}

impl Sample {
    fn of(state: BomState) -> Self {
        match state {
            BomState::Issues => {
                let lines = grouped_lines();
                Sample {
                    variant: Some(VARIANTS[0]),
                    grouping: Grouping::Grouped,
                    format: Format::Csv,
                    filter: "",
                    visible: (0..lines.len()).collect(),
                    lines,
                    selected: Some(3),
                    height: 700.0,
                }
            }
            BomState::Empty => Sample {
                variant: Some(VARIANTS[1]),
                grouping: Grouping::Flat,
                format: Format::Xlsx,
                filter: "TP9",
                lines: grouped_lines(),
                visible: Vec::new(),
                selected: None,
                height: 420.0,
            },
            BomState::ManyLines => {
                let lines = many_lines();
                Sample {
                    variant: None,
                    grouping: Grouping::Ungrouped,
                    format: Format::Html,
                    filter: "",
                    visible: (0..lines.len()).collect(),
                    lines,
                    selected: None,
                    height: 560.0,
                }
            }
        }
    }

    /// The issue chips the toolbar shows: `(flag, count)`, errors first,
    /// counted over the lines on screen. None when nothing is flagged.
    fn chips(&self) -> Vec<(Flag, usize)> {
        let count = |flag: Flag| {
            self.visible
                .iter()
                .filter(|&&i| self.lines.get(i).and_then(|l| l.flag) == Some(flag))
                .count()
        };
        [Flag::Error, Flag::Warning]
            .into_iter()
            .map(|flag| (flag, count(flag)))
            .filter(|(_, n)| *n > 0)
            .collect()
    }
}

/// The segmented-control colours of the dialog, as the app's sidebar draws
/// them.
fn segmented_style(tokens: &ThemeTokens) -> SegmentedStyle {
    let x = &tokens.extended;
    SegmentedStyle::new(
        ext(x.sunken, tokens.selection),
        ext(x.selected_segment.or(x.raised), tokens.panel_bg),
        ext(x.selected_segment_shadow.or(x.shadow), tokens.border),
        ext(x.ink3, tokens.text_secondary),
        ext(x.selected_segment_ink, tokens.text),
        BODY,
    )
    .fill_width(true)
}

fn filled(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// A hairline frame in `color` with corner `radius`.
fn frame(color: Color, radius: f32) -> Border {
    Border {
        width: HAIRLINE,
        radius: radius.into(),
        color,
        ..Border::default()
    }
}

pub(crate) fn view<'a>(tokens: &ThemeTokens, state: BomState) -> Element<'a, Message> {
    let s = Sample::of(state);
    let i18n = crate::locale::en_us();
    let panel_bg = theme::color(tokens.panel_bg);
    let border = theme::color(tokens.border);

    let content = row![
        container(table::table(tokens, &s.lines, &s.visible, s.selected))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(filled(panel_bg)),
        container(Space::new())
            .width(HAIRLINE)
            .height(Length::Fill)
            .style(filled(border)),
        container(sidebar(tokens, &s, i18n))
            .width(Length::Fixed(SIDEBAR_WIDTH))
            .height(Length::Fill)
            .style(filled(panel_bg)),
    ]
    .height(Length::Fill);

    container(
        column![
            title_bar(tokens, i18n),
            toolbar(tokens, &s, i18n),
            content,
            footer(tokens, &s, i18n)
        ]
        .spacing(0)
        .width(Length::Fixed(MODAL_WIDTH))
        .height(Length::Fixed(s.height)),
    )
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(panel_bg)),
        border: frame(border, 8.0),
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.4),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..container::Style::default()
    })
    .clip(true)
    .boxed()
}

/// The title bar: the dialog title, the project file and the close glyph.
fn title_bar<'a>(tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, Message> {
    let ink = theme::color(tokens.text);
    let muted = theme::color(tokens.text_secondary);
    let close_icon = svg(x_handle())
        .width(14)
        .height(14)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        });
    container(
        row![
            text(t!(i18n, ids::DIALOG_TITLE_BOM)).size(TITLE).color(ink),
            Space::new().width(8),
            text(sample("Loratis-SN.snxprj")).size(CAPTION).color(muted),
            Space::new().width(Length::Fill),
            container(close_icon)
                .width(46)
                .height(HEADER_HEIGHT)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        ]
        .align_y(iced::Alignment::Center),
    )
    .height(HEADER_HEIGHT)
    .padding(Padding {
        left: 16.0,
        ..Padding::ZERO
    })
    .style(filled(theme::color(tokens.toolbar_bg)))
    .boxed()
}

/// The filter field: the house text input on the field fill.
fn filter_field<'a>(tokens: &ThemeTokens, s: &Sample, i18n: &I18n) -> Element<'a, Message> {
    let x = &tokens.extended;
    let ink = theme::color(tokens.text);
    let ink4 = ext(x.ink4, tokens.text_secondary);
    let field_fill = ext(x.field, tokens.panel_bg);
    let border = theme::color(tokens.border);
    let input = text_input(t!(i18n, ids::BOM_FILTER_PLACEHOLDER), s.filter)
        .on_input(ignore)
        .padding(Padding::ZERO)
        .size(BODY)
        .width(Length::Fill)
        .style(move |_: &Theme, _| iced::widget::text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: ink4,
            value: ink,
            selection: Color { a: 0.4, ..ink },
        });
    container(input)
        .padding([0.0, 8.0])
        .width(FILTER_W)
        .height(ChromeMetrics::DEFAULT.field)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(field_fill)),
            border: frame(border, 3.0),
            ..container::Style::default()
        })
        .boxed()
}

/// The toolbar: filter, variant picker, grouping switch and issue chips.
fn toolbar<'a>(tokens: &ThemeTokens, s: &Sample, i18n: &I18n) -> Element<'a, Message> {
    let ink4 = ext(tokens.extended.ink4, tokens.text_secondary);
    let base = i18n.message_plain(ids::BOM_VARIANT_BASE, &[]);
    let chosen = s.variant.map_or_else(|| base.clone(), str::to_owned);
    let names: Vec<String> = std::iter::once(base)
        .chain(VARIANTS.iter().map(|v| (*v).to_owned()))
        .collect();
    let variant = iced::widget::pick_list(Some(chosen), names, |name: &String| name.clone())
        .graphite()
        .on_select(ignore)
        .width(VARIANT_W);
    let groupings: [(Grouping, Label<'static>); 3] = [
        (
            Grouping::Grouped,
            t!(i18n, ids::BOM_GROUPING_GROUPED).into(),
        ),
        (
            Grouping::Ungrouped,
            t!(i18n, ids::BOM_GROUPING_UNGROUPED).into(),
        ),
        (Grouping::Flat, t!(i18n, ids::BOM_GROUPING_FLAT).into()),
    ];
    let grouping = container(segmented(
        groupings,
        s.grouping,
        segmented_style(tokens),
        ignore,
    ))
    .width(GROUPING_W);
    let caption = text(t!(i18n, ids::BOM_VARIANT)).size(CAPTION).color(ink4);

    let mut bar: Row<Element<'a, Message>> = Row::new()
        .spacing(8.0)
        .align_y(iced::Alignment::Center)
        .push(filter_field(tokens, s, i18n))
        .push(caption.boxed())
        .push(variant.boxed())
        .push(grouping.boxed())
        .push(Space::new().width(Length::Fill).boxed());
    for (flag, count) in s.chips() {
        bar = bar.push(issue_chip(tokens, i18n, flag, count));
    }
    container(bar)
        .padding([8.0, 12.0])
        .width(Length::Fill)
        .boxed()
}

/// One issue chip, led by its glyph, as the app's toolbar draws it.
fn issue_chip<'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    flag: Flag,
    count: usize,
) -> Element<'a, Message> {
    let (id, glyph) = match flag {
        Flag::Error => (ids::BOM_CHIP_ERRORS, error_handle()),
        Flag::Warning => (ids::BOM_CHIP_WARNINGS, warn_handle()),
    };
    let soft = table::flag_soft(tokens, flag);
    let ink = table::flag_ink(tokens, flag);
    let style = ChipStyle {
        fill: soft,
        edge: Color::TRANSPARENT,
        hover: soft,
        ink,
        on_fill: soft,
        on_ink: ink,
    };
    icon_chip(
        glyph,
        t!(i18n, id, "count" => count),
        None,
        true,
        style,
        ChipMetrics::from_text_size(BODY),
        i18n,
        Some(Message::TreeInteracted),
    )
}

/// An uppercase section heading in the muted ink.
fn section<'a>(tokens: &ThemeTokens, i18n: &I18n, id: MessageId) -> Element<'a, Message> {
    let words = i18n.message_plain(id, &[]);
    let ink3 = ext(tokens.extended.ink3, tokens.text_secondary);
    container(
        text(UserText::new(i18n.upper_for_display(&words)))
            .size(SECTION)
            .color(ink3),
    )
    .padding([6.0, 12.0])
    .boxed()
}

/// The Properties sidebar on its General tab: the not-fitted option and the
/// format.
fn sidebar<'a>(tokens: &ThemeTokens, s: &Sample, i18n: &I18n) -> Element<'a, Message> {
    let ink = theme::color(tokens.text);
    let muted = ext(tokens.extended.ink3, tokens.text_secondary);
    let border = theme::color(tokens.border);
    let tab_labels: [(Tab, Label<'static>); 3] = [
        (Tab::General, t!(i18n, ids::BOM_TAB_GENERAL).into()),
        (Tab::Columns, t!(i18n, ids::BOM_TAB_COLUMNS).into()),
        (Tab::Rules, t!(i18n, ids::BOM_TAB_RULES).into()),
    ];
    let tabs = segmented(tab_labels, Tab::General, segmented_style(tokens), ignore);
    let pip = container(Space::new())
        .width(12)
        .height(12)
        .style(move |_: &Theme| container::Style {
            border: frame(border, 2.0),
            ..container::Style::default()
        });
    let not_fitted = row![
        pip,
        text(t!(i18n, ids::BOM_INCLUDE_NOT_FITTED))
            .size(BODY)
            .color(ink)
            .width(Length::Fill),
    ]
    .spacing(8.0)
    .align_y(iced::Alignment::Center);
    let formats: [(Format, Label<'static>); 3] = [
        (Format::Csv, t!(i18n, ids::BOM_FORMAT_CSV).into()),
        (Format::Xlsx, t!(i18n, ids::BOM_FORMAT_XLSX).into()),
        (Format::Html, t!(i18n, ids::BOM_FORMAT_HTML).into()),
    ];
    let format = row![
        text(t!(i18n, ids::BOM_FORMAT)).size(BODY).color(muted),
        segmented(formats, s.format, segmented_style(tokens), ignore),
    ]
    .spacing(12.0)
    .align_y(iced::Alignment::Center);
    let title = text(t!(i18n, ids::BOM_PROPERTIES)).size(TITLE).color(ink);
    let parts: Column<Element<'a, Message>> = Column::new()
        .push(
            container(title)
                .padding([8.0, 12.0])
                .width(Length::Fill)
                .boxed(),
        )
        .push(container(tabs).padding([0.0, 12.0]).boxed())
        .push(Space::new().height(8).boxed())
        .push(section(tokens, i18n, ids::BOM_SECTION_ITEMS))
        .push(container(not_fitted).padding([4.0, 12.0]).boxed())
        .push(section(tokens, i18n, ids::BOM_SECTION_EXPORT))
        .push(container(format).padding([4.0, 12.0]).boxed());
    parts.boxed()
}

/// A footer button: Cancel on a hairline frame, Export on the accent.
fn footer_button<'a>(
    label: Label<'a>,
    fill: Option<Color>,
    ink: Color,
    edge: Color,
) -> Element<'a, Message> {
    button(text(label).size(BODY).color(ink))
        .padding([5.0, 14.0])
        .on_press(Message::TreeInteracted)
        .style(move |_: &Theme, _| button::Style {
            background: fill.map(Background::Color),
            text_color: ink,
            border: frame(fill.map_or(edge, |_| Color::TRANSPARENT), 3.0),
            ..button::Style::default()
        })
        .boxed()
}

/// The footer: the line and part counts, Cancel and the format-named Export.
fn footer<'a>(tokens: &ThemeTokens, s: &Sample, i18n: &I18n) -> Element<'a, Message> {
    let ink = theme::color(tokens.text);
    let muted = theme::color(tokens.text_secondary);
    let border = theme::color(tokens.border);
    let accent = theme::color(tokens.accent);
    let parts: u64 = s.lines.iter().map(|l| u64::from(l.qty)).sum();
    let status = i18n.message(
        ids::BOM_STATUS_VISIBLE,
        &[
            ("visible", s.visible.len().into()),
            ("total", s.lines.len().into()),
            ("parts", parts.into()),
        ],
    );
    let export = match s.format {
        Format::Csv => ids::BOM_EXPORT_CSV,
        Format::Xlsx => ids::BOM_EXPORT_XLSX,
        Format::Html => ids::BOM_EXPORT_HTML,
    };
    let cancel_label = t!(i18n, ids::DIALOG_BUTTON_CANCEL).into();
    let cancel = footer_button(cancel_label, None, ink, border);
    let on_accent = readable_on(accent);
    let primary = footer_button(t!(i18n, export).into(), Some(accent), on_accent, border);
    container(
        row![
            text(status).size(CAPTION).color(muted),
            Space::new().width(Length::Fill),
            cancel,
            primary,
        ]
        .spacing(8.0)
        .align_y(iced::Alignment::Center),
    )
    .padding([10.0, 14.0])
    .width(Length::Fill)
    .style(filled(theme::color(tokens.toolbar_bg)))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    const STATES: [BomState; 3] = [BomState::Issues, BomState::Empty, BomState::ManyLines];

    /// #2614: every state builds on both Graphite themes.
    #[test]
    fn every_bom_state_builds_on_both_graphite_themes() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            for state in STATES {
                let _ = view(&theme_tokens(id), state);
            }
        }
    }

    /// #2614: the states the audit listed as missing. Issues shows both
    /// chips over flagged lines on the first variant, empty shows no line
    /// and no chip on the second, many lines overflows the body on Base.
    #[test]
    fn the_bom_samples_cover_chips_two_variants_empty_and_many_lines() {
        let issues = Sample::of(BomState::Issues);
        assert_eq!(issues.chips(), [(Flag::Error, 1), (Flag::Warning, 2)]);
        assert_eq!(issues.variant, Some(VARIANTS[0]));
        assert!(issues.selected.is_some());

        let empty = Sample::of(BomState::Empty);
        assert!(empty.visible.is_empty());
        assert!(empty.chips().is_empty());
        assert_eq!(empty.variant, Some(VARIANTS[1]));
        assert!(!empty.filter.is_empty());

        let many = Sample::of(BomState::ManyLines);
        assert!(many.visible.len() > 40);
        assert_eq!(many.chips(), [(Flag::Warning, 1)]);
        assert_eq!(many.variant, None, "Base");
    }

    /// #2608 in the catalog: the sample lines use the constraint grid's
    /// style, as the app's BOM table does.
    #[test]
    fn the_bom_sample_lines_use_the_constraint_grid_style() {
        use signex_widgets::constraint_grid::GridStyle;
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            assert_eq!(table::table_style(&t), GridStyle::from_tokens(&t, BODY));
        }
    }
}
