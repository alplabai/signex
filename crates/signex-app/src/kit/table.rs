//! A table: the kit header row, then rows with hover and selection, and an
//! empty state in place of the rows when there are none. The surface lists
//! columns and rows as data.

use iced::advanced::widget::Id;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::empty_state::{EmptyState, empty_state};
use super::metrics::{DIVIDER_THICKNESS, LIST_ROW_HEIGHT};
use super::table_header::{padding as cell_padding, table_header_sized};
use crate::styles::radii::Radii;
use crate::styles::tokens::{Overlay, overlay, resolve};
use crate::styles::{TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// A column: its header text and its width.
pub struct TableColumn<'a> {
    pub title: Label<'a>,
    pub width: Length,
}

/// A row: one cell of text per column, whether it is selected, and the
/// message a press sends.
pub struct TableRow<'a, M> {
    pub cells: Vec<Label<'a>>,
    pub selected: bool,
    pub on_press: Option<M>,
}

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

/// The table. `empty` shows under the header when `rows` is empty.
pub fn table<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    columns: &[TableColumn<'a>],
    rows: Vec<TableRow<'a, M>>,
    empty: EmptyState<'a, M>,
) -> Element<'a, M> {
    let mut head = Row::<Element<'a, M>>::new();
    for column in columns {
        head = head.push(table_header_sized(
            tokens,
            column.title.clone(),
            column.width,
        ));
    }
    let mut body = Column::<Element<'a, M>>::new().width(Length::Fill);
    if rows.is_empty() {
        body = body.push(empty_state(tokens, empty));
    }
    for (at, row) in rows.into_iter().enumerate() {
        if at > 0 {
            body = body.push(table_rule(tokens, ROW_RULE_ID));
        }
        let mut cells = Row::<Element<'a, M>>::new()
            .width(Length::Fill)
            .height(Length::Fixed(LIST_ROW_HEIGHT))
            .align_y(Alignment::Center);
        for (cell, column) in row.cells.into_iter().zip(columns) {
            cells = cells.push(
                container(text(cell).size(TS.body).wrapping(Wrapping::None))
                    .width(column.width)
                    .padding(cell_padding())
                    .boxed(),
            );
        }
        body = body.push(
            button(cells)
                .padding(0)
                .width(Length::Fill)
                .on_press_maybe(row.on_press)
                .style(row_style(tokens, row.selected))
                .boxed(),
        );
    }
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(table_header_band(tokens, head))
        .push(body.boxed())
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts, messages_on_click};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
    const WINDOW: iced::Size = iced::Size::new(300.0, 200.0);

    fn u(s: &'static str) -> Label<'static> {
        UserText::new(s).into()
    }

    fn columns() -> Vec<TableColumn<'static>> {
        vec![
            TableColumn {
                title: u("Name"),
                width: Length::FillPortion(2),
            },
            TableColumn {
                title: u("Kind"),
                width: Length::FillPortion(1),
            },
        ]
    }

    fn empty<'a>() -> EmptyState<'a, u8> {
        EmptyState {
            title: u("Nothing here"),
            hint: None,
            actions: Vec::new(),
        }
    }

    /// The header is upper-case, the rows sit under it, and a press on a row
    /// sends its message.
    #[test]
    fn header_then_rows_and_a_row_press() {
        for id in THEMES {
            let t = theme_tokens(id);
            let rows = || {
                vec![TableRow {
                    cells: vec![u("R1"), u("Resistor")],
                    selected: false,
                    on_press: Some(7u8),
                }]
            };
            let laid = lay_out_texts(table(&t, &columns(), rows(), empty()), WINDOW);
            assert!(
                find(&laid, "R1").bounds.y > find(&laid, "NAME").bounds.y,
                "{id:?}"
            );
            assert!(laid.iter().all(|l| l.text != "Nothing here"), "{id:?}");
            let sent = messages_on_click(table(&t, &columns(), rows(), empty()), WINDOW, "R1");
            assert_eq!(sent, [7u8], "{id:?}");
        }
    }

    /// The header band, its rule and every row divider run from the table's
    /// left x to its right x, even when the columns are narrower than the
    /// table (Caner, 2026-12-03).
    #[test]
    fn the_band_and_the_rules_span_the_full_width() {
        use crate::layout_probe::lay_out_containers;
        use iced::advanced::widget::Id;
        let columns = || {
            vec![
                TableColumn {
                    title: u("Part"),
                    width: Length::Fixed(100.0),
                },
                TableColumn {
                    title: u("Kind"),
                    width: Length::Fixed(60.0),
                },
            ]
        };
        let rows = || {
            (0..3)
                .map(|_| TableRow {
                    cells: vec![u("R1"), u("Resistor")],
                    selected: false,
                    on_press: Some(1u8),
                })
                .collect::<Vec<_>>()
        };
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_containers(table(&t, &columns(), rows(), empty()), WINDOW);
            for (name, count) in [(HEADER_BAND_ID, 1), (HEADER_RULE_ID, 1), (ROW_RULE_ID, 2)] {
                let found: Vec<_> = laid.iter().filter(|(i, _)| *i == Id::new(name)).collect();
                assert_eq!(found.len(), count, "{id:?} {name}");
                for (_, b) in found {
                    assert!(b.x.abs() <= 1.0, "{id:?} {name} starts at {}", b.x);
                    assert!(
                        (b.x + b.width - WINDOW.width).abs() <= 1.0,
                        "{id:?} {name} ends at {}",
                        b.x + b.width
                    );
                }
            }
        }
    }

    /// With no rows the empty state shows under the header.
    #[test]
    fn no_rows_shows_the_empty_state() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(table(&t, &columns(), Vec::new(), empty()), WINDOW);
            assert!(
                find(&laid, "Nothing here").bounds.y > find(&laid, "NAME").bounds.y,
                "{id:?}"
            );
        }
    }
}
