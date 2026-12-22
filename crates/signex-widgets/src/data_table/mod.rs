//! A read-only data table (#4128): a header row over body rows of text,
//! link and pill cells. A column is as wide as its widest cell or a fixed
//! number of body text sizes. Long lists scroll under a header that stays
//! in place.
//!
//! Stateless: the caller owns the rows and maps each link press to a
//! message. Sizes come from the editor's [`TextScale`]
//! ([`DataTableMetrics`]); colours from the theme tokens
//! ([`DataTableStyle`]).

mod view;

use iced::{Color, Element};
use signex_types::theme::ThemeTokens;

use crate::Label;
use crate::chips::{ChipMetrics, ChipTone};
use crate::text_scale::TextScale;
use crate::theme_ext::{accent, accent_text, border_color, ink3, ink4, text_primary, to_color};

/// Height of a header or body row, authored at the 11 px reference base:
/// 24 px at the default 12 px base, the chrome's list and table row.
const ROW_PX_AT_REFERENCE: f32 = 22.0;

/// How wide a column is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColumnWidth {
    /// As wide as the widest of its header and cells, so nothing is cut.
    Content,
    /// A fixed width in body text sizes (ems), so it follows the Text size
    /// preference. Text too long for it ends in an ellipsis.
    Fixed(f32),
}

/// One column: its header text and its width.
#[derive(Debug, Clone)]
pub struct TableColumn<'a> {
    pub header: Label<'a>,
    pub width: ColumnWidth,
}

impl<'a> TableColumn<'a> {
    /// A column as wide as its content.
    pub fn content(header: impl Into<Label<'a>>) -> Self {
        Self {
            header: header.into(),
            width: ColumnWidth::Content,
        }
    }

    /// A column `ems` body text sizes wide.
    pub fn fixed(header: impl Into<Label<'a>>, ems: f32) -> Self {
        Self {
            header: header.into(),
            width: ColumnWidth::Fixed(ems),
        }
    }
}

/// One cell of a body row.
#[derive(Debug, Clone)]
pub enum Cell<'a, M> {
    /// Plain text on one line.
    Text(Label<'a>),
    /// Text in the link colour that sends its message when pressed.
    Link(Label<'a>, M),
    /// A read-only pill (a kind or state tag) in a tone.
    Pill(Label<'a>, ChipTone),
    /// Nothing: a row with fewer cells than columns ends in empty cells.
    Empty,
}

impl<'a, M> Cell<'a, M> {
    pub fn text(label: impl Into<Label<'a>>) -> Self {
        Self::Text(label.into())
    }

    pub fn link(label: impl Into<Label<'a>>, message: M) -> Self {
        Self::Link(label.into(), message)
    }

    pub fn pill(label: impl Into<Label<'a>>, tone: ChipTone) -> Self {
        Self::Pill(label.into(), tone)
    }
}

/// The columns and rows of a table. Every row holds one cell per column:
/// [`DataTable::row`] fills a short row with [`Cell::Empty`] and drops the
/// cells past the last column.
#[derive(Debug, Clone)]
pub struct DataTable<'a, M> {
    columns: Vec<TableColumn<'a>>,
    rows: Vec<Vec<Cell<'a, M>>>,
}

impl<'a, M> DataTable<'a, M> {
    /// A table with `columns` and no rows yet.
    pub fn new(columns: Vec<TableColumn<'a>>) -> Self {
        Self {
            columns,
            rows: Vec::new(),
        }
    }

    /// Append a body row.
    pub fn row(mut self, mut cells: Vec<Cell<'a, M>>) -> Self {
        let width = self.columns.len();
        cells.truncate(width);
        cells.resize_with(width, || Cell::Empty);
        self.rows.push(cells);
        self
    }

    pub fn columns(&self) -> &[TableColumn<'a>] {
        &self.columns
    }

    /// The body rows, each one cell per column.
    pub fn rows(&self) -> &[Vec<Cell<'a, M>>] {
        &self.rows
    }
}

/// Sizes of a table, derived from the editor's text scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataTableMetrics {
    /// The body text size, the unit of a [`ColumnWidth::Fixed`] width.
    pub body: f32,
    /// Size of a body cell's text: the type scale's dense step.
    pub text_size: f32,
    /// Size of a header's text: the type scale's caption step.
    pub header_size: f32,
    /// Height of the header and of each body row.
    pub row_height: f32,
    /// Padding at each side of a cell.
    pub pad_h: f32,
    /// Sizes of a pill cell.
    pub chip: ChipMetrics,
}

impl DataTableMetrics {
    /// Every size from `scale`.
    pub fn from_scale(scale: TextScale) -> Self {
        Self {
            body: scale.base(),
            text_size: scale.type_scale.dense,
            header_size: scale.type_scale.caption,
            row_height: scale.chrome_px(ROW_PX_AT_REFERENCE),
            pad_h: scale.spacing.m,
            chip: ChipMetrics::from_text_size(scale.base()),
        }
    }

    /// The width of a fixed column in px; `None` for a content column.
    pub fn column_width(&self, width: ColumnWidth) -> Option<f32> {
        match width {
            ColumnWidth::Content => None,
            ColumnWidth::Fixed(ems) => Some(ems * self.body),
        }
    }
}

/// Colours of a table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataTableStyle {
    /// Fill of the header band.
    pub header_fill: Color,
    pub header_ink: Color,
    /// Ink of a text cell.
    pub ink: Color,
    /// Ink of a link cell, and while the pointer is over it.
    pub link: Color,
    pub link_hover: Color,
    /// The rule under the header and between rows.
    pub line: Color,
    /// Scrollbar thumb, and while it is hovered or dragged.
    pub thumb: Color,
    pub thumb_hot: Color,
}

impl DataTableStyle {
    /// Colours from the theme; a line token a theme leaves unset falls back
    /// to the border.
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        let ext = &tokens.extended;
        let line = |c: Option<signex_types::theme::Color>| {
            c.map_or_else(|| border_color(tokens), |c| to_color(&c))
        };
        Self {
            header_fill: to_color(&tokens.toolbar_bg),
            header_ink: ink3(tokens),
            ink: text_primary(tokens),
            link: accent_text(tokens),
            link_hover: accent(tokens),
            line: line(ext.line_soft),
            thumb: line(ext.line_strong),
            thumb_hot: ink4(tokens),
        }
    }
}

/// The table, filling the room it is given: the header on top, the rows
/// under it in a vertical scroller. Columns wider than the room are cut at
/// its right edge.
pub fn data_table<'a, M: Clone + 'a>(
    table: DataTable<'a, M>,
    tokens: &ThemeTokens,
    scale: TextScale,
) -> Element<'a, M> {
    view::table(
        table,
        DataTableStyle::from_tokens(tokens),
        DataTableMetrics::from_scale(scale),
    )
}

#[cfg(test)]
mod tests;
