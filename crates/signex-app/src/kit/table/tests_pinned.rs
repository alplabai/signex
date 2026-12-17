use super::*;
use crate::layout_probe::{
    find, lay_out_containers, lay_out_scrollables, lay_out_texts, messages_on_click,
};
use iced::widget::container;
use iced::{Element, Length, Size};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::{Label, text};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: Size = Size::new(360.0, 300.0);
const PINNED: f32 = 80.0;
const SCROLLED: f32 = 100.0;

fn label(words: impl Into<String>) -> Label<'static> {
    UserText::new(words.into()).into()
}

fn head(words: &str, width: f32) -> Element<'static, u8> {
    container(text(label(words)).size(crate::styles::TypeScale::DEFAULT.body))
        .width(Length::Fixed(width))
        .boxed()
}

/// A section of `names.len()` columns `width` wide, with a row per entry of
/// `lines`; the cell of a column in a line reads `<name>-<line>`.
fn section(names: &[&str], width: f32, lines: &[&str]) -> PinnedSection<'static, u8> {
    let heads = names.iter().map(|name| head(name, width)).collect();
    let columns = names
        .iter()
        .map(|name| TableColumn::measured(label(*name), width))
        .collect();
    let rows = lines
        .iter()
        .map(|line| {
            let cells = names.iter().map(|name| label(format!("{name}-{line}")));
            TableRow::text(cells.collect()).on_press(7u8)
        })
        .collect();
    PinnedSection::new(heads, columns, rows)
}

fn pinned(lines: &[&str]) -> PinnedTable<'static, u8> {
    PinnedTable {
        left: section(&["Left"], PINNED, lines),
        middle: section(&["M1", "M2", "M3", "M4", "M5", "M6"], SCROLLED, lines),
        right: section(&["Right"], PINNED, lines),
        empty: text(label("Nothing to show")).boxed(),
    }
}

fn view(t: &signex_types::theme::ThemeTokens, lines: &[&str]) -> Element<'static, u8> {
    pinned_table(t, &TableSpec::default(), pinned(lines))
}

/// The pinned columns are never scrolled out: the left one starts at the
/// table's left, the right one ends at its right, and the columns between
/// them scroll sideways inside what is left.
#[test]
fn the_pinned_columns_stay_in_the_window_while_the_middle_scrolls() {
    for id in THEMES {
        let t = theme_tokens(id);
        let texts = lay_out_texts(view(&t, &["r1"]), WINDOW);
        let (left, right) = (find(&texts, "Left"), find(&texts, "Right"));
        assert!(left.bounds.x < 1.0, "{id:?} {left:?}");
        assert!(
            right.bounds.x + right.bounds.width <= WINDOW.width + 0.5,
            "{id:?}"
        );
        assert!(
            right.bounds.x >= WINDOW.width - PINNED - 0.5,
            "{id:?} {right:?}"
        );
        let scrolls = lay_out_scrollables(view(&t, &["r1"]), WINDOW);
        assert_eq!(scrolls.len(), 1, "{id:?}: only the middle scrolls");
        let middle = &scrolls[0];
        assert!(
            middle.max_x() > 0.0,
            "{id:?}: {middle:?} fits without scrolling"
        );
        assert!(middle.bounds.x >= PINNED, "{id:?} {middle:?}");
        assert!(
            middle.bounds.x + middle.bounds.width <= right.bounds.x + 0.5,
            "{id:?}: the scrolled columns reach under the right column"
        );
    }
}

/// The edges sit where the pinned sections end: the left one right after
/// the left column, the right one right before the right column, each a
/// hairline and its shadow wide.
#[test]
fn an_edge_with_a_shadow_marks_each_pinned_section() {
    for id in THEMES {
        let t = theme_tokens(id);
        let laid = lay_out_containers(view(&t, &["r1"]), WINDOW);
        let at = |name: &'static str| {
            laid.iter()
                .find(|(found, _)| *found == iced::advanced::widget::Id::new(name))
                .unwrap_or_else(|| panic!("{id:?}: no {name} in {laid:?}"))
                .1
        };
        let (left, right) = (at(PINNED_LEFT_EDGE_ID), at(PINNED_RIGHT_EDGE_ID));
        assert!((left.x - PINNED).abs() < 0.5, "{id:?} {left:?}");
        assert!(
            (left.width - (PINNED_SHADOW_WIDTH + 1.0)).abs() < 0.5,
            "{id:?} {left:?}"
        );
        assert!(
            (right.x + right.width - (WINDOW.width - PINNED)).abs() < 0.5,
            "{id:?} {right:?}"
        );
        assert!(left.height > 0.0 && right.height > 0.0, "{id:?}");
    }
}

/// A line is as tall in every section, so a cell of the left, the middle and
/// the right section share one y, and the second line sits under the first.
#[test]
fn a_line_has_one_height_in_every_section() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let texts = lay_out_texts(view(&t, &["r1", "r2"]), WINDOW);
    let (a, b, c) = (
        find(&texts, "Left-r1"),
        find(&texts, "M1-r1"),
        find(&texts, "Right-r1"),
    );
    assert!((a.bounds.y - b.bounds.y).abs() < 0.5 && (b.bounds.y - c.bounds.y).abs() < 0.5);
    let next = find(&texts, "Right-r2");
    assert!(next.bounds.y > c.bounds.y + 1.0, "{next:?} under {c:?}");
}

/// A press on a cell of any section presses its row.
#[test]
fn a_press_on_a_pinned_cell_presses_the_row() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let sent = messages_on_click(view(&t, &["r1"]), WINDOW, "Right-r1");
    assert_eq!(sent, [7u8]);
}

/// With no rows the headings stay and the empty element shows under them.
#[test]
fn no_rows_leave_the_headings_and_the_empty_element() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let texts = lay_out_texts(view(&t, &[]), WINDOW);
    let (heading, empty) = (find(&texts, "Left"), find(&texts, "Nothing to show"));
    assert!(
        empty.bounds.y > heading.bounds.y,
        "{empty:?} under {heading:?}"
    );
}
