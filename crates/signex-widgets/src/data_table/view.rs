//! The table's widgets. A body column is one widget column, so its cells
//! share one width; every row has the same height, so the columns line up
//! row by row. The header sits outside the scroller; a content column's
//! header and body are both as wide as one measure of the header and every
//! cell of that column, so they line up too.

use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::scrollable::Direction;
use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, Space, Text, container, scrollable};
use iced::{Background, Color, Element, Length, Padding, Theme, Widget};

use super::{Cell, DataTable, DataTableMetrics, DataTableStyle, TableColumn};
use crate::chips::kind_chip;
use crate::measured_width::MeasuredWidth;
use crate::theme_ext::{ChromeMetrics, HAIRLINE, thin_scrollbar, thin_scrollbar_style};
use crate::{Label, button, text, ui_font};

/// The header band, a rule, then the rows in a vertical scroller.
pub(super) fn table<'a, M: Clone + 'a>(
    table: DataTable<'a, M>,
    style: DataTableStyle,
    metrics: DataTableMetrics,
) -> Element<'a, M> {
    let DataTable { columns, rows } = table;
    let by_column = into_columns(rows, columns.len());
    let mut header: Row<Element<'a, M>> = Row::new();
    let mut body: Row<Element<'a, M>> = Row::new();
    for (column, cells) in columns.into_iter().zip(by_column) {
        let (head, cells) = column_parts(column, cells, style, metrics);
        header = header.push(head);
        body = body.push(cells);
    }
    let band = container(header)
        .width(Length::Fill)
        .style(fill(style.header_fill))
        .boxed();
    let rows = scrollable(body)
        .direction(Direction::Vertical(thin_scrollbar(&ChromeMetrics::DEFAULT)))
        .style(thin_scrollbar_style(style.thumb, style.thumb_hot))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed();
    let whole: Column<Element<'a, M>> = Column::new()
        .push(band)
        .push(hairline(style.line))
        .push(rows)
        .width(Length::Fill)
        .height(Length::Fill);
    whole.boxed()
}

/// The rows' cells regrouped by column, in row order.
fn into_columns<'a, M>(rows: Vec<Vec<Cell<'a, M>>>, width: usize) -> Vec<Vec<Cell<'a, M>>> {
    let mut columns: Vec<Vec<Cell<'a, M>>> =
        (0..width).map(|_| Vec::with_capacity(rows.len())).collect();
    for row in rows {
        for (column, cell) in columns.iter_mut().zip(row) {
            column.push(cell);
        }
    }
    columns
}

/// A column's header cell and its body column, in the column's width.
fn column_parts<'a, M: Clone + 'a>(
    column: TableColumn<'a>,
    cells: Vec<Cell<'a, M>>,
    style: DataTableStyle,
    metrics: DataTableMetrics,
) -> (Element<'a, M>, Element<'a, M>) {
    if let Some(width) = metrics.column_width(column.width) {
        let width = Length::Fixed(width);
        return (
            header_cell(column.header, style, metrics, width),
            body_column(cells, style, metrics, width),
        );
    }
    let head_measure = measure_column(&column.header, &cells, style, metrics);
    let body_measure = measure_column(&column.header, &cells, style, metrics);
    let head = header_cell(column.header, style, metrics, Length::Fill);
    let head: Element<'a, M> = MeasuredWidth::new(head, head_measure).into();
    let body = body_column(cells, style, metrics, Length::Fill);
    let body: Element<'a, M> = MeasuredWidth::new(body, body_measure).into();
    (head, body)
}

/// The header and every cell of a content column stacked: never drawn,
/// only laid out for its natural width. Each box shrinks to its text: a
/// shrinking column lays out filling children at the width of the others,
/// so stacked fill boxes would measure nothing.
fn measure_column<'a, M: Clone + 'a>(
    header: &Label<'a>,
    cells: &[Cell<'a, M>],
    style: DataTableStyle,
    metrics: DataTableMetrics,
) -> Element<'a, M> {
    let first = header_cell(header.clone(), style, metrics, Length::Shrink);
    let mut stack: Column<Element<'a, M>> = Column::new().push(first);
    for cell in cells {
        let content = cell_content(cell.clone(), style, metrics);
        stack = stack.push(frame(content, metrics, Length::Shrink));
    }
    stack.boxed()
}

fn header_cell<'a, M: 'a>(
    label: Label<'a>,
    style: DataTableStyle,
    metrics: DataTableMetrics,
    width: Length,
) -> Element<'a, M> {
    let content = one_line(label, metrics.header_size)
        .font(ui_font::at(Weight::Semibold))
        .color(style.header_ink)
        .boxed();
    frame(content, metrics, width)
}

/// A column's cells, one row height each, with a rule between rows.
fn body_column<'a, M: Clone + 'a>(
    cells: Vec<Cell<'a, M>>,
    style: DataTableStyle,
    metrics: DataTableMetrics,
    width: Length,
) -> Element<'a, M> {
    let mut column: Column<Element<'a, M>> = Column::new().width(width);
    for (i, cell) in cells.into_iter().enumerate() {
        if i > 0 {
            column = column.push(hairline(style.line));
        }
        let content = cell_content(cell, style, metrics);
        column = column.push(frame(content, metrics, Length::Fill));
    }
    column.boxed()
}

fn cell_content<'a, M: Clone + 'a>(
    cell: Cell<'a, M>,
    style: DataTableStyle,
    metrics: DataTableMetrics,
) -> Element<'a, M> {
    match cell {
        Cell::Text(label) => one_line(label, metrics.text_size).color(style.ink).boxed(),
        Cell::Link(label, message) => link(label, message, style, metrics),
        Cell::Pill(label, tone) => kind_chip(label, tone, metrics.chip),
        Cell::Empty => Space::new().boxed(),
    }
}

/// Link text in a bare button: the button's text colour inks it, so the
/// pointer over it switches to the hover ink.
fn link<'a, M: Clone + 'a>(
    label: Label<'a>,
    message: M,
    style: DataTableStyle,
    metrics: DataTableMetrics,
) -> Element<'a, M> {
    let content: Element<'a, M> = one_line(label, metrics.text_size).boxed();
    button(content)
        .padding(Padding::ZERO)
        .on_press(message)
        .style(move |_: &Theme, status: button::Status| {
            let is_hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: None,
                text_color: if is_hovered {
                    style.link_hover
                } else {
                    style.link
                },
                ..button::Style::default()
            }
        })
        .boxed()
}

/// Text on one line that ends in an ellipsis when the column is too narrow.
fn one_line<'a>(label: Label<'a>, size: f32) -> Text<'a, Theme> {
    text(label)
        .size(size)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
}

/// A cell's box: the row height, the side padding, the content centred
/// upright and cut at the box.
fn frame<'a, M: 'a>(
    content: Element<'a, M>,
    metrics: DataTableMetrics,
    width: Length,
) -> Element<'a, M> {
    container(content)
        .width(width)
        .height(metrics.row_height)
        .padding(Padding::from([0.0, metrics.pad_h]))
        .align_y(Vertical::Center)
        .clip(true)
        .boxed()
}

fn hairline<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new().width(Length::Fill).height(HAIRLINE))
        .width(Length::Fill)
        .style(fill(color))
        .boxed()
}

fn fill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}
