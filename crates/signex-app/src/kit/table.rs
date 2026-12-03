//! A table: the kit header row, then rows with hover and selection, and an
//! empty state in place of the rows when there are none. The surface lists
//! columns and rows as data.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::empty_state::{EmptyState, empty_state};
use super::metrics::LIST_ROW_HEIGHT;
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
    let mut head = Row::<Element<'a, M>>::new().width(Length::Fill);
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
    for row in rows {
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
        .push(head.boxed())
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
