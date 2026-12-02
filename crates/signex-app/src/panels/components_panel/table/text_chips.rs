//! The text-value chips of the Filter popover (mockup row 52): under the
//! range filters, one group per text column (Manufacturer, Package, ...),
//! one chip per value with the number of parts that hold it. A chip is the
//! app's one chip look (`styles::chip_style`); the copper accent is not used
//! for a chip (#3245).

use iced::widget::{Column, column, container, row, scrollable};
use iced::{Element, Length, Widget};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::chips::{ChipMetrics, chip};
use signex_widgets::{Label, text};

use super::super::{HINT_TEXT_SIZE, SP};
use super::columns::caption;
use super::state::ComponentsTable;
use super::text_values::TextColumn;
use super::view::user_text;
use crate::library::messages::{ComponentsTableMsg, LibraryMessage};
use crate::styles::tokens::resolve;
use crate::styles::{TypeScale, chip_style};

const TS: TypeScale = TypeScale::DEFAULT;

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
            chip(
                label,
                u32::try_from(value.count).ok(),
                on,
                chip_style(tokens),
                ChipMetrics::from_text_size(TS.body),
                i18n,
                Some(LibraryMessage::ComponentsTable(
                    ComponentsTableMsg::TextFilterToggled {
                        column: key.to_owned(),
                        value: value.key.clone(),
                    },
                )),
            )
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
