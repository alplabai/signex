//! The Variant Manager's Settings... (#3238): the not-fitted style picker of
//! mockup row 59 ("Not-fitted parts on the canvas"), shown in place of the
//! cards and the matrix. Seven cards, each with a small preview of R5 not
//! fitted. The drawing has one style today, Grey + cross (#1294), so its
//! card is the chosen one and the other six are greyed "Not built yet";
//! nothing here changes the project. See `docs/PROJECT_TAB.md`, "Variants".

use iced::widget::{Row, Space, Stack, column, container, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::super::ProjectTabMsg;
use super::super::general::tab_message;
use super::super::look::{ButtonKind, text_button, with_tip};
use super::super::table::{SP, TS, note};
use super::{Manager, VariantManagerMsg, medium, mono};
use crate::app::Message;
use crate::styles::tokens::{composite_over, resolve};
use crate::styles::{Radii, ti};

/// How a part not fitted in the active variant is drawn: the seven styles
/// of mockup row 59, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotFittedLook {
    Hidden,
    Greyed,
    Cross,
    GreyCross,
    Outline,
    Marked,
    Delta,
}

impl NotFittedLook {
    /// Every style, in the mockup's order (card 1 first).
    pub(super) const ALL: [Self; 7] = [
        Self::Hidden,
        Self::Greyed,
        Self::Cross,
        Self::GreyCross,
        Self::Outline,
        Self::Marked,
        Self::Delta,
    ];

    /// The style the canvas, SVG and PDF draw today (#1294).
    pub(super) const DRAWN: Self = Self::GreyCross;

    /// The style's name and its one-line description.
    pub(super) fn words(self) -> (MessageId, MessageId) {
        match self {
            Self::Hidden => (
                ids::VARIANT_MANAGER_STYLE_HIDDEN,
                ids::VARIANT_MANAGER_STYLE_HIDDEN_DETAIL,
            ),
            Self::Greyed => (
                ids::VARIANT_MANAGER_STYLE_GREYED,
                ids::VARIANT_MANAGER_STYLE_GREYED_DETAIL,
            ),
            Self::Cross => (
                ids::VARIANT_MANAGER_STYLE_CROSS,
                ids::VARIANT_MANAGER_STYLE_CROSS_DETAIL,
            ),
            Self::GreyCross => (
                ids::VARIANT_MANAGER_STYLE_GREY_CROSS,
                ids::VARIANT_MANAGER_STYLE_GREY_CROSS_DETAIL,
            ),
            Self::Outline => (
                ids::VARIANT_MANAGER_STYLE_OUTLINE,
                ids::VARIANT_MANAGER_STYLE_OUTLINE_DETAIL,
            ),
            Self::Marked => (
                ids::VARIANT_MANAGER_STYLE_MARKED,
                ids::VARIANT_MANAGER_STYLE_MARKED_DETAIL,
            ),
            Self::Delta => (
                ids::VARIANT_MANAGER_STYLE_DELTA,
                ids::VARIANT_MANAGER_STYLE_DELTA_DETAIL,
            ),
        }
    }
}

/// Width of a card, in `body`-size characters.
const CARD_EMS: f32 = 132.0 / 12.0;
/// Height of a card's preview, in `body`-size characters.
const PREVIEW_EMS: f32 = 48.0 / 12.0;
/// Strength of a faint (greyed) body over the paper.
const FAINT: f32 = 0.32;

/// The picker: its heading, the cards, the note under them and Close.
pub(super) fn view<'a>(m: &Manager<'_>) -> Element<'a, Message> {
    let r = resolve(m.tokens);
    let head = row![
        text(t!(m.i18n, ids::VARIANT_MANAGER_SETTINGS_HEADING))
            .size(TS.body)
            .font(super::semibold())
            .color(ti(m.tokens.text)),
        text(t!(m.i18n, ids::VARIANT_MANAGER_SETTINGS_WHERE))
            .size(TS.caption)
            .color(r.ink4)
            .width(Length::Fill),
        text_button(
            None,
            t!(m.i18n, ids::VARIANT_MANAGER_SETTINGS_CLOSE),
            Some(manager_message(m, VariantManagerMsg::SettingsClosed)),
            ButtonKind::Small,
            m.tokens,
        ),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    let cards: Row<Element<'a, Message>> = NotFittedLook::ALL
        .iter()
        .zip(1usize..)
        .fold(Row::new().spacing(SP.m), |cards, (look, number)| {
            cards.push(card(m, *look, number))
        });
    column![
        head,
        cards.wrap().vertical_spacing(SP.m).boxed(),
        note(t!(m.i18n, ids::VARIANT_MANAGER_SETTINGS_NOTE), m.tokens),
    ]
    .spacing(SP.l)
    .padding(SP.l)
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

fn manager_message(m: &Manager<'_>, msg: VariantManagerMsg) -> Message {
    tab_message(ProjectTabMsg::VariantManager {
        project_id: m.project_id,
        msg,
    })
}

/// One style's card: its preview, name and number, and description. The
/// drawn style's card is the selected card, outlined in the accent; the
/// others are greyed with the "Not built yet" tooltip.
fn card<'a>(m: &Manager<'_>, look: NotFittedLook, number: usize) -> Element<'a, Message> {
    let r = resolve(m.tokens);
    let drawn = look == NotFittedLook::DRAWN;
    let (name, detail) = look.words();
    // The chosen card is a selected card (#3245): the `selected` fill and its
    // inks, with the accent edge beside it.
    let (name_ink, quiet_ink) = if drawn {
        (r.selected_ink, r.selected_ink_muted)
    } else {
        (r.ink4, r.ink4)
    };
    let face = column![
        preview(m, look),
        row![
            text(t!(m.i18n, name))
                .size(TS.body)
                .font(medium())
                .color(name_ink),
            text(t!(m.i18n, ids::VARIANT_MANAGER_STYLE_NUMBER, "number" => number))
                .size(TS.caption)
                .font(mono())
                .color(quiet_ink),
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center),
        text(t!(m.i18n, detail)).size(TS.caption).color(quiet_ink),
    ]
    .spacing(SP.xs);
    let edge = if drawn {
        ti(m.tokens.accent)
    } else {
        ti(m.tokens.border)
    };
    let panel = if drawn {
        r.selected
    } else {
        ti(m.tokens.panel_bg)
    };
    let boxed = container(face)
        .padding(SP.s)
        .width(Length::Fixed(TS.body * CARD_EMS))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(panel)),
            border: Border {
                width: if drawn { 1.5 } else { 1.0 },
                color: edge,
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed();
    if drawn {
        boxed
    } else {
        with_tip(boxed, t!(m.i18n, ids::VARIANT_MANAGER_NOT_BUILT), m.tokens)
    }
}

