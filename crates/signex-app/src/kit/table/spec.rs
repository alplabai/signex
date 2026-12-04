//! Table-wide options: row height, rules, the row face, insets and gaps,
//! the header and the chevron. The defaults draw the kit table.

use iced::{Alignment, Color, Padding};
use signex_types::theme::ThemeTokens;

use super::super::metrics::{
    LIST_ROW_HEIGHT, TABLE_CHEVRON_GAP, TABLE_CHILD_INDENT, TABLE_HEADER_HEIGHT, TABLE_HEADER_TEXT,
};
use super::super::table_header;
use crate::styles::tokens::resolve;
use crate::styles::{TypeScale, ti};

/// How tall a row is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RowHeight {
    /// Exactly this many pixels (a wrapping row grows past it).
    Fixed(f32),
    /// As tall as the row's content, with no minimum.
    Content,
}

/// Where hairlines go between rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowRules {
    /// A rule between every two drawn rows, children included.
    Between,
    /// No rules between rows.
    None,
    /// A rule between top-level rows only; a parent and its children read
    /// as one block.
    TopLevel,
}

/// The look of a row's fill and ink.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RowFace {
    /// The kit row: the `selected` fill and `selected_ink` when selected, a
    /// hover overlay under the pointer (and while pressed), the small corner.
    Kit,
    /// The kit row's look with corners of `radius`: the `selected` fill and
    /// `selected_ink` when selected, a hover overlay under the pointer (and
    /// while pressed).
    Overlay {
        /// Corner radius of the fill.
        radius: f32,
    },
    /// The `selected` fill when selected, the `hover` token while hovered
    /// (not while pressed), ink always the text token, corners of `radius`.
    Plain {
        /// Corner radius of the fill.
        radius: f32,
    },
    /// The list-row button look: [`RowFace::Plain`] with the small corner.
    MenuItem,
    /// A square row: the `selected` fill and an accent edge `width` wide at
    /// its left when selected; ink always the text token.
    Edge {
        /// Width of the accent edge.
        width: f32,
        /// Paints the `hover` token while hovered.
        hover: bool,
        /// Keeps the edge's room on a row that is not selected, so the
        /// cells never move when the selection does.
        keep_room: bool,
    },
}

/// The chevron in front of a row that folds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChevronSpec {
    /// Text size the chevron box is sized for.
    pub size: f32,
    /// Room between the chevron box and the text after it.
    pub gap: f32,
    /// Ink of the glyph; the `ink4` token when `None`.
    pub ink: Option<Color>,
}

impl Default for ChevronSpec {
    fn default() -> Self {
        Self {
            size: TypeScale::DEFAULT.caption,
            gap: TABLE_CHEVRON_GAP,
            ink: None,
        }
    }
}

impl ChevronSpec {
    /// Width the chevron (or the blank gutter of a sibling) takes.
    pub fn width(&self) -> f32 {
        signex_widgets::chevron::side(self.size) + self.gap
    }
}

/// The look of a header row other than the kit's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderStyle {
    /// Fill of the header band; none when `None`.
    pub band: Option<Color>,
    /// Size of the heading text.
    pub text_size: f32,
    /// Ink of the heading text.
    pub ink: Color,
    /// Draws the heading text in capitals.
    pub upper: bool,
    /// Draws the heading text at medium weight (else the default font).
    pub medium: bool,
    /// Padding inside each heading cell.
    pub padding: Padding,
    /// Height of the header row; as tall as its text and padding when `None`.
    pub height: Option<f32>,
    /// Draws a hairline under the header.
    pub rule: bool,
    /// Room in front of the first heading, so it lines up past a chevron
    /// column the rows carry.
    pub lead: f32,
    /// Padding of the whole header row. `None` lines the headings up with
    /// the cells: the row inset, the row padding and the edge of an
    /// [`RowFace::Edge`] face.
    pub inset: Option<Padding>,
    /// Space between two headings; the table's `column_gap` when `None`.
    pub column_gap: Option<f32>,
    /// Lets a heading wrap onto more lines in a narrow column; it stays on
    /// one line when false.
    pub wrap: bool,
}

impl HeaderStyle {
    /// The kit header's look: capitals at medium weight in `ink3` on the
    /// chrome band, 25 px high, a rule under it.
    pub fn kit(tokens: &ThemeTokens) -> Self {
        Self {
            band: Some(ti(tokens.toolbar_bg)),
            text_size: TABLE_HEADER_TEXT,
            ink: resolve(tokens).ink3,
            upper: true,
            medium: true,
            padding: table_header::padding(),
            height: Some(TABLE_HEADER_HEIGHT),
            rule: true,
            lead: 0.0,
            inset: None,
            column_gap: None,
            wrap: false,
        }
    }
}

/// Which header the table draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TableHeader {
    /// The kit header: [`HeaderStyle::kit`], its side padding taken from the
    /// cell padding so the headings sit over the cell text.
    Kit,
    /// No header.
    Hidden,
    /// A header in the given look.
    Styled(HeaderStyle),
}

