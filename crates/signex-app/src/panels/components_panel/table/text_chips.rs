//! The text-value chips of the Filter popover (mockup row 52): under the
//! range filters, one group per text column (Manufacturer, Package, ...),
//! one chip per value with the number of parts that hold it. A picked chip
//! uses the neutral selected-segment tokens; the copper accent is not used
//! for a chip (#3245).

use iced::widget::{Column, column, container, row, scrollable};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::super::{HINT_TEXT_SIZE, SP};
use super::columns::caption;
use super::state::ComponentsTable;
use super::text_values::TextColumn;
use super::view::user_text;
use crate::library::messages::{ComponentsTableMsg, LibraryMessage};
use crate::styles::tokens::{hover_overlay, resolve};

/// Tallest the chip groups grow before they scroll, in logical pixels.
const MAX_GROUPS_HEIGHT: f32 = 240.0;

/// More text columns than this fill the popover: the list then takes
/// [`MAX_GROUPS_HEIGHT`] and scrolls (the widget fork's container has no
/// max height, so a short list keeps its own height instead).
const GROUPS_BEFORE_SCROLL: usize = 3;

/// The chip groups of the category shown, or nothing when no column has
/// text values.
pub(super) fn groups<'a>(
    table: &'a ComponentsTable,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Vec<Element<'a, LibraryMessage>> {
    let columns = &table.cache.text_columns;
    if columns.is_empty() {
        return Vec::new();
    }
    let mut col: Column<Element<'a, LibraryMessage>> = column![].spacing(SP.s);
    for text_column in columns {
        col = col.push(group(table, text_column, tokens, i18n));
    }
    let height = if columns.len() > GROUPS_BEFORE_SCROLL {
        Length::Fixed(MAX_GROUPS_HEIGHT)
    } else {
        Length::Shrink
    };
    let list = scrollable(col)
        .width(Length::Fill)
        .height(height)
        .style(crate::panels::form_look::scrollbar_style);
    vec![container(list).boxed()]
}

fn group<'a>(
    table: &'a ComponentsTable,
    text_column: &'a TextColumn,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let key = text_column.column.as_str();
    let picked = table.filters().and_then(|f| f.text.get(key));
    let chips: Vec<Element<'a, LibraryMessage>> = text_column
        .values
        .iter()
        .map(|value| {
            let on = picked.is_some_and(|chips| chips.contains(&value.key));
            let label: Label<'a> = if value.key.is_empty() {
                t!(i18n, ids::PANELS_COMPONENTS_NOT_SET).into()
            } else {
                user_text(value.label.clone())
            };
            let face = row![
                text(label)
                    .size(HINT_TEXT_SIZE)
                    .wrapping(iced::widget::text::Wrapping::None),
                text(user_text(value.count.to_string())).size(HINT_TEXT_SIZE),
            ]
            .spacing(SP.xs)
            .align_y(Alignment::Center);
            button(face)
                .padding([1.0, 6.0])
                .on_press(LibraryMessage::ComponentsTable(
                    ComponentsTableMsg::TextFilterToggled {
                        column: key.to_owned(),
                        value: value.key.clone(),
                    },
                ))
                .style(chip_style(tokens, on))
                .boxed()
        })
        .collect();
    column![
        text(user_text(caption(&text_column.column, i18n)))
            .size(HINT_TEXT_SIZE)
            .color(resolve(tokens).ink3),
        row(chips).spacing(SP.xs).wrap().vertical_spacing(SP.xs),
    ]
    .spacing(SP.xs)
    .boxed()
}

/// A chip: the field fill with a soft line at rest; the selected-segment
/// chip with a strong line when picked.
fn chip_style(
    tokens: &ThemeTokens,
    on: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let hover = hover_overlay(tokens);
    move |_: &Theme, status: button::Status| {
        let (fill, ink, line) = if on {
            (r.selected_segment, r.selected_segment_ink, r.line_strong)
        } else if matches!(status, button::Status::Hovered) {
            (hover, r.ink3, r.line_soft)
        } else {
            (r.field, r.ink3, r.line_soft)
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: ink,
            border: Border {
                radius: 10.0.into(),
                width: 1.0,
                color: line,
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}
