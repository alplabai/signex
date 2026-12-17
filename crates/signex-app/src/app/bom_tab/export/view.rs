//! The Export button and its popover (mockup row 113): CSV…, XLSX…, Save as
//! .snxbom…, a note on what each takes, and the three ways approved MPNs go
//! into a CSV or XLSX. Pure: it reads the tab's state and draws it; every
//! press is an [`ExportEvent`].

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{MessageId, ids};
use signex_widgets::{button, text};

use super::msg::{ExportEvent, ExportKind};
use super::state::Alternates;
use crate::app::Message;
use crate::app::bom_tab::msg::BomStudioMsg;
use crate::app::bom_tab::view::Studio;
use crate::kit::button as kit_button;
use crate::kit::metrics::MENU_ROW_HEIGHT;
use crate::kit::{dot, inset, surface};
use crate::panels::field_dropdown::FieldDropdown;
use crate::styles::tokens::{accent_fill, resolve};
use crate::styles::{Spacing, TypeScale, context_menu, menu_item, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Width of the popover.
const CARD_WIDTH: f32 = 300.0;
/// Side of a radio.
const RADIO_SIDE: f32 = 12.0;
/// Side of the dot inside an on radio.
const RADIO_DOT: f32 = 6.0;

fn send(event: ExportEvent) -> Message {
    Message::from(BomStudioMsg::Export(event))
}

/// The Export button, with its popover under it while it is open.
pub(in crate::app::bom_tab) fn export_button<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let id = s.project_id;
    let toggle = send(ExportEvent::MenuToggled { project_id: id });
    let trigger = s.button(
        s.words(ids::BOM_STUDIO_EXPORT).into(),
        kit_button::primary(s.tokens),
        Some(toggle.clone()),
    );
    // Another popup of the bar takes the place: the two never show at once.
    if !s.tab.export.is_open || s.tab.menu.is_some() {
        return trigger;
    }
    FieldDropdown::new(trigger, card(s), SP.xs)
        .on_outside_press(toggle)
        .boxed()
}

fn card<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let id = s.project_id;
    let has_lines = s.tab.model().is_some();
    let ask = |kind| {
        has_lines.then(|| {
            send(ExportEvent::FileRequested {
                project_id: id,
                kind,
            })
        })
    };
    // A snapshot is not written again from itself.
    let snapshot = if s.tab.snapshot.is_some() {
        None
    } else {
        ask(ExportKind::Snapshot)
    };
    let mut list = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .push(row(s, ids::BOM_STUDIO_EXPORT_CSV, ask(ExportKind::Csv)))
        .push(row(s, ids::BOM_STUDIO_EXPORT_XLSX, ask(ExportKind::Xlsx)))
        .push(row(s, ids::BOM_STUDIO_EXPORT_SNAPSHOT, snapshot))
        .push(
            container(
                text(s.words(ids::BOM_STUDIO_EXPORT_NOTE))
                    .size(TS.caption)
                    .color(r.ink3)
                    .wrapping(Wrapping::Word),
            )
            .padding([SP.xs, SP.s])
            .boxed(),
        )
        .push(
            container(
                text(s.words(ids::BOM_STUDIO_EXPORT_ALTERNATES))
                    .size(TS.caption)
                    .color(r.ink3)
                    .wrapping(Wrapping::None),
            )
            .padding([SP.xs, SP.s])
            .boxed(),
        );
    let choices = [
        (
            Alternates::PreferredOnly,
            ids::BOM_STUDIO_EXPORT_ALT_PREFERRED,
            None,
        ),
        (
            Alternates::ExtraColumns,
            ids::BOM_STUDIO_EXPORT_ALT_COLUMNS,
            Some(ids::BOM_STUDIO_EXPORT_ALT_COLUMNS_DETAIL),
        ),
        (
            Alternates::ExtraRows,
            ids::BOM_STUDIO_EXPORT_ALT_ROWS,
            Some(ids::BOM_STUDIO_EXPORT_ALT_ROWS_DETAIL),
        ),
    ];
    for (alternates, label, detail) in choices {
        list = list.push(radio(s, alternates, label, detail));
    }
    container(list)
        .width(Length::Fixed(CARD_WIDTH))
        .padding(SP.xs)
        .style(context_menu(s.tokens))
        .boxed()
}

/// A row that picks; greyed without `on_press`.
fn row<'a>(s: &Studio<'a>, label: MessageId, on_press: Option<Message>) -> Element<'a, Message> {
    let ink = if on_press.is_some() {
        ti(s.tokens.text)
    } else {
        resolve(s.tokens).ink4
    };
    let face = text(s.words(label))
        .size(TS.body)
        .color(ink)
        .wrapping(Wrapping::None);
    button(container(face).center_y(Length::Fill))
        .width(Length::Fill)
        .height(MENU_ROW_HEIGHT)
        .padding(inset::horizontal(SP.s))
        .on_press_maybe(on_press)
        .style(menu_item(s.tokens))
        .boxed()
}

/// One of the three ways to write approved MPNs: a radio, its words and a
/// detail under them.
fn radio<'a>(
    s: &Studio<'a>,
    alternates: Alternates,
    label: MessageId,
    detail: Option<MessageId>,
) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let is_on = s.tab.export.alternates == alternates;
    let mut words = Column::<Element<'a, Message>>::new().push(
        text(s.words(label))
            .size(TS.body)
            .color(ti(s.tokens.text))
            .wrapping(Wrapping::None)
            .boxed(),
    );
    if let Some(detail) = detail {
        words = words.push(
            text(s.words(detail))
                .size(TS.caption)
                .color(r.ink3)
                .wrapping(Wrapping::None)
                .boxed(),
        );
    }
    let face = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(radio_mark(s, is_on))
        .push(words.boxed());
    let on_press = send(ExportEvent::AlternatesPicked {
        project_id: s.project_id,
        alternates,
    });
    button(face)
        .width(Length::Fill)
        .padding([SP.xs, SP.s])
        .on_press(on_press)
        .style(menu_item(s.tokens))
        .boxed()
}

/// A ring, with a dot in it while on.
fn radio_mark<'a>(s: &Studio<'a>, is_on: bool) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let inner: Element<'a, Message> = if is_on {
        dot::dot(s.tokens, Some(accent_fill(s.tokens)), RADIO_DOT)
    } else {
        Space::new().boxed()
    };
    container(inner)
        .width(Length::Fixed(RADIO_SIDE))
        .height(Length::Fixed(RADIO_SIDE))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(surface::framed(
            Some(r.field),
            r.line_strong,
            RADIO_SIDE / 2.0,
        ))
        .boxed()
}
