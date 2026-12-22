use iced::advanced::layout::Limits;
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::{Tree, Widget as _};
use iced::advanced::{Layout, Shell};
use iced::mouse::{self, Cursor};
use iced::window::{self, Headless};
use iced::{Event, Point, Rectangle, Size};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::test_renderer::software_renderer;
use crate::theme_ext::HAIRLINE;

const BODY: f32 = 12.0;
const ROOM: Size = Size::new(400.0, 200.0);
/// Children of the table's column: the header band, the rule, the scroller.
const HEADER: usize = 0;
const ROWS: usize = 2;

/// Fixture text for the tests.
fn sample(text: &str) -> Label<'static> {
    Label::from(UserText::new(text.to_owned()))
}

fn metrics() -> DataTableMetrics {
    DataTableMetrics::from_scale(TextScale::from_base(BODY))
}

/// The top of body row `i` in the table: under the header and its rule,
/// each row one row height and a rule.
fn row_top(i: usize) -> f32 {
    let m = metrics();
    m.row_height + HAIRLINE + i as f32 * (m.row_height + HAIRLINE)
}

/// A point a little inside the left edge of a cell that starts at `left`,
/// half way down body row `i` as the table first lays it out.
fn in_row(left: f32, i: usize) -> Point {
    Point::new(
        left + metrics().pad_h + 2.0,
        row_top(i) + metrics().row_height / 2.0,
    )
}

/// A table laid out headless in [`ROOM`] with the app's faces.
struct Laid {
    element: Element<'static, u8>,
    tree: Tree,
    renderer: iced::Renderer,
}

impl Laid {
    fn new(table: DataTable<'static, u8>) -> Self {
        let renderer = software_renderer(BODY);
        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let mut element = data_table(table, &tokens, TextScale::from_base(BODY));
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        element.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, ROOM));
        Self {
            element,
            tree,
            renderer,
        }
    }

    /// Left edge and width of each header cell.
    fn header_cells(&self) -> Vec<(f32, f32)> {
        let row = &self.tree.children[HEADER].children[0];
        row.children
            .iter()
            .map(|c| (c.translation.x, c.size.width))
            .collect()
    }

    /// Left edge and width of each body column.
    fn body_columns(&self) -> Vec<(f32, f32)> {
        let row = &self.tree.children[ROWS].children[0];
        row.children
            .iter()
            .map(|c| (c.translation.x, c.size.width))
            .collect()
    }

    /// One event at `at`; the messages it sent.
    fn send(&mut self, event: Event, at: Point) -> Vec<u8> {
        let layout = Layout::new(self.tree.size);
        let viewport = Rectangle::with_size(ROOM);
        let mut messages = Bus::new();
        {
            let mut shell = Shell::new(&Headless, Waker::noop(), &mut messages);
            self.element.update(
                &mut self.tree,
                &event,
                layout,
                Cursor::Available(at),
                &self.renderer,
                &mut shell,
                &viewport,
            );
        }
        messages.drain().map(|(message, _)| message).collect()
    }

    /// Press and release the left button at `at`, one shell per event as
    /// the runtime does.
    fn click(&mut self, at: Point) -> Vec<u8> {
        let mut sent = self.send(
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            at,
        );
        sent.extend(self.send(
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            at,
        ));
        sent
    }

    /// Turn the wheel at `at` by `px` pixels towards the end of the list,
    /// then draw the next frame as the runtime does: the scroller takes up
    /// a new offset only on a redraw.
    fn scroll_down(&mut self, px: f32, at: Point) {
        let delta = mouse::ScrollDelta::Pixels { x: 0.0, y: -px };
        self.send(Event::Mouse(mouse::Event::WheelScrolled { delta }), at);
        let frame = window::Event::RedrawRequested(std::time::Instant::now());
        self.send(Event::Window(frame), at);
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn metrics_follow_the_text_scale() {
    let m = metrics();
    assert!(close(m.row_height, 24.0), "the chrome's 24 px table row");
    let scale = TextScale::from_base(BODY);
    assert_eq!(m.text_size, scale.type_scale.dense);
    assert_eq!(m.header_size, scale.type_scale.caption);
    assert_eq!(m.pad_h, scale.spacing.m);
    let large = DataTableMetrics::from_scale(TextScale::from_base(18.0));
    assert!(close(large.row_height, m.row_height * 1.5));
    assert!(close(large.pad_h, m.pad_h * 1.5));
    assert_eq!(m.column_width(ColumnWidth::Fixed(10.0)), Some(120.0));
    assert_eq!(m.column_width(ColumnWidth::Content), None);
}

#[test]
fn colours_come_from_the_theme_tokens() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let s = DataTableStyle::from_tokens(&tokens);
        assert_eq!(s.link, crate::theme_ext::accent_text(&tokens), "{id:?}");
        assert_eq!(s.ink, crate::theme_ext::text_primary(&tokens), "{id:?}");
        assert_eq!(s.header_ink, crate::theme_ext::ink3(&tokens), "{id:?}");
        assert_eq!(
            s.header_fill,
            crate::theme_ext::to_color(&tokens.toolbar_bg)
        );
        assert_ne!(s.link, s.ink, "{id:?}: a link reads apart from text");
    }
}

