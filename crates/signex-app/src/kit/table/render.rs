//! Drawing the rows of a table: cells or a full-width element, the chevron
//! of a row that folds, child rows, rules, and the face, ground, press,
//! double-click and hover of a row.

use iced::widget::text::Wrapping;
use iced::widget::{Row, Space, container, mouse_area};
use iced::{Background, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::face::{face_style, row_edge};
use super::row::{RowWrap, TableCell, TableColumn, TableRow};
use super::spec::{ChevronSpec, RowHeight, RowRules, TableSpec};
use super::{ROW_FILL_ID, ROW_RULE_ID, table_rule};
use crate::kit::metrics::TABLE_WRAP_PAD_Y;
use crate::styles::TypeScale;
use crate::styles::tokens::resolve;

const TS: TypeScale = TypeScale::DEFAULT;

/// The chevron of a row with children: a quarter turn when `expanded`. A
/// press sends `on_toggle`, and does not press the row under it. Callers
/// that lay a first cell out themselves can use it as a piece.
pub fn row_chevron<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    expanded: bool,
    on_toggle: Option<M>,
) -> Element<'a, M> {
    row_chevron_with(tokens, ChevronSpec::default(), expanded, on_toggle)
}

/// [`row_chevron`] at the size, gap and ink of `chevron`.
pub fn row_chevron_with<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    chevron: ChevronSpec,
    expanded: bool,
    on_toggle: Option<M>,
) -> Element<'a, M> {
    let ink = chevron.ink.unwrap_or_else(|| resolve(tokens).ink4);
    let glyph = signex_widgets::chevron::chevron(expanded, chevron.size, ink);
    let boxed = container(glyph.boxed())
        .width(Length::Fixed(chevron.width()))
        .boxed();
    match on_toggle {
        Some(message) => mouse_area(boxed)
            .on_press(message)
            .interaction(iced::mouse::Interaction::Pointer)
            .boxed(),
        None => boxed,
    }
}

/// Appends `rows` to `out` with the rules `spec` asks for, then the
/// children of each expanded row one level deeper.
pub(super) fn push_rows<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    columns: &[TableColumn<'a>],
    rows: Vec<TableRow<'a, M>>,
    depth: usize,
    out: &mut Vec<Element<'a, M>>,
) {
    let gutter = rows.iter().any(TableRow::has_chevron);
    for mut row in rows {
        let rule = match spec.rules {
            RowRules::Between => !out.is_empty(),
            RowRules::None => false,
            RowRules::TopLevel => depth == 0 && !out.is_empty(),
        };
        if rule {
            out.push(table_rule(tokens, ROW_RULE_ID));
        }
        let children = std::mem::take(&mut row.children);
        let open = row.expanded && !children.is_empty();
        let lead = Lead {
            indent: depth as f32 * spec.child_indent,
            parent: !children.is_empty(),
            gutter,
        };
        out.push(draw_row(tokens, spec, columns, row, lead));
        if open {
            push_rows(tokens, spec, columns, children, depth + 1, out);
        }
    }
}

/// What goes in front of a row's first cell.
struct Lead {
    indent: f32,
    /// The row has children, so it draws a chevron.
    parent: bool,
    /// A sibling draws a chevron, so this row keeps its room.
    gutter: bool,
}

/// The height a row lays out at.
fn extent(height: RowHeight, wrap: bool) -> Length {
    match (height, wrap) {
        (RowHeight::Fixed(px), true) => Length::Fit.min(px),
        (RowHeight::Fixed(px), false) => Length::Fixed(px),
        (RowHeight::Content, _) => Length::Shrink,
    }
}

fn draw_row<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    columns: &[TableColumn<'a>],
    row: TableRow<'a, M>,
    lead: Lead,
) -> Element<'a, M> {
    let TableRow {
        cells,
        full,
        selected,
        on_press,
        height,
        wrap,
        children: _,
        expanded,
        chevron,
        on_toggle,
        id,
        on_double_click,
        fill,
        on_enter,
        on_exit,
        wrap_with,
    } = row;
    let extent = extent(height.unwrap_or(spec.row_height), wrap);
    let open = if lead.parent { Some(expanded) } else { chevron };
    let lead_chevron = match open {
        Some(open) => Some(row_chevron_with(tokens, spec.chevron, open, on_toggle)),
        None if lead.gutter => Some(
            Space::new()
                .width(Length::Fixed(spec.chevron.width()))
                .boxed(),
        ),
        None => None,
    };
    let front = (lead.indent, lead_chevron);
    let line = row_line(spec, columns, (cells, full), wrap, front, extent);
    let mut content = container(line).width(Length::Fill).height(extent);
    if let Some(id) = id {
        content = content.id(id);
    }
    let face = in_face(
        tokens,
        spec,
        content.boxed(),
        extent,
        (selected, on_press, on_double_click),
    );
    around(spec, face, fill, (on_enter, on_exit), wrap_with)
}

