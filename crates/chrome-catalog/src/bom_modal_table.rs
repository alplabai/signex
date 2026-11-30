//! The lines of the BOM dialog sample, drawn as the app's BOM table is: the
//! constraint grid's `GridStyle` / `GridMetrics` give the row height, the
//! header fill and title face, the cell padding, the rules and the inks
//! (#2608). A row-number gutter carries each line's flag; the selected line
//! is on the neutral `selected` fill with the `selected` inks (#3245).

use iced::widget::{Column, Row, Space, column, container, row, scrollable};
use iced::{Background, Color, Element, Length, Padding, Theme, Widget};
use signex_i18n::{MessageId, ids};
use signex_types::theme::ThemeTokens;
use signex_widgets::constraint_grid::GridStyle;
use signex_widgets::text;
use signex_widgets::theme_ext::{HAIRLINE, MIN_TEXT_CONTRAST, TypeScale, status_on_selected};

use super::{Flag, Line, sample};
use crate::catalog::Message;
use crate::theme;

const BODY: f32 = TypeScale::DEFAULT.body;
const CAPTION: f32 = TypeScale::DEFAULT.caption;
/// Width of the row-number gutter, as the app's dialog draws it.
const GUTTER_W: f32 = 34.0;
/// Width of the flag edge at the left of a flagged line's gutter.
const FLAG_EDGE: f32 = 4.0;
/// Gap between two columns, where the app draws a resize handle.
const HANDLE_W: f32 = 6.0;
/// Strength of a flagged line's soft tint, as the app mixes it.
const FLAG_FILL_ALPHA: f32 = 0.7;

/// One column of the sample: its catalog title, width and alignment.
struct Col {
    name: MessageId,
    width: f32,
    numeric: bool,
    mono: bool,
}

fn columns() -> [Col; 5] {
    [
        Col {
            name: ids::BOM_COLUMN_DESIGNATOR,
            width: 170.0,
            numeric: false,
            mono: false,
        },
        Col {
            name: ids::BOM_COLUMN_VALUE,
            width: 90.0,
            numeric: false,
            mono: false,
        },
        Col {
            name: ids::BOM_COLUMN_DESCRIPTION,
            width: 220.0,
            numeric: false,
            mono: false,
        },
        Col {
            name: ids::BOM_COLUMN_FOOTPRINT,
            width: 130.0,
            numeric: false,
            mono: true,
        },
        Col {
            name: ids::BOM_COLUMN_QTY,
            width: 50.0,
            numeric: true,
            mono: true,
        },
    ]
}

/// The text of column `idx` on `line`.
fn cell_text(line: &Line, idx: usize) -> String {
    match idx {
        0 => line.designators.clone(),
        1 => line.value.clone(),
        2 => line.description.clone(),
        3 => line.footprint.clone(),
        _ => line.qty.to_string(),
    }
}

/// The grid style the sample lines are drawn in.
pub(super) fn table_style(tokens: &ThemeTokens) -> GridStyle {
    GridStyle::from_tokens(tokens, BODY)
}

fn filled(color: Option<Color>) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: color.map(Background::Color),
        ..container::Style::default()
    }
}

fn align(numeric: bool) -> iced::alignment::Horizontal {
    if numeric {
        iced::alignment::Horizontal::Right
    } else {
        iced::alignment::Horizontal::Left
    }
}

/// Ink of a flag: the warning or error colour.
pub(super) fn flag_ink(tokens: &ThemeTokens, flag: Flag) -> Color {
    match flag {
        Flag::Warning => theme::color(tokens.warning),
        Flag::Error => theme::color(tokens.error),
    }
}

/// Soft fill of a flag: the theme's soft warning or error token, the issue
/// chip's fill.
pub(super) fn flag_soft(tokens: &ThemeTokens, flag: Flag) -> Color {
    let x = &tokens.extended;
    match flag {
        Flag::Warning => x.warn_soft.map(theme::color),
        Flag::Error => x.err_soft.map(theme::color),
    }
    .unwrap_or(Color {
        a: 0.14,
        ..flag_ink(tokens, flag)
    })
}

/// Soft tint of a flagged line: the flag's soft fill at the app's mix.
fn flag_fill(tokens: &ThemeTokens, flag: Flag) -> Color {
    let soft = flag_soft(tokens, flag);
    Color {
        a: soft.a * FLAG_FILL_ALPHA,
        ..soft
    }
}

fn table_width() -> f32 {
    let cols = columns();
    GUTTER_W
        + cols.iter().map(|c| c.width).sum::<f32>()
        + cols.len().saturating_sub(1) as f32 * HANDLE_W
}

