//! A table with columns pinned at its left and right edges and the columns
//! between them scrolling sideways (mockup row 113's BOM Studio table). The
//! surface hands over three sections, each with its own heading cells,
//! columns and rows, built from the same lines, so a row has one height in
//! all three and they line up. The pinned sections never move; where they
//! meet the scrolled columns they draw a hairline edge with a soft shadow.
//! Nothing scrolled shows through a pinned column because it is never under
//! one: each section has its own place in the row.

use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Color, Element, Length, Radians, Theme, Widget as _, gradient};
use signex_types::theme::ThemeTokens;

use super::{
    HeaderLook, TableColumn, TableEmpty, TableRow, TableSpec, table_header_band_in, table_with,
};
use crate::kit::pane_scroll::pane_scroll_x;
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// Id of the edge beside the left pinned section, for layout probes.
pub const PINNED_LEFT_EDGE_ID: &str = "kit.table.pinned_left_edge";
/// Id of the edge beside the right pinned section, for layout probes.
pub const PINNED_RIGHT_EDGE_ID: &str = "kit.table.pinned_right_edge";
/// Width of the soft shadow beside a pinned section.
pub const PINNED_SHADOW_WIDTH: f32 = 6.0;
/// Width of the hairline edge beside a pinned section.
const PINNED_EDGE_WIDTH: f32 = 1.0;

/// One part of a pinned table: its heading cells, its columns (fixed
/// widths, the heading cells and the cells of every row share them) and its
/// rows.
pub struct PinnedSection<'a, M> {
    /// The heading cells in column order, each as wide as its column.
    pub heads: Vec<Element<'a, M>>,
    pub columns: Vec<TableColumn<'a>>,
    pub rows: Vec<TableRow<'a, M>>,
}

impl<'a, M> PinnedSection<'a, M> {
    pub fn new(
        heads: Vec<Element<'a, M>>,
        columns: Vec<TableColumn<'a>>,
        rows: Vec<TableRow<'a, M>>,
    ) -> Self {
        Self {
            heads,
            columns,
            rows,
        }
    }

    /// The section's width: its fixed column widths added up.
    pub fn width(&self) -> f32 {
        self.columns
            .iter()
            .map(|column| match column.width {
                Length::Fixed(px) => px,
                _ => 0.0,
            })
            .sum()
    }
}

/// The three sections and what shows under them when there are no rows.
pub struct PinnedTable<'a, M> {
    pub left: PinnedSection<'a, M>,
    /// The columns that scroll sideways.
    pub middle: PinnedSection<'a, M>,
    pub right: PinnedSection<'a, M>,
    /// Drawn across the table's width under the headings when no section
    /// has a row.
    pub empty: Element<'a, M>,
}

/// The pinned table drawn as `spec` says (its header setting is ignored:
/// the headings are the sections' own).
pub fn pinned_table<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    table: PinnedTable<'a, M>,
) -> Element<'a, M> {
    let PinnedTable {
        left,
        middle,
        right,
        empty,
    } = table;
    let is_empty = left.rows.is_empty() && middle.rows.is_empty() && right.rows.is_empty();
    let left = section(tokens, spec, left);
    let middle = section(tokens, spec, middle);
    let right = section(tokens, spec, right);
    let line = Row::<Element<'a, M>>::new()
        .width(Length::Fill)
        .align_y(Alignment::Start)
        .push(left)
        .push(edge(tokens, Side::Left))
        .push(pane_scroll_x(tokens, middle).boxed())
        .push(edge(tokens, Side::Right))
        .push(right);
    let mut whole = Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(line.boxed());
    if is_empty {
        whole = whole.push(empty);
    }
    whole.boxed()
}

/// One section: its heading band over its rows, as wide as its columns.
fn section<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    section: PinnedSection<'a, M>,
) -> Element<'a, M> {
    let width = section.width();
    let PinnedSection {
        heads,
        columns,
        rows,
    } = section;
    let band = table_header_band_in(HeaderLook::chrome(tokens), Row::with_children(heads));
    let body = table_with(
        tokens,
        &spec.show_header(false),
        &columns,
        rows,
        TableEmpty::Note(Space::new().boxed()),
    );
    Column::<Element<'a, M>>::new()
        .width(Length::Fixed(width))
        .push(band)
        .push(body)
        .boxed()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

/// The hairline and the soft shadow where a pinned section meets the
/// scrolled columns. The shadow fades away from the pinned section.
fn edge<'a, M: 'a>(tokens: &ThemeTokens, side: Side) -> Element<'a, M> {
    let shadow = resolve(tokens).shadow;
    let clear = Color { a: 0.0, ..shadow };
    let line = ti(tokens.border);
    // Left to right: strongest beside the pinned section, clear toward the
    // scrolled columns.
    let (near, far) = match side {
        Side::Left => (shadow, clear),
        Side::Right => (clear, shadow),
    };
    let fade = gradient::Linear::new(Radians(0.0))
        .add_stop(0.0, near)
        .add_stop(1.0, far);
    let shade = container(Space::new())
        .width(Length::Fixed(PINNED_SHADOW_WIDTH))
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Gradient(fade.into())),
            ..container::Style::default()
        });
    let hairline = container(Space::new())
        .width(Length::Fixed(PINNED_EDGE_WIDTH))
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(line)),
            ..container::Style::default()
        });
    let (first, second): (Element<'a, M>, Element<'a, M>) = match side {
        Side::Left => (hairline.boxed(), shade.boxed()),
        Side::Right => (shade.boxed(), hairline.boxed()),
    };
    let id = match side {
        Side::Left => PINNED_LEFT_EDGE_ID,
        Side::Right => PINNED_RIGHT_EDGE_ID,
    };
    container(Row::<Element<'a, M>>::new().push(first).push(second))
        .id(iced::advanced::widget::Id::new(id))
        .height(Length::Fill)
        .boxed()
}
