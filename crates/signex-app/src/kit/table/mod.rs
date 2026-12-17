//! A table: a header row, then rows with hover and selection, and an empty
//! state in place of the rows when there are none. The surface lists
//! columns and rows as data. A cell is text or any element, a row can be
//! one element across the columns, wrap, carry child rows, take its own
//! ground and answer a double click or the pointer. [`TableSpec`] sets the
//! row height, rules, face, insets, header and chevron; its default is the
//! kit table, and each panel keeps its own look through it.

use iced::advanced::widget::Id;
use iced::widget::{Column, Row, Space, container};
use iced::{Background, Color, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::theme_ext;

use super::empty_state::empty_state;
use super::metrics::DIVIDER_THICKNESS;
use crate::styles::ti;
use crate::styles::tokens::resolve;

mod face;
mod header;
mod pinned;
mod render;
mod row;
mod spec;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_faces;
#[cfg(test)]
mod tests_options;
#[cfg(test)]
mod tests_pinned;

pub use face::{ROW_EDGE_ID, face_style};
pub use pinned::{
    PINNED_LEFT_EDGE_ID, PINNED_RIGHT_EDGE_ID, PINNED_SHADOW_WIDTH, PinnedSection, PinnedTable,
    pinned_table,
};
pub use render::{row_chevron, row_chevron_with};
pub use row::{RowWrap, TableCell, TableColumn, TableEmpty, TableRow};
pub use spec::{ChevronSpec, HeaderStyle, RowFace, RowHeight, RowRules, TableHeader, TableSpec};

/// Id of the header band, for layout probes.
pub const HEADER_BAND_ID: &str = "kit.table.header_band";
/// Id of the rule under the header band.
pub const HEADER_RULE_ID: &str = "kit.table.header_rule";
/// Id of the divider between two rows.
pub const ROW_RULE_ID: &str = "kit.table.row_rule";
/// Id of the ground under a row that has its own fill, for layout probes.
pub const ROW_FILL_ID: &str = "kit.table.row_fill";

/// The fill of a header band and the colour of the rule under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderLook {
    pub band: Color,
    pub rule: Color,
}

impl HeaderLook {
    /// The mockup `.th`: the chrome fill over a `line-soft` rule.
    pub fn chrome(tokens: &ThemeTokens) -> Self {
        Self {
            band: ti(tokens.toolbar_bg),
            rule: resolve(tokens).line_soft,
        }
    }

    /// The library editor tables (Parameters, Pins, Supply, Sim pins,
    /// Alternate symbols): the `sunken` fill over a rule in the border
    /// colour, which stays visible on Graphite Light where the chrome fill
    /// is nearly the panel's.
    pub fn sunken(tokens: &ThemeTokens) -> Self {
        Self {
            band: resolve(tokens).sunken,
            rule: theme_ext::border_color(tokens),
        }
    }
}

/// A `line-soft` hairline across the full width of the table. It sits
/// outside the cells, so their padding never shortens it.
pub fn table_rule<'a, M: 'a>(tokens: &ThemeTokens, id: &'static str) -> Element<'a, M> {
    hairline(resolve(tokens).line_soft, id)
}

/// A full-width hairline in `color`, carrying the probe id `id`.
fn hairline<'a, M: 'a>(color: Color, id: &'static str) -> Element<'a, M> {
    container(Space::new())
        .id(Id::new(id))
        .width(Length::Fill)
        .height(Length::Fixed(DIVIDER_THICKNESS))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .boxed()
}

/// The header cells in a band that fills the table's width from its left
/// edge, with the header rule under it. The cells carry the padding.
pub fn table_header_band<'a, M: 'a>(
    tokens: &ThemeTokens,
    cells: Row<Element<'a, M>>,
) -> Element<'a, M> {
    table_header_band_in(HeaderLook::chrome(tokens), cells)
}

/// [`table_header_band`] in the colours of `look`.
pub fn table_header_band_in<'a, M: 'a>(
    look: HeaderLook,
    cells: Row<Element<'a, M>>,
) -> Element<'a, M> {
    let fill = look.band;
    let band = container(cells.width(Length::Fill))
        .id(Id::new(HEADER_BAND_ID))
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        });
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(band.boxed())
        .push(hairline(look.rule, HEADER_RULE_ID))
        .boxed()
}

/// The table with the default [`TableSpec`]. `empty` shows under the header
/// when `rows` is empty.
pub fn table<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    columns: &[TableColumn<'a>],
    rows: Vec<TableRow<'a, M>>,
    empty: impl Into<TableEmpty<'a, M>>,
) -> Element<'a, M> {
    table_with(tokens, &TableSpec::default(), columns, rows, empty)
}

/// The table drawn as `spec` says. `empty` (the kit empty state, or a note
/// the caller built) shows under the header (or at the top, when the header
/// is hidden) when `rows` is empty.
pub fn table_with<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    columns: &[TableColumn<'a>],
    rows: Vec<TableRow<'a, M>>,
    empty: impl Into<TableEmpty<'a, M>>,
) -> Element<'a, M> {
    let mut body = Column::<Element<'a, M>>::new().width(Length::Fill);
    if rows.is_empty() {
        body = body.push(match empty.into() {
            TableEmpty::State(state) => empty_state(tokens, state),
            TableEmpty::Note(note) => note,
        });
    }
    let mut drawn = Vec::new();
    render::push_rows(tokens, spec, columns, rows, 0, &mut drawn);
    if spec.trailing_rule && !drawn.is_empty() {
        drawn.push(table_rule(tokens, ROW_RULE_ID));
    }
    for element in drawn {
        body = body.push(element);
    }
    let mut whole = Column::<Element<'a, M>>::new().width(Length::Fill);
    if let Some(head) = header::header(tokens, spec, columns) {
        whole = whole.push(head);
    }
    whole.push(body.boxed()).boxed()
}
