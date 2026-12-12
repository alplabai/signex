//! The Columns button and its chooser (mockup row 113): every column of the
//! tab by group with a tick to show it and a grip to reorder it within its
//! group, Reset to default and Save as column preset…. A supplier's group
//! is listed and cannot be ticked until Compare suppliers exists.

use iced::widget::{Column, Row, container, mouse_area};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::ids;
use signex_output::bom::studio::{StudioColumn, StudioColumnGroup};
use signex_widgets::{button, text};

use super::{SP, Studio, TS, text as words};
use crate::app::Message;
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::state::Menu;
use crate::kit::button as kit_button;
use crate::kit::check_pip::{PipMark, check_pip, disabled_pip};
use crate::kit::{pane_scroll::pane_scroll_room, surface};
use crate::panels::field_dropdown::FieldDropdown;
use crate::styles::tokens::resolve;
use crate::styles::{context_menu, ti};

/// Width of the chooser.
const CHOOSER_WIDTH: f32 = 290.0;
/// Height of the chooser's list.
const CHOOSER_LIST_HEIGHT: f32 = 400.0;

/// The Columns button with its count, and while open the chooser under it.
pub(super) fn chooser<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let is_open = s.tab.menu == Some(Menu::Columns);
    let (shown, total) = s.tab.column_counts();
    let count = signex_i18n::UserText::new(format!("{shown} / {total}"));
    let face = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(text(s.words(ids::BOM_STUDIO_COLUMNS)).size(TS.body).boxed())
        .push(text(count).size(TS.caption).color(r.ink3).boxed())
        .push(signex_widgets::chevron::chevron(is_open, TS.body, r.ink3).boxed());
    let size = kit_button::size(false);
    let trigger = button(kit_button::centred(face))
        .height(size.height)
        .padding(size.padding)
        .style(kit_button::secondary(s.tokens))
        .on_press(s.send(TabEvent::ColumnsMenuToggled))
        .boxed();
    if !is_open {
        return trigger;
    }
    FieldDropdown::new(trigger, card(s), SP.xs)
        .on_outside_press(s.send(TabEvent::ColumnsMenuToggled))
        .boxed()
}

/// The chooser's card: heading, note, the groups, the two actions.
fn card<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let mut list = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .spacing(SP.xs)
        .push(
            Row::<Element<'a, Message>>::new()
                .align_y(Alignment::Center)
                .push(
                    text(s.words(ids::BOM_STUDIO_COLUMNS))
                        .size(TS.body)
                        .color(ti(s.tokens.text))
                        .width(Length::Fill)
                        .boxed(),
                )
                .push(
                    text(s.words(ids::BOM_STUDIO_COLUMNS_HINT))
                        .size(TS.caption)
                        .color(r.ink3)
                        .boxed(),
                )
                .boxed(),
        )
        .push(
            text(s.words(ids::BOM_STUDIO_COLUMNS_NOTE))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        );
    for group in StudioColumnGroup::ALL {
        let members: Vec<&StudioColumn> = s
            .tab
            .order
            .iter()
            .filter(|column| column.group() == group)
            .collect();
        if members.is_empty() {
            continue;
        }
        list = list.push(
            text(s.words(words::group_label(group)))
                .size(TS.section)
                .color(r.ink3)
                .boxed(),
        );
        for column in members {
            list = list.push(column_row(s, column));
        }
    }
    let actions = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .push(crate::kit::button::small_labelled(
            s.words(ids::BOM_STUDIO_COLUMNS_RESET).into(),
            kit_button::small(s.tokens),
            Some(s.send(TabEvent::ColumnsReset)),
        ))
        .push(crate::kit::button::small_labelled(
            s.words(ids::BOM_STUDIO_COLUMNS_SAVE).into(),
            kit_button::small(s.tokens),
            Some(s.send(TabEvent::ColumnPresetRequested)),
        ));
    let scrolled =
        pane_scroll_room(s.tokens, list.boxed()).height(Length::Fixed(CHOOSER_LIST_HEIGHT));
    container(
        Column::<Element<'a, Message>>::new()
            .spacing(SP.s)
            .push(scrolled.boxed())
            .push(actions.boxed()),
    )
    .width(Length::Fixed(CHOOSER_WIDTH))
    .padding(SP.m)
    .style(context_menu(s.tokens))
    .boxed()
}

/// One column's row: the grip, the tick and the name. The grip of a
/// pinned column is faint and holds nothing; a supplier's tick is greyed.
fn column_row<'a>(s: &Studio<'a>, column: &StudioColumn) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let is_pinned = column.pin().is_some();
    let is_on = s.tab.is_shown(column);
    let grip = text(s.words(ids::BOM_STUDIO_GRIP))
        .size(TS.caption)
        .color(if is_pinned { r.ink4 } else { r.ink3 });
    let grip: Element<'a, Message> = if is_pinned {
        grip.boxed()
    } else {
        mouse_area(grip)
            .on_press(s.send(TabEvent::ColumnGripPressed(column.clone())))
            .interaction(iced::mouse::Interaction::Grab)
            .boxed()
    };
    // A supplier's group is ticked in Compare suppliers mode only.
    let is_greyed = matches!(column, StudioColumn::PerSupplier(_)) && !s.tab.sourcing.is_compare();
    let tick: Element<'a, Message> = if is_greyed {
        disabled_pip(s.tokens, is_on)
    } else {
        let mark = if is_on { PipMark::On } else { PipMark::Off };
        button(check_pip(s.tokens, mark))
            .padding(iced::Padding::ZERO)
            .style(kit_button::bare)
            .on_press(s.send(TabEvent::ColumnToggled(column.clone())))
            .boxed()
    };
    let line = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(grip)
        .push(tick)
        .push(
            text(s.column_name(column))
                .size(TS.body)
                .color(ti(s.tokens.text))
                .width(Length::Fill)
                .boxed(),
        );
    let held = s.tab.drag.as_ref() == Some(column);
    mouse_area(
        container(line)
            .width(Length::Fill)
            .padding([SP.xs, SP.s])
            .style(surface::selected(s.tokens, held)),
    )
    .on_release(s.send(TabEvent::ColumnDropped(column.clone())))
    .boxed()
}
