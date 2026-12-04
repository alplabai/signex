//! A table: the kit header row, then rows with hover and selection, and an
//! empty state in place of the rows when there are none. The surface lists
//! columns and rows as data. A cell is text or any element, a row can wrap,
//! carry child rows and answer a double click, and [`TableSpec`] sets the row
//! height and whether the header shows.

use iced::advanced::widget::Id;
use iced::widget::{Column, Row, Space, container};
use iced::{Background, Border, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::button;

use super::empty_state::{EmptyState, empty_state};
use super::metrics::DIVIDER_THICKNESS;
use super::table_header::table_header_sized;
use crate::styles::radii::Radii;
use crate::styles::ti;
use crate::styles::tokens::{Overlay, overlay, resolve};

mod render;
mod row;
#[cfg(test)]
mod tests;

pub use render::row_chevron;
pub use row::{TableCell, TableColumn, TableRow, TableSpec};

/// Id of the header band, for layout probes.
pub const HEADER_BAND_ID: &str = "kit.table.header_band";
/// Id of the rule under the header band.
pub const HEADER_RULE_ID: &str = "kit.table.header_rule";
/// Id of the divider between two rows.
pub const ROW_RULE_ID: &str = "kit.table.row_rule";

/// A `line-soft` hairline across the full width of the table. It sits
/// outside the cells, so their padding never shortens it.
pub fn table_rule<'a, M: 'a>(tokens: &ThemeTokens, id: &'static str) -> Element<'a, M> {
    let rule = resolve(tokens).line_soft;
    container(Space::new())
        .id(Id::new(id))
        .width(Length::Fill)
        .height(Length::Fixed(DIVIDER_THICKNESS))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(rule)),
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
    let chrome = ti(tokens.toolbar_bg);
    let band = container(cells.width(Length::Fill))
        .id(Id::new(HEADER_BAND_ID))
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(chrome)),
            ..container::Style::default()
        });
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(band.boxed())
        .push(table_rule(tokens, HEADER_RULE_ID))
        .boxed()
}

/// Fill and ink of a row: the `selected` token pair when selected, a hover
/// overlay while the pointer is over it, nothing otherwise.
fn row_style(
    tokens: &ThemeTokens,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let ink = ti(tokens.text);
    let hover = overlay(tokens, Overlay::Hover);
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if selected {
            Some(r.selected)
        } else if hovered {
            Some(hover)
        } else {
            None
        };
        button::Style {
            background: fill.map(Background::Color),
            text_color: if selected { r.selected_ink } else { ink },
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The table with the default [`TableSpec`]. `empty` shows under the header
/// when `rows` is empty.
pub fn table<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    columns: &[TableColumn<'a>],
    rows: Vec<TableRow<'a, M>>,
    empty: EmptyState<'a, M>,
) -> Element<'a, M> {
    table_with(tokens, &TableSpec::default(), columns, rows, empty)
}

/// The table drawn as `spec` says. `empty` shows under the header (or at the
/// top, when the header is hidden) when `rows` is empty.
pub fn table_with<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    columns: &[TableColumn<'a>],
    rows: Vec<TableRow<'a, M>>,
    empty: EmptyState<'a, M>,
) -> Element<'a, M> {
    let mut body = Column::<Element<'a, M>>::new().width(Length::Fill);
    if rows.is_empty() {
        body = body.push(empty_state(tokens, empty));
    }
    let mut drawn = Vec::new();
    render::push_rows(tokens, spec, columns, rows, 0, &mut drawn);
    for element in drawn {
        body = body.push(element);
    }
    let mut whole = Column::<Element<'a, M>>::new().width(Length::Fill);
    if spec.show_header {
        let mut head = Row::<Element<'a, M>>::new();
        for column in columns {
            head = head.push(table_header_sized(
                tokens,
                column.title.clone(),
                column.width,
            ));
        }
        whole = whole.push(table_header_band(tokens, head));
    }
    whole.push(body.boxed()).boxed()
}
