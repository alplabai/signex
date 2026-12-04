//! The data a table is drawn from: columns, cells, rows and what shows
//! when there are no rows.

use iced::advanced::widget::Id;
use iced::alignment::Horizontal;
use iced::{Color, Element, Length};
use signex_i18n::UserText;
use signex_widgets::Label;

use super::super::empty_state::EmptyState;
use super::spec::RowHeight;

/// A column: its header text, its width, and how its text cells are set.
/// The header and every cell of the column share `width`.
pub struct TableColumn<'a> {
    /// The header text (capitals in the kit header). May be blank.
    pub title: Label<'a>,
    /// The column's width. Use [`TableColumn::measured`] for a width the
    /// caller worked out from its content.
    pub width: Length,
    /// Where the heading and the cells sit across the column.
    pub align: Horizontal,
    /// Size of the column's text cells; the body size when `None`.
    pub text_size: Option<f32>,
    /// Sets the column's text cells in the mono font.
    pub mono: bool,
}

impl<'a> TableColumn<'a> {
    /// A left-aligned column of `width`.
    pub fn new(title: impl Into<Label<'a>>, width: Length) -> Self {
        Self {
            title: title.into(),
            width,
            align: Horizontal::Left,
            text_size: None,
            mono: false,
        }
    }

    /// A column `px` wide, for a width the caller measured.
    pub fn measured(title: impl Into<Label<'a>>, px: f32) -> Self {
        Self::new(title, Length::Fixed(px))
    }

    /// A column with no heading (a glyph or dot column). The heading holds
    /// no text at all, so there is nothing to translate.
    pub fn blank(width: Length) -> Self {
        Self::new(UserText::new(String::new()), width)
    }

    /// Sets the width.
    pub fn width(mut self, width: Length) -> Self {
        self.width = width;
        self
    }

    /// Sets where the heading and the cells sit (right for numbers).
    pub fn align(mut self, align: Horizontal) -> Self {
        self.align = align;
        self
    }

    /// Sets the size of the text cells.
    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = Some(size);
        self
    }

    /// Sets whether the text cells are in the mono font.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }
}

/// One cell of a row: plain text in the column's type, or any element
/// (a pill, a link, a dot, a chip, a button, a text input).
pub enum TableCell<'a, M> {
    /// Text in the column's type, on one line (or wrapped, in a wrapping row).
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

/// A hook that wraps a finished row (a ctrl+click handler, a tooltip).
pub type RowWrap<'a, M> = Box<dyn FnOnce(Element<'a, M>) -> Element<'a, M> + 'a>;

/// A row: one cell per column (or one element across them all), whether it
/// is selected, and the messages its presses send. A row may carry child
/// rows, drawn indented under it while `expanded` is set. The caller owns
/// `expanded` and any hover; the kit keeps no state.
pub struct TableRow<'a, M> {
    /// One cell per column, in column order. Empty in a [`TableRow::full`].
    pub cells: Vec<TableCell<'a, M>>,
    /// An element across every column, in place of the cells. It gets no
    /// cell padding; it does get the indent and the chevron (or its gutter).
    pub full: Option<Element<'a, M>>,
    /// Draws the selected fill and ink.
    pub selected: bool,
    /// Sent when the row is pressed. A row with none draws no hover.
    pub on_press: Option<M>,
    /// This row's height; the table's row height when `None`.
    pub height: Option<RowHeight>,
    /// Wraps the text cells over several lines. The row is then as tall as
    /// its text needs, never shorter than a fixed height.
    pub wrap: bool,
    /// Rows under this one (cell rows or full rows).
    pub children: Vec<TableRow<'a, M>>,
    /// Whether the children are drawn, and which way the chevron points.
    pub expanded: bool,
    /// Draws a chevron on a row with no children (a row that folds
    /// something the table does not draw); `Some(open)`.
    pub chevron: Option<bool>,
    /// Sent when the chevron is pressed. Without it a press on the chevron
    /// presses the row.
    pub on_toggle: Option<M>,
    /// Names the row in a layout probe.
    pub id: Option<Id>,
    /// Sent when the row is double-clicked.
    pub on_double_click: Option<M>,
    /// The row's own ground (an error row's soft fill, an open block's
    /// wash). It lies under the face, so a selected or hovered row shows
    /// the face's fill over it; it shows when the row is neither.
    pub fill: Option<Color>,
    /// Sent when the pointer comes onto the row.
    pub on_enter: Option<M>,
    /// Sent when the pointer leaves the row.
    pub on_exit: Option<M>,
    /// Wraps the finished row element, last of all.
    pub wrap_with: Option<RowWrap<'a, M>>,
}

impl<'a, M> TableRow<'a, M> {
    /// A row of `cells`, not selected, with no messages.
    pub fn new(cells: Vec<TableCell<'a, M>>) -> Self {
        Self {
            cells,
            full: None,
            selected: false,
            on_press: None,
            height: None,
            wrap: false,
            children: Vec::new(),
            expanded: false,
            chevron: None,
            on_toggle: None,
            id: None,
            on_double_click: None,
            fill: None,
            on_enter: None,
            on_exit: None,
            wrap_with: None,
        }
    }

    /// A row of text cells.
    pub fn text(labels: Vec<Label<'a>>) -> Self {
        Self::new(labels.into_iter().map(TableCell::Text).collect())
    }

    /// A row that is one element across every column (a group heading, a
    /// sub-heading, a member row with its own layout).
    pub fn full(element: Element<'a, M>) -> Self {
        let mut row = Self::new(Vec::new());
        row.full = Some(element);
        row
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
        self.height = Some(RowHeight::Fixed(height));
        self
    }

    /// Makes this row as tall as its content, with no minimum.
    pub fn content_height(mut self) -> Self {
        self.height = Some(RowHeight::Content);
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

    /// Draws a chevron, open when `expanded`, on a row with no children.
    pub fn chevron(mut self, expanded: bool) -> Self {
        self.chevron = Some(expanded);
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

    /// Sets the row's own ground.
    pub fn fill(mut self, fill: Color) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Sets the message sent when the pointer comes onto the row.
    pub fn on_enter(mut self, message: M) -> Self {
        self.on_enter = Some(message);
        self
    }

    /// Sets the message sent when the pointer leaves the row.
    pub fn on_exit(mut self, message: M) -> Self {
        self.on_exit = Some(message);
        self
    }

    /// Wraps the finished row element in `wrap`.
    pub fn wrap_with(mut self, wrap: impl FnOnce(Element<'a, M>) -> Element<'a, M> + 'a) -> Self {
        self.wrap_with = Some(Box::new(wrap));
        self
    }

    /// Whether the row draws a chevron.
    pub fn has_chevron(&self) -> bool {
        !self.children.is_empty() || self.chevron.is_some()
    }
}

/// What a table shows in place of its rows when it has none.
pub enum TableEmpty<'a, M> {
    /// The kit empty state.
    State(EmptyState<'a, M>),
    /// An element the caller built (a muted note).
    Note(Element<'a, M>),
}

impl<'a, M> From<EmptyState<'a, M>> for TableEmpty<'a, M> {
    fn from(state: EmptyState<'a, M>) -> Self {
        Self::State(state)
    }
}

impl<'a, M> From<Element<'a, M>> for TableEmpty<'a, M> {
    fn from(note: Element<'a, M>) -> Self {
        Self::Note(note)
    }
}