/// The header: the grid's fill and title face over its rule, sorted by
/// Designator.
fn header<'a>(style: GridStyle) -> Element<'a, Message> {
    let m = style.metrics();
    let i18n = crate::locale::en_us();
    let cols = columns();
    let n = cols.len();
    let mut heads: Row<Element<'a, Message>> =
        Row::new().push(Space::new().width(GUTTER_W).height(m.row_height).boxed());
    for (idx, col) in cols.into_iter().enumerate() {
        let sorted = idx == 0;
        let ink = if sorted { style.ink } else { style.muted_ink };
        let mut label: Row<Element<'a, Message>> = Row::new()
            .spacing(4.0)
            .align_y(iced::Alignment::Center)
            .push(
                text(i18n.message(col.name, &[]))
                    .size(style.text_size)
                    .font(style.header_font())
                    .color(ink)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .boxed(),
            );
        if sorted {
            label = label.push(
                text(sample("\u{25B2}"))
                    .size(CAPTION)
                    .color(style.accent)
                    .boxed(),
            );
        }
        heads = heads.push(
            container(label)
                .width(col.width)
                .height(m.row_height)
                .padding([0.0, m.pad])
                .align_x(align(col.numeric))
                .align_y(iced::alignment::Vertical::Center)
                .clip(true)
                .boxed(),
        );
        if idx + 1 < n {
            let rule = container(Space::new())
                .width(HAIRLINE)
                .height(Length::Fill)
                .style(filled(Some(style.line)));
            heads = heads.push(
                container(rule)
                    .width(HANDLE_W)
                    .height(m.row_height)
                    .padding([m.pad, 0.0])
                    .align_x(iced::alignment::Horizontal::Center)
                    .boxed(),
            );
        }
    }
    column![
        container(heads)
            .width(Length::Fill)
            .style(filled(Some(style.header_fill))),
        container(Space::new())
            .width(Length::Fill)
            .height(HAIRLINE)
            .style(filled(Some(style.line))),
    ]
    .boxed()
}

/// One line: the gutter (flag edge, line number), the cells, a rule.
fn line<'a>(
    tokens: &ThemeTokens,
    style: GridStyle,
    l: &Line,
    number: usize,
    selected: bool,
) -> Element<'a, Message> {
    let m = style.metrics();
    let inks = if selected { style.on_selected() } else { style };
    let edge = l.flag.map(|f| flag_ink(tokens, f));
    let fill = if selected {
        Some(style.selected)
    } else {
        l.flag.map(|f| flag_fill(tokens, f))
    };
    let number_ink = match (edge, selected) {
        (Some(flag), true) => status_on_selected(flag, tokens, MIN_TEXT_CONTRAST),
        (Some(flag), false) => flag,
        (None, _) => inks.faint_ink,
    };
    let cell_h = m.row_height - HAIRLINE;
    let gutter = row![
        container(Space::new())
            .width(FLAG_EDGE)
            .height(Length::Fill)
            .style(filled(edge)),
        container(
            text(sample(number.to_string()))
                .size(CAPTION)
                .font(style.mono)
                .color(number_ink)
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            right: 4.0,
            ..Padding::ZERO
        })
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Center),
    ]
    .width(GUTTER_W)
    .height(cell_h);

    let cols = columns();
    let n = cols.len();
    let mut cells: Row<Element<'a, Message>> = Row::new().push(gutter.boxed());
    for (idx, col) in cols.into_iter().enumerate() {
        let face = text(sample(cell_text(l, idx)))
            .size(style.text_size)
            .color(inks.ink)
            .wrapping(iced::widget::text::Wrapping::None);
        let face = if col.mono {
            face.font(style.mono)
        } else {
            face
        };
        cells = cells.push(
            container(face)
                .width(col.width)
                .height(cell_h)
                .padding([0.0, m.pad])
                .align_x(align(col.numeric))
                .align_y(iced::alignment::Vertical::Center)
                .clip(true)
                .boxed(),
        );
        if idx + 1 < n {
            cells = cells.push(Space::new().width(HANDLE_W).boxed());
        }
    }
    container(
        column![
            cells,
            container(Space::new())
                .width(Length::Fill)
                .height(HAIRLINE)
                .style(filled(Some(style.line))),
        ]
        .width(Length::Fixed(table_width())),
    )
    .style(filled(fill))
    .boxed()
}

/// The table: the header over the `visible` lines of `lines` (indexes),
/// numbered in display order; `selected` is a line index.
pub(super) fn table<'a>(
    tokens: &ThemeTokens,
    lines: &[Line],
    visible: &[usize],
    selected: Option<usize>,
) -> Element<'a, Message> {
    let style = table_style(tokens);
    let mut body: Column<Element<'a, Message>> = Column::new();
    for (n, &i) in visible.iter().enumerate() {
        if let Some(l) = lines.get(i) {
            body = body.push(line(tokens, style, l, n + 1, selected == Some(i)));
        }
    }
    column![
        header(style),
        scrollable(body.width(Length::Fixed(table_width())))
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .boxed()
}