/// Table-wide options. The default draws the kit table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableSpec {
    /// Height of a row (a panel keeps its own: 24, 26, 28.8, or content).
    pub row_height: RowHeight,
    /// The header row.
    pub header: TableHeader,
    /// Indent of a child row, per level, in pixels.
    pub child_indent: f32,
    /// Where rules go between rows.
    pub rules: RowRules,
    /// Draws a rule after the last row too.
    pub trailing_rule: bool,
    /// The look of a row's fill and ink.
    pub face: RowFace,
    /// Space between a row's face and the table's edges (the face is drawn
    /// inside it). Zero by default.
    pub row_inset: Padding,
    /// Space inside a row's face around its cells (after an edge). Zero by
    /// default.
    pub row_padding: Padding,
    /// Padding inside each cell; `table_header::padding()` when `None`.
    pub cell_padding: Option<Padding>,
    /// Space between two cells.
    pub column_gap: f32,
    /// Where cells sit across a row taller than they are.
    pub align_y: Alignment,
    /// Size, gap and ink of a row's chevron.
    pub chevron: ChevronSpec,
}

impl Default for TableSpec {
    fn default() -> Self {
        Self {
            row_height: RowHeight::Fixed(LIST_ROW_HEIGHT),
            header: TableHeader::Kit,
            child_indent: TABLE_CHILD_INDENT,
            rules: RowRules::Between,
            trailing_rule: false,
            face: RowFace::Kit,
            row_inset: Padding::ZERO,
            row_padding: Padding::ZERO,
            cell_padding: None,
            column_gap: 0.0,
            align_y: Alignment::Center,
            chevron: ChevronSpec::default(),
        }
    }
}

impl TableSpec {
    /// Sets the row height in pixels.
    pub fn row_height(mut self, row_height: f32) -> Self {
        self.row_height = RowHeight::Fixed(row_height);
        self
    }

    /// Makes every row as tall as its content, with no minimum.
    pub fn content_height(mut self) -> Self {
        self.row_height = RowHeight::Content;
        self
    }

    /// Hides the header (`false`), or brings back the kit header when it
    /// was hidden (`true`; a styled header stays as it is).
    pub fn show_header(mut self, show_header: bool) -> Self {
        if !show_header {
            self.header = TableHeader::Hidden;
        } else if self.header == TableHeader::Hidden {
            self.header = TableHeader::Kit;
        }
        self
    }

    /// Whether a header is drawn.
    pub fn shows_header(&self) -> bool {
        self.header != TableHeader::Hidden
    }

    /// Sets the header.
    pub fn header(mut self, header: TableHeader) -> Self {
        self.header = header;
        self
    }

    /// Sets the indent of a child row.
    pub fn child_indent(mut self, child_indent: f32) -> Self {
        self.child_indent = child_indent;
        self
    }

    /// Sets where rules go between rows.
    pub fn rules(mut self, rules: RowRules) -> Self {
        self.rules = rules;
        self
    }

    /// Sets whether a rule follows the last row.
    pub fn trailing_rule(mut self, trailing_rule: bool) -> Self {
        self.trailing_rule = trailing_rule;
        self
    }

    /// Sets the row face.
    pub fn face(mut self, face: RowFace) -> Self {
        self.face = face;
        self
    }

    /// Sets the space between a row's face and the table's edges.
    pub fn row_inset(mut self, row_inset: Padding) -> Self {
        self.row_inset = row_inset;
        self
    }

    /// Sets the space inside a row's face around its cells.
    pub fn row_padding(mut self, row_padding: Padding) -> Self {
        self.row_padding = row_padding;
        self
    }

    /// Sets the padding inside each cell.
    pub fn cell_padding(mut self, cell_padding: Padding) -> Self {
        self.cell_padding = Some(cell_padding);
        self
    }

    /// Sets the space between two cells.
    pub fn column_gap(mut self, column_gap: f32) -> Self {
        self.column_gap = column_gap;
        self
    }

    /// Sets where cells sit across the row.
    pub fn align_y(mut self, align_y: Alignment) -> Self {
        self.align_y = align_y;
        self
    }

    /// Sets the chevron's size, gap and ink.
    pub fn chevron(mut self, chevron: ChevronSpec) -> Self {
        self.chevron = chevron;
        self
    }

    /// The padding inside each cell, the default filled in.
    pub fn effective_cell_padding(&self) -> Padding {
        self.cell_padding.unwrap_or_else(table_header::padding)
    }

    /// Room an [`RowFace::Edge`] face takes at a row's left; zero for the
    /// other faces, or when the edge keeps no room and the row is not
    /// selected.
    pub fn edge_room(&self, selected: bool) -> f32 {
        match self.face {
            RowFace::Edge {
                width, keep_room, ..
            } if keep_room || selected => width,
            _ => 0.0,
        }
    }
}