#[test]
fn a_row_holds_one_cell_per_column() {
    let table = DataTable::<u8>::new(vec![
        TableColumn::content(sample("Pin")),
        TableColumn::content(sample("Net")),
    ])
    .row(vec![Cell::text(sample("1"))])
    .row(vec![
        Cell::text(sample("2")),
        Cell::link(sample("GND"), 2),
        Cell::text(sample("extra")),
    ]);
    let widths: Vec<usize> = table.rows().iter().map(Vec::len).collect();
    assert_eq!(widths, [2, 2]);
    assert!(matches!(table.rows()[0][1], Cell::Empty));
    assert!(matches!(table.rows()[1][1], Cell::Link(_, 2)));
}

/// Header cells and body columns take the given widths, side by side; the
/// header and each row are one row height, a rule between rows.
#[test]
fn fixed_columns_lay_out_at_their_widths_in_header_and_rows() {
    let mut table = DataTable::new(vec![
        TableColumn::fixed(sample("Pin"), 10.0),
        TableColumn::fixed(sample("Net"), 5.0),
    ]);
    for i in 0..3 {
        table = table.row(vec![Cell::text(sample("1")), Cell::link(sample("GND"), i)]);
    }
    let laid = Laid::new(table);
    let expected = [(0.0, 120.0), (120.0, 60.0)];
    assert_eq!(laid.header_cells(), expected);
    assert_eq!(laid.body_columns(), expected);

    let m = metrics();
    let header = &laid.tree.children[HEADER].children[0].children[0];
    assert!(close(header.size.height, m.row_height));
    // The first body column: row, rule, row, rule, row.
    let column = &laid.tree.children[ROWS].children[0].children[0];
    assert_eq!(column.children.len(), 5);
    for (i, cell) in column.children.iter().step_by(2).enumerate() {
        assert!(close(cell.size.height, m.row_height), "row {i}");
        let top = i as f32 * (m.row_height + HAIRLINE);
        assert!(close(cell.translation.y, top), "row {i}");
    }
}

/// Negative copy: a fixed column keeps its width under text far longer
/// than it; the text is cut, not the layout.
#[test]
fn a_fixed_column_does_not_grow_with_long_text() {
    let table = DataTable::<u8>::new(vec![
        TableColumn::fixed(sample("Net"), 5.0),
        TableColumn::fixed(sample("Pin"), 4.0),
    ])
    .row(vec![
        Cell::text(sample("A_NET_NAME_FAR_LONGER_THAN_ITS_COLUMN")),
        Cell::text(sample("1")),
    ]);
    let laid = Laid::new(table);
    let expected = [(0.0, 60.0), (60.0, 48.0)];
    assert_eq!(laid.header_cells(), expected);
    assert_eq!(laid.body_columns(), expected);
}

