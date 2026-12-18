//! A title bar item sized to its content or split (#4039): the extension's
//! control in its square, then the item's text while the title bar has room
//! for it, and a split item's menu arrow after that body. A split item's
//! body press goes to the item's `update`; its arrow, like a whole square,
//! opens and closes the popover.
//!
//! The item is one framed control, like a text field: the field fill inside
//! a hairline of the field border, or the selected fill while it is on. A
//! split item's body and arrow share that one frame, a hairline between
//! them; each part keeps its own hover and press inside it.

use iced::widget::{container, row};
use iced::{Alignment, Color, Element, Length, Widget as _};
use signex_i18n::t;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::TS;
use super::graphite::chrome_tooltip;
use super::item_sizes::{ARROW_W, ITEM_TEXT_SIZE};
use super::items::ITEM_W;
use crate::app::{Message, Signex, UiMsg};
use crate::extension::TitleBarItem;
use crate::styles::tokens::{input_border, resolve};
use crate::styles::{ChromeMetrics, HAIRLINE, Radii, ti};

/// Height of a shaped item's frame: the 24 px control of the title bar.
pub(super) const SHAPED_H: f32 = ChromeMetrics::DEFAULT.row;
/// Corner radius of a shaped item's frame.
pub(super) const SHAPED_RADIUS: f32 = Radii::GRAPHITE.small;

impl Signex {
    /// The item `width` wide: its control, its text when `with_text`, and a
    /// split item's arrow, with its label as the tooltip (the arrow's own,
    /// when it has one).
    pub(super) fn title_bar_shaped_item<'a>(
        &'a self,
        item: TitleBarItem<'a>,
        is_open: bool,
        ink: Color,
        width: f32,
        with_text: bool,
    ) -> Element<'a, Message> {
        title_bar_shaped_item(self, item, is_open, ink, width, with_text)
    }
}

/// A part's face inside the frame: no fill of its own until hovered,
/// pressed or `lit`, rounded at the frame's `corners` only.
fn part_style(
    ink: Color,
    hover: Color,
    lit: bool,
    corners: iced::border::Radius,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    crate::kit::button::lit(
        crate::kit::note_face::hover_row(hover, ink, iced::border::rounded(corners)),
        lit,
        hover,
        ink,
    )
}

/// The frame of a shaped item: the field fill, or the selected fill while
/// `on`, inside the text fields' hairline at [`SHAPED_RADIUS`].
pub(super) fn shaped_frame(
    tokens: &ThemeTokens,
    on: bool,
) -> impl Fn(&iced::Theme) -> container::Style + 'static {
    let resolved = resolve(tokens);
    let fill = if on {
        resolved.selected
    } else {
        resolved.field
    };
    crate::kit::surface::framed(Some(fill), input_border(tokens), SHAPED_RADIUS)
}

/// `base` drawn on while `on` (#4039): the selected fill and ink of the
/// theme, the look of a selected chip or tab. A square item's; a shaped
/// item's frame takes the selected fill instead ([`shaped_frame`]).
pub(super) fn on_look(
    base: impl Fn(&iced::Theme, button::Status) -> button::Style + 'static,
    on: bool,
    tokens: &ThemeTokens,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let resolved = resolve(tokens);
    crate::kit::button::lit(base, on, resolved.selected, resolved.selected_ink)
}

fn title_bar_shaped_item<'a>(
    app: &'a Signex,
    item: TitleBarItem<'a>,
    is_open: bool,
    ink: Color,
    width: f32,
    with_text: bool,
) -> Element<'a, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let hover = ti(tokens.hover);
    let border = ti(tokens.border);
    let cx = app.title_bar_view_context();
    let on = item.is_on(cx);
    // The text and the arrow take the selected ink while the item is on.
    let part_ink = if on {
        resolve(tokens).selected_ink
    } else {
        ink
    };
    // A part's fill sits inside the frame's hairline, so its outer corners
    // follow the frame's, one hairline in.
    let inner = SHAPED_RADIUS - HAIRLINE;
    // The control's own presses are not delivered (`TitleBarView`).
    let face = item.control(cx).map(|_| Message::Ui(UiMsg::Noop));
    let icon = container(face)
        .width(ITEM_W)
        .height(Length::Fill)
        .center_x(ITEM_W)
        .center_y(Length::Fill)
        .clip(true);
    let mut content = row![icon.boxed()].align_y(Alignment::Center);
    // The text as the view words it now, the one the width was measured on.
    if with_text && let Some(shown) = item.text(cx) {
        content = content.push(
            text(shown)
                .size(ITEM_TEXT_SIZE)
                .color(part_ink)
                .font(app.chrome_ui_font())
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        );
    }
    let split = item.shape.is_split();
    let body_corners = if split {
        iced::border::left(inner)
    } else {
        iced::border::radius(inner)
    };
    // The body takes what the frame's hairlines, the divider and the arrow
    // leave of `width`.
    let body = button(container(content).height(Length::Fill).clip(true))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding::ZERO)
        .on_press(item.body_press())
        .style(part_style(part_ink, hover, is_open && !split, body_corners));
    let parts: Element<'a, Message> = if split {
        let chevron = signex_widgets::chevron::chevron(true, TS.caption, part_ink);
        let arrow = button(
            container(chevron)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        // The arrow and the divider before it fill the last `ARROW_W` of
        // the item, its right hairline included.
        .width(ARROW_W - 2.0 * HAIRLINE)
        .height(Length::Fill)
        .padding(iced::Padding::ZERO)
        .on_press(item.pressed())
        .style(part_style(
            part_ink,
            hover,
            is_open,
            iced::border::right(inner),
        ));
        // Each part has its own tooltip: the arrow's may differ (#4039).
        let tip = |part: Element<'a, Message>, label| {
            chrome_tooltip(part, t!(i18n, label), hover, border, ink)
        };
        row![
            tip(body.boxed(), item.label),
            crate::kit::divider::vertical(tokens),
            tip(arrow.boxed(), item.menu_label())
        ]
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .boxed()
    } else {
        chrome_tooltip(body.boxed(), t!(i18n, item.label), hover, border, ink)
    };
    container(parts)
        .width(width)
        .height(SHAPED_H)
        .padding(HAIRLINE)
        .style(shaped_frame(tokens, on))
        .clip(true)
        .boxed()
}