const WIRES: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 48"><path d="M2 26h22M96 26h22" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>"#;
const BODY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 48"><path d="M24 26h8l4-8 8 16 8-16 8 16 8-16 8 16 4-8h16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>"#;
const CROSS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 48"><path d="M30 10l60 32M90 10l-60 32" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>"#;
const OUTLINE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 48"><rect x="26" y="14" width="68" height="24" rx="2" fill="none" stroke="currentColor" stroke-dasharray="3 2"/></svg>"#;

/// R5 not fitted in `look`, on the paper colour: the wires, then the body
/// with its R5 and 47k labels, cross, outline or mark the style draws.
fn preview<'a>(m: &Manager<'_>, look: NotFittedLook) -> Element<'a, Message> {
    let r = resolve(m.tokens);
    let paper = ti(m.tokens.paper);
    let ink = ti(m.tokens.text);
    let faint = composite_over(Color { a: FAINT, ..ink }, paper);
    let error = ti(m.tokens.error);
    let mut layers: Vec<Element<'a, Message>> = vec![layer(WIRES, r.info)];
    match look {
        NotFittedLook::Hidden => {}
        NotFittedLook::Greyed => {
            layers.push(layer(BODY, faint));
            layers.push(labels(m, faint, true));
        }
        NotFittedLook::Cross => {
            layers.push(layer(BODY, ink));
            layers.push(labels(m, ink, true));
            layers.push(layer(CROSS, error));
        }
        NotFittedLook::GreyCross => {
            layers.push(layer(BODY, faint));
            layers.push(labels(m, faint, true));
            layers.push(layer(CROSS, error));
        }
        NotFittedLook::Outline => {
            layers.push(layer(OUTLINE, r.ink4));
            layers.push(labels(m, r.ink4, false));
        }
        NotFittedLook::Marked => {
            layers.push(layer(BODY, ink));
            layers.push(labels(m, ink, true));
            layers.push(mark(
                m,
                ids::VARIANT_MANAGER_STYLE_NF_MARK,
                r.err_soft,
                error,
            ));
        }
        NotFittedLook::Delta => {
            layers.push(layer(BODY, ink));
            layers.push(labels(m, ink, true));
            // The Δ badge is a kind chip, as the variant markers draw it
            // (`PillTone::Neutral`, #3245).
            layers.push(mark(
                m,
                ids::VARIANT_MARK_VALUE,
                r.chip_neutral,
                r.chip_neutral_ink,
            ));
        }
    }
    let line = r.line_soft;
    container(
        Stack::with_children(layers)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(TS.body * PREVIEW_EMS))
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(paper)),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// One stroke layer of a preview, `currentColor` drawn in `color`.
fn layer<'a>(bytes: &'static [u8], color: Color) -> Element<'a, Message> {
    svg(crate::icons::static_glyph(bytes))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(color),
            ..Default::default()
        })
        .boxed()
}

/// The preview's designator above the body and, `with_value`, its value
/// below it, in the mono face and `ink`.
fn labels<'a>(m: &Manager<'_>, ink: Color, with_value: bool) -> Element<'a, Message> {
    let word = |id: MessageId| text(t!(m.i18n, id)).size(TS.badge).font(mono()).color(ink);
    let mut words = column![word(ids::VARIANT_MANAGER_STYLE_PREVIEW_DESIGNATOR)]
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center);
    if with_value {
        words = words
            .push(Space::new().height(Length::Fill).boxed())
            .push(word(ids::VARIANT_MANAGER_STYLE_PREVIEW_VALUE).boxed());
    }
    words.boxed()
}

/// A small mark in the preview's top right corner, `ink` on `fill`: NF or
/// the Δ badge.
fn mark<'a>(m: &Manager<'_>, id: MessageId, fill: Color, ink: Color) -> Element<'a, Message> {
    let badge = container(
        text(t!(m.i18n, id))
            .size(TS.caption)
            .font(super::semibold())
            .color(ink),
    )
    .padding([0.0, SP.xs])
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    container(badge)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(SP.xs)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top)
        .boxed()
}