/// A content column is as wide as its widest cell, the header included, in
/// the header and the rows alike, so the next column starts at one x.
#[test]
fn a_content_column_is_as_wide_as_its_widest_cell_in_header_and_rows() {
    let table = |cells: &[&str]| {
        let mut table = DataTable::<u8>::new(vec![
            TableColumn::content(sample("Net")),
            TableColumn::fixed(sample("Pin"), 4.0),
        ]);
        for cell in cells {
            table = table.row(vec![Cell::text(sample(cell)), Cell::text(sample("1"))]);
        }
        Laid::new(table)
    };
    let narrow = table(&["A", "B"]);
    let wide = table(&["A", "VBUS_SENSE_FILTERED"]);
    for laid in [&narrow, &wide] {
        let cells = laid.header_cells();
        assert_eq!(cells, laid.body_columns());
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[1].0, cells[0].1, "the next column starts at its end");
    }
    let narrow_width = narrow.header_cells()[0].1;
    let wide_width = wide.header_cells()[0].1;
    assert!(wide_width > narrow_width, "{wide_width} > {narrow_width}");
    assert!(
        narrow_width >= 2.0 * metrics().pad_h,
        "the header holds the column"
    );
}

#[test]
fn a_link_cell_sends_its_message_on_press() {
    let table = DataTable::new(vec![
        TableColumn::fixed(sample("Net"), 8.0),
        TableColumn::fixed(sample("Pin"), 8.0),
    ])
    .row(vec![
        Cell::link(sample("VBUS"), 7),
        Cell::text(sample("VBUS")),
    ])
    .row(vec![
        Cell::link(sample("GND"), 8),
        Cell::text(sample("GND")),
    ]);
    let mut laid = Laid::new(table);
    assert_eq!(laid.click(in_row(0.0, 0)), vec![7]);
    assert_eq!(laid.click(in_row(0.0, 1)), vec![8]);
}

/// Negative copy: the same text in a text cell, a pill or the header sends
/// nothing.
#[test]
fn a_text_cell_a_pill_and_the_header_send_nothing_on_press() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let tone = ChipTone {
        fill: crate::theme_ext::chip_neutral(&tokens),
        ink: crate::theme_ext::chip_neutral_ink(&tokens),
    };
    let table = DataTable::new(vec![
        TableColumn::fixed(sample("Net"), 8.0),
        TableColumn::fixed(sample("Pin"), 8.0),
    ])
    .row(vec![
        Cell::text(sample("VBUS")),
        Cell::link(sample("VBUS"), 7),
    ])
    .row(vec![
        Cell::pill(sample("power"), tone),
        Cell::link(sample("GND"), 8),
    ]);
    let mut laid = Laid::new(table);
    assert!(laid.click(in_row(0.0, 0)).is_empty());
    assert!(laid.click(in_row(0.0, 1)).is_empty());
    let header = Point::new(metrics().pad_h + 2.0, metrics().row_height / 2.0);
    assert!(laid.click(header).is_empty());
    assert_eq!(
        laid.click(in_row(96.0, 0)),
        vec![7],
        "the link beside works"
    );
}

/// `count` rows, row `i` a link sending `i`.
fn numbered(count: u8) -> DataTable<'static, u8> {
    (0..count).fold(
        DataTable::new(vec![TableColumn::content(sample("Net"))]),
        |table, i| table.row(vec![Cell::link(sample(&format!("NET_{i}")), i)]),
    )
}

/// Ten rows down the wheel moves the rows under the pointer, and the header
/// stays where it was: a press on it still reaches no row.
#[test]
fn a_long_list_scrolls_and_keeps_the_header_in_place() {
    let mut laid = Laid::new(numbered(60));
    let header = Point::new(metrics().pad_h + 2.0, metrics().row_height / 2.0);
    let header_before = laid.header_cells();
    assert_eq!(laid.click(in_row(0.0, 0)), vec![0]);
    assert!(laid.click(header).is_empty());

    let ten_rows = 10.0 * (metrics().row_height + HAIRLINE);
    laid.scroll_down(ten_rows, Point::new(20.0, 100.0));

    assert_eq!(laid.click(in_row(0.0, 0)), vec![10]);
    assert!(laid.click(header).is_empty(), "the header is still on top");
    assert_eq!(laid.header_cells(), header_before);
}

/// Negative copy: a list that fits does not move under the wheel.
#[test]
fn a_short_list_does_not_scroll() {
    let mut laid = Laid::new(numbered(3));
    let ten_rows = 10.0 * (metrics().row_height + HAIRLINE);
    laid.scroll_down(ten_rows, Point::new(20.0, 60.0));
    assert_eq!(laid.click(in_row(0.0, 0)), vec![0]);
    assert_eq!(laid.click(in_row(0.0, 2)), vec![2]);
}
