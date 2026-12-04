//! Drawing the rows of a table: cells, the chevron of a parent, child rows,
//! and the press, double-click and hover of a row.

use iced::widget::text::Wrapping;
use iced::widget::{Row, Space, container, mouse_area};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::row::{TableCell, TableColumn, TableRow, TableSpec};
use super::{ROW_RULE_ID, row_style, table_rule};
use crate::kit::metrics::TABLE_WRAP_PAD_Y;
use crate::kit::table_header::padding as cell_padding;
use crate::styles::TypeScale;
use crate::styles::tokens::resolve;

const TS: TypeScale = TypeScale::DEFAULT;
/// Room the chevron box takes beside the text it leads, beyond its glyph.
const CHEVRON_GAP: f32 = 4.0;

/// Width a chevron (or the blank gutter that keeps its siblings in line)
/// takes at the front of the first cell.
fn chevron_width() -> f32 {
    signex_widgets::chevron::side(TS.caption) + CHEVRON_GAP
}

/// The chevron of a row with children: a quarter turn when `expanded`. A
/// press sends `on_toggle`, and does not press the row under it. Callers
/// that lay a first cell out themselves can use it as a piece.
pub fn row_chevron<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    expanded: bool,
    on_toggle: Option<M>,
) -> Element<'a, M> {
    let glyph = signex_widgets::chevron::chevron(expanded, TS.caption, resolve(tokens).ink4);
    let boxed = container(glyph.boxed())
        .width(Length::Fixed(chevron_width()))
        .boxed();
    match on_toggle {
        Some(message) => mouse_area(boxed)
            .on_press(message)
            .interaction(iced::mouse::Interaction::Pointer)
            .boxed(),
        None => boxed,
    }
}

/// Appends `rows` to `out` with a rule between neighbours, then the children
/// of each expanded row one level deeper.
pub(super) fn push_rows<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    columns: &[TableColumn<'a>],
    rows: Vec<TableRow<'a, M>>,
    depth: usize,
    out: &mut Vec<Element<'a, M>>,
) {
    let gutter = rows.iter().any(|row| !row.children.is_empty());
    for row in rows {
        if !out.is_empty() {
            out.push(table_rule(tokens, ROW_RULE_ID));
        }
        let TableRow {
            cells,
            selected,
            on_press,
            height,
            wrap,
            children,
            expanded,
            on_toggle,
            id,
            on_double_click,
        } = row;
        let row_height = height.unwrap_or(spec.row_height);
        let extent = if wrap {
            Length::Fit.min(row_height)
        } else {
            Length::Fixed(row_height)
        };
        let lead_indent = depth as f32 * spec.child_indent;
        let lead_chevron = if !children.is_empty() {
            Some(row_chevron(tokens, expanded, on_toggle))
        } else if gutter {
            Some(Space::new().width(Length::Fixed(chevron_width())).boxed())
        } else {
            None
        };
        let mut lead = Some((lead_indent, lead_chevron));
        let mut line = Row::<Element<'a, M>>::new()
            .width(Length::Fill)
            .height(extent)
            .align_y(Alignment::Center);
        for (cell, column) in cells.into_iter().zip(columns) {
            line = line.push(cell_element(column.width, cell, wrap, lead.take()));
        }
        let mut content = container(line).width(Length::Fill).height(extent);
        if let Some(id) = id {
            content = content.id(id);
        }
        let mut content = content.boxed();
        if let Some(message) = on_double_click {
            // The area sits inside the button and takes the press first, so
            // it sends the press message itself.
            let mut area = mouse_area(content).on_double_click(message);
            if let Some(press) = on_press.clone() {
                area = area.on_press(press);
            }
            content = area.boxed();
        }
        out.push(
            button(content)
                .padding(0)
                .width(Length::Fill)
                .height(extent)
                .on_press_maybe(on_press)
                .style(row_style(tokens, selected))
                .boxed(),
        );
        if expanded {
            push_rows(tokens, spec, columns, children, depth + 1, out);
        }
    }
}

/// One cell in a container of the column's width. The first cell of a row
/// takes the indent and the chevron (or its gutter) in front of its content.
fn cell_element<'a, M: 'a>(
    width: Length,
    cell: TableCell<'a, M>,
    wrap: bool,
    lead: Option<(f32, Option<Element<'a, M>>)>,
) -> Element<'a, M> {
    let content: Element<'a, M> = match cell {
        TableCell::Text(label) => {
            let body = text(label).size(TS.body);
            if wrap {
                body.wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill)
                    .boxed()
            } else {
                body.wrapping(Wrapping::None).boxed()
            }
        }
        TableCell::Element(element) => element,
    };
    let content = match lead {
        Some((indent, chevron)) if indent > 0.0 || chevron.is_some() => {
            let mut front = Row::<Element<'a, M>>::new().align_y(Alignment::Center);
            if indent > 0.0 {
                front = front.push(Space::new().width(Length::Fixed(indent)).boxed());
            }
            if let Some(chevron) = chevron {
                front = front.push(chevron);
            }
            front.push(content).boxed()
        }
        _ => content,
    };
    let pad = if wrap {
        Padding {
            top: TABLE_WRAP_PAD_Y,
            bottom: TABLE_WRAP_PAD_Y,
            ..cell_padding()
        }
    } else {
        cell_padding()
    };
    container(content).width(width).padding(pad).boxed()
}