/// The cells of a row (the first led by the indent and chevron), or its
/// full-width element after them.
fn row_line<'a, M: 'a>(
    spec: &TableSpec,
    columns: &[TableColumn<'a>],
    (cells, full): (Vec<TableCell<'a, M>>, Option<Element<'a, M>>),
    wrap: bool,
    front: (f32, Option<Element<'a, M>>),
    extent: Length,
) -> Row<Element<'a, M>> {
    let line = Row::<Element<'a, M>>::new()
        .width(Length::Fill)
        .height(extent)
        .align_y(spec.align_y);
    if let Some(element) = full {
        return push_lead(line, front.0, front.1).push(element);
    }
    let mut line = line.spacing(spec.column_gap);
    let mut front = Some(front);
    let pad = spec.effective_cell_padding();
    for (cell, column) in cells.into_iter().zip(columns) {
        line = line.push(cell_element(column, cell, wrap, front.take(), pad));
    }
    line
}

/// `content` in the row's padding, behind an edge face's edge, in the face
/// button that presses and double-clicks.
fn in_face<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    mut content: Element<'a, M>,
    extent: Length,
    (selected, on_press, on_double_click): (bool, Option<M>, Option<M>),
) -> Element<'a, M> {
    let padded_y = spec.row_padding.top > 0.0 || spec.row_padding.bottom > 0.0;
    if spec.row_padding != Padding::ZERO {
        content = container(content)
            .width(Length::Fill)
            .padding(spec.row_padding)
            .boxed();
    }
    let edge = spec.edge_room(selected);
    if edge > 0.0 {
        content = Row::<Element<'a, M>>::new()
            .width(Length::Fill)
            .push(row_edge(tokens, edge, selected))
            .push(content)
            .boxed();
    }
    if let Some(message) = on_double_click {
        // The area sits inside the button and takes the press first, so it
        // sends the press message itself.
        let mut area = mouse_area(content).on_double_click(message);
        if let Some(press) = on_press.clone() {
            area = area.on_press(press);
        }
        content = area.boxed();
    }
    let mut face = button(content)
        .padding(0)
        .width(Length::Fill)
        .on_press_maybe(on_press)
        .style(face_style(tokens, spec.face, selected));
    if !padded_y {
        face = face.height(extent);
    }
    face.boxed()
}

/// The finished face on its ground, in the row inset, with the pointer
/// hooks and the caller's wrap.
fn around<'a, M: Clone + 'a>(
    spec: &TableSpec,
    mut whole: Element<'a, M>,
    fill: Option<iced::Color>,
    (on_enter, on_exit): (Option<M>, Option<M>),
    wrap_with: Option<RowWrap<'a, M>>,
) -> Element<'a, M> {
    if let Some(ground) = fill {
        whole = container(whole)
            .id(iced::advanced::widget::Id::new(ROW_FILL_ID))
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(ground)),
                ..container::Style::default()
            })
            .boxed();
    }
    if spec.row_inset != Padding::ZERO {
        whole = container(whole)
            .width(Length::Fill)
            .padding(spec.row_inset)
            .boxed();
    }
    if on_enter.is_some() || on_exit.is_some() {
        let mut area = mouse_area(whole);
        if let Some(enter) = on_enter {
            area = area.on_enter(enter);
        }
        if let Some(exit) = on_exit {
            area = area.on_exit(exit);
        }
        whole = area.boxed();
    }
    match wrap_with {
        Some(wrap) => wrap(whole),
        None => whole,
    }
}

/// `line` with the indent and the chevron (or its gutter) pushed on.
fn push_lead<'a, M: 'a>(
    mut line: Row<Element<'a, M>>,
    indent: f32,
    chevron: Option<Element<'a, M>>,
) -> Row<Element<'a, M>> {
    if indent > 0.0 {
        line = line.push(Space::new().width(Length::Fixed(indent)).boxed());
    }
    if let Some(chevron) = chevron {
        line = line.push(chevron);
    }
    line
}

/// One cell in a container of the column's width. The first cell of a row
/// takes the indent and the chevron (or its gutter) in front of its content.
fn cell_element<'a, M: 'a>(
    column: &TableColumn<'a>,
    cell: TableCell<'a, M>,
    wrap: bool,
    lead: Option<(f32, Option<Element<'a, M>>)>,
    pad: Padding,
) -> Element<'a, M> {
    let content: Element<'a, M> = match cell {
        TableCell::Text(label) => {
            let mut body = text(label).size(column.text_size.unwrap_or(TS.body));
            if column.mono {
                body = body.font(crate::fonts::iced_font_for_family(
                    crate::fonts::CHROME_MONO_FONT,
                ));
            }
            if wrap {
                body.wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill)
                    .align_x(column.align)
                    .boxed()
            } else {
                body.wrapping(Wrapping::None).boxed()
            }
        }
        TableCell::Element(element) => element,
    };
    let content = match lead {
        Some((indent, chevron)) if indent > 0.0 || chevron.is_some() => {
            let front = Row::<Element<'a, M>>::new().align_y(iced::Alignment::Center);
            push_lead(front, indent, chevron).push(content).boxed()
        }
        _ => content,
    };
    let pad = if wrap {
        Padding {
            top: pad.top.max(TABLE_WRAP_PAD_Y),
            bottom: pad.bottom.max(TABLE_WRAP_PAD_Y),
            ..pad
        }
    } else {
        pad
    };
    let mut boxed = container(content).width(column.width).padding(pad);
    if column.align != iced::alignment::Horizontal::Left {
        boxed = boxed.align_x(column.align);
    }
    boxed.boxed()
}
