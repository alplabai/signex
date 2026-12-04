//! The data a table is drawn from: columns, cells and rows.

use iced::advanced::widget::Id;
use iced::{Element, Length};
use signex_widgets::Label;

use super::super::metrics::{LIST_ROW_HEIGHT, TABLE_CHILD_INDENT};

/// A column: its header text and its width. The header and every cell of
/// the column share `width`.
pub struct TableColumn<'a> {
    /// The header text, drawn in capitals.
    pub title: Label<'a>,
    /// The column's width. Use [`TableColumn::measured`] for a width the
    /// caller worked out from its content.
    pub width: Length,
}

impl<'a> TableColumn<'a> {
    /// A column of `width`.
    pub fn new(title: impl Into<Label<'a>>, width: Length) -> Self {
        Self {
            title: title.into(),
            width,
        }
    }

    /// A column `px` wide, for a width the caller measured.
    pub fn measured(title: impl Into<Label<'a>>, px: f32) -> Self {
        Self::new(title, Length::Fixed(px))
    }

    /// Sets the width.
    pub fn width(mut self, width: Length) -> Self {
        self.width = width;
        self
    }
}

/// One cell of a row: plain text in the table's body type, or any element
/// (a pill, a link, a dot, a chip, a button, a text input).
pub enum TableCell<'a, M> {
    /// Text in the body type, on one line (or wrapped, in a wrapping row).
    Text(Label<'a>),
    /// An element the caller built. The cell gives it the column's width.
    Element(Element<'a, M>),
}

impl<'a, M> From<Label<'a>> for TableCell<'a, M> {
    fn from(label: Label<'a>) -> Self {
        Self::Text(label)
    }
}

impl<'a, M> From<Element<'a, M>> for TableCell<'a, M> {
    fn from(element: Element<'a, M>) -> Self {
        Self::Element(element)
    }
}

/// A row: one cell per column, whether it is selected, and the messages its
/// presses send. A row may carry child rows, drawn indented under it while
/// `expanded` is set. The caller owns `expanded`; the kit keeps no state.
pub struct TableRow<'a, M> {
    /// One cell per column, in column order.
    pub cells: Vec<TableCell<'a, M>>,
    /// Draws the selected fill and ink.
    pub selected: bool,
    /// Sent when the row is pressed. A row with none draws no hover.
    pub on_press: Option<M>,
    /// This row's height in pixels; the table's row height when `None`.
    pub height: Option<f32>,
    /// Wraps the text cells over several lines. The row is then as tall as
    /// its text needs, never shorter than its height.
    pub wrap: bool,
    /// Rows under this one.
    pub children: Vec<TableRow<'a, M>>,
    /// Whether the children are drawn.
    pub expanded: bool,
    /// Sent when the chevron of a row with children is pressed.
    pub on_toggle: Option<M>,
    /// Names the row in a layout probe.
    pub id: Option<Id>,
    /// Sent when the row is double-clicked.
    pub on_double_click: Option<M>,
}

impl<'a, M> TableRow<'a, M> {
    /// A row of `cells`, not selected, with no messages.
    pub fn new(cells: Vec<TableCell<'a, M>>) -> Self {
        Self {
            cells,
            selected: false,
            on_press: None,
            height: None,
            wrap: false,
            children: Vec::new(),
            expanded: false,
            on_toggle: None,
            id: None,
            on_double_click: None,
        }
    }

    /// A row of text cells.
    pub fn text(labels: Vec<Label<'a>>) -> Self {
        Self::new(labels.into_iter().map(TableCell::Text).collect())
    }

    /// Sets whether the row is selected.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Sets the message a press sends.
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Sets this row's height in pixels.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Sets whether the text cells wrap.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// Sets the child rows.
    pub fn children(mut self, children: Vec<TableRow<'a, M>>) -> Self {
        self.children = children;
        self
    }

    /// Sets whether the child rows are drawn.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// Sets the message the chevron sends.
    pub fn on_toggle(mut self, message: M) -> Self {
        self.on_toggle = Some(message);
        self
    }

    /// Names the row for a layout probe.
    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the message a double click sends.
    pub fn on_double_click(mut self, message: M) -> Self {
        self.on_double_click = Some(message);
        self
    }
}

/// Table-wide options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableSpec {
    /// Height of a row in pixels (a panel keeps its own: 24, 26, 28.8).
    pub row_height: f32,
    /// Draws the header band. Some panels draw none.
    pub show_header: bool,
    /// Indent of a child row, per level, in pixels.
    pub child_indent: f32,
}

impl Default for TableSpec {
    fn default() -> Self {
        Self {
            row_height: LIST_ROW_HEIGHT,
            show_header: true,
            child_indent: TABLE_CHILD_INDENT,
        }
    }
}

impl TableSpec {
    /// Sets the row height.
    pub fn row_height(mut self, row_height: f32) -> Self {
        self.row_height = row_height;
        self
    }

    /// Sets whether the header band is drawn.
    pub fn show_header(mut self, show_header: bool) -> Self {
        self.show_header = show_header;
        self
    }

    /// Sets the indent of a child row.
    pub fn child_indent(mut self, child_indent: f32) -> Self {
        self.child_indent = child_indent;
        self
    }
}
