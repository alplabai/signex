//! The group bar over the table: one chip per group level, outermost
//! first, joined by `›`. A chip's arrow flips its direction and its ✕
//! removes it and dragging a chip onto another reorders the levels; "+
//! Group" adds an innermost level; Expand all and Collapse all open or
//! close every group.

use iced::widget::{Row, container, row};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::super::{HINT_TEXT_SIZE, SP};
use super::columns::caption;
use super::state::{ComponentsTable, TableDrag};
use super::view::user_text;
use crate::library::messages::{ComponentsTableMsg, LibraryMessage};
use crate::styles::ti;
use crate::styles::tokens::resolve;

fn msg(m: ComponentsTableMsg) -> LibraryMessage {
    LibraryMessage::ComponentsTable(m)
}

pub(super) fn view<'a>(
    table: &'a ComponentsTable,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let r = resolve(tokens);
    // A group-by chip is a neutral chip, never the copper wash (#3245).
    let (fill, ink, muted) = (r.chip_neutral, r.chip_neutral_ink, r.ink3);
    let group = &table.cache.setup.group;
    let mut chips: Row<Element<'a, LibraryMessage>> =
        row![].spacing(SP.xs).align_y(Alignment::Center);
    if group.is_empty() {
        chips = chips.push(
            text(t!(i18n, ids::PANELS_COMPONENTS_GROUP_HINT))
                .size(HINT_TEXT_SIZE)
                .color(muted)
                .boxed(),
        );
    }
    for (level, key) in group.iter().enumerate() {
        if level > 0 {
            chips = chips.push(
                text(user_text("›"))
                    .size(HINT_TEXT_SIZE)
                    .color(muted)
                    .boxed(),
            );
        }
        let arrow = if key.descending { "↓" } else { "↑" };
        let flat = move |_: &Theme, _: button::Status| button::Style {
            background: None,
            text_color: ink,
            ..button::Style::default()
        };
        let chip = row![
            text(user_text(caption(&key.column, i18n)))
                .size(HINT_TEXT_SIZE)
                .color(ink)
                .wrapping(iced::widget::text::Wrapping::None),
            button(text(user_text(arrow)).size(HINT_TEXT_SIZE).color(ink))
                .padding(0)
                .style(flat)
                .on_press(msg(ComponentsTableMsg::GroupFlipped(level))),
            button(
                text(t!(i18n, ids::LIBRARY_RANGE_FILTER_REMOVE))
                    .size(HINT_TEXT_SIZE)
                    .color(ink)
            )
            .padding(0)
            .style(flat)
            .on_press(msg(ComponentsTableMsg::GroupRemoved(level))),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        // The chip the dragged one would land on is outlined in the text
        // colour (neutral).
        let is_target = matches!(table.drag, Some(TableDrag::Group { level: from, over: Some(o) })
            if o == level && from != level);
        let outline = ti(tokens.text);
        let chip = container(chip)
            .padding([1.0, 6.0])
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(fill)),
                border: Border {
                    radius: 9.0.into(),
                    width: if is_target { 1.0 } else { 0.0 },
                    color: outline,
                    ..Border::default()
                },
                ..container::Style::default()
            });
        // A press on the chip's body (its buttons keep theirs) starts a
        // drag; releasing over another chip moves the level there.
        let mut chip = iced::widget::mouse_area(chip)
            .on_press(msg(ComponentsTableMsg::GroupDragStarted(level)))
            .on_enter(msg(ComponentsTableMsg::GroupDragEntered(level)))
            .on_exit(msg(ComponentsTableMsg::GroupDragLeft));
        if matches!(table.drag, Some(TableDrag::Group { over: Some(_), .. })) {
            chip = chip.interaction(iced::mouse::Interaction::Grabbing);
        }
        chips = chips.push(chip.boxed());
    }
    chips = chips.push(bar_button(
        t!(i18n, ids::PANELS_COMPONENTS_GROUP_ADD),
        ComponentsTableMsg::GroupMenuToggled,
        tokens,
    ));
    let mut line = row![chips.width(Length::Fill)]
        .spacing(SP.xs)
        .align_y(Alignment::Center);
    if !group.is_empty() {
        line = line
            .push(bar_button(
                t!(i18n, ids::PANELS_COMPONENTS_EXPAND_ALL),
                ComponentsTableMsg::ExpandAllPressed,
                tokens,
            ))
            .push(bar_button(
                t!(i18n, ids::PANELS_COMPONENTS_COLLAPSE_ALL),
                ComponentsTableMsg::CollapseAllPressed,
                tokens,
            ));
    }
    // The group row is a chrome strip (mockup `.gbar`).
    container(line)
        .padding([SP.xs, 10.0])
        .width(Length::Fill)
        .style(crate::styles::toolbar_strip(tokens))
        .boxed()
}

fn bar_button<'a>(
    label: signex_i18n::Localized,
    pressed: ComponentsTableMsg,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let ink = ti(tokens.text);
    button(text(label).size(HINT_TEXT_SIZE).color(ink))
        .padding([1.0, 6.0])
        .on_press(msg(pressed))
        .style(crate::panels::form_look::ghost_button)
        .boxed()
}
