//! A title bar item sized to its content or split (#4039): the extension's
//! control in its square, then the item's text while the title bar has room
//! for it, and a split item's menu arrow after that body. A split item's
//! body press goes to the item's `update`; its arrow, like a whole square,
//! opens and closes the popover.

use iced::widget::{container, row};
use iced::{Alignment, Color, Element, Length, Widget as _};
use signex_i18n::t;
use signex_widgets::{button, text};

use super::TS;
use super::graphite::chrome_tooltip;
use super::item_sizes::{ARROW_W, ITEM_TEXT_SIZE};
use super::items::ITEM_W;
use crate::app::{Message, Signex, UiMsg};
use crate::extension::TitleBarItem;
use crate::styles::{ChromeMetrics, Radii, ti};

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

/// A part's face, as the square's: no fill until hovered, pressed or `lit`.
fn part_style(
    ink: Color,
    hover: Color,
    lit: bool,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let corners = iced::border::rounded(Radii::GRAPHITE.control);
    crate::kit::button::lit(
        crate::kit::note_face::hover_row(hover, ink, corners),
        lit,
        hover,
        ink,
    )
}

/// `base` drawn on while `on` (#4039): the selected fill and ink of the
/// theme, the look of a selected chip or tab.
pub(super) fn on_look(
    base: impl Fn(&iced::Theme, button::Status) -> button::Style + 'static,
    on: bool,
    tokens: &signex_types::theme::ThemeTokens,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let resolved = crate::styles::tokens::resolve(tokens);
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
    let height = ChromeMetrics::DEFAULT.field;
    let cx = app.title_bar_view_context();
    let on = item.is_on(cx);
    // The text and the arrow take the selected ink while the item is on.
    let part_ink = if on {
        crate::styles::tokens::resolve(tokens).selected_ink
    } else {
        ink
    };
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
    let body_w = if split { width - ARROW_W } else { width };
    let body = button(container(content).height(Length::Fill).clip(true))
        .width(body_w)
        .height(height)
        .padding(iced::Padding::ZERO)
        .on_press(item.body_press())
        .style(on_look(
            part_style(ink, hover, is_open && !split),
            on,
            tokens,
        ));
    let control: Element<'a, Message> = if split {
        let chevron = signex_widgets::chevron::chevron(true, TS.caption, part_ink);
        let arrow = button(
            container(chevron)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(ARROW_W)
        .height(height)
        .padding(iced::Padding::ZERO)
        .on_press(item.pressed())
        .style(on_look(part_style(ink, hover, is_open), on, tokens));
        // Each part has its own tooltip: the arrow's may differ (#4039).
        let tip = |part: Element<'a, Message>, label| {
            chrome_tooltip(part, t!(i18n, label), hover, border, ink)
        };
        row![
            tip(body.boxed(), item.label),
            tip(arrow.boxed(), item.menu_label())
        ]
        .align_y(Alignment::Center)
        .boxed()
    } else {
        chrome_tooltip(body.boxed(), t!(i18n, item.label), hover, border, ink)
    };
    container(control).width(width).clip(true).boxed()
}
