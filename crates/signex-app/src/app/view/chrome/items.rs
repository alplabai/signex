//! The title bar's trailing items (#3072): one fixed square per item an
//! installed extension added, in install order and then each extension's
//! own order (#3892), after the theme toggle and before the window
//! controls, and the popover the open one shows below it. With no item the
//! title bar is the built-in one: no square, no width, no layer.

use iced::widget::{Row, Space, container, mouse_area};
use iced::{Alignment, Background, Border, Color, Element, Length, Widget as _};
use signex_i18n::t;
use signex_widgets::button;

use super::SP;
use super::graphite::{CLUSTER_PAD, THEME_W, chrome_tooltip};
use crate::app::{Message, Signex, UiMsg};
use crate::extension::{DocumentReader, TitleBarItem, ViewContext};
use crate::styles::{ChromeMetrics, Radii, ti};

/// Side of an item's square: the theme toggle's width.
pub(super) const ITEM_W: f32 = THEME_W;
/// Gap before each item.
pub(super) const ITEM_GAP: f32 = SP.s;
/// Gap between the title bar and a popover.
const POPOVER_GAP: f32 = SP.xs;

/// Width `count` items take in the right cluster.
pub(super) fn items_width(count: usize) -> f32 {
    count as f32 * (ITEM_W + ITEM_GAP)
}

/// Distance from the window's right edge to the right edge of item `index`
/// of `count`, with `trailing_w` of window controls.
pub(super) fn item_right_inset(index: usize, count: usize, trailing_w: f32) -> f32 {
    trailing_w + CLUSTER_PAD + items_width(count.saturating_sub(index + 1))
}

impl Signex {
    /// The items' squares, each after a gap, in their order; `None` with no
    /// item.
    pub(super) fn title_bar_items_row(&self, ink: Color) -> Option<Element<'_, Message>> {
        title_bar_items_row(self, ink)
    }

    /// One item's square: the extension's control clipped inside it, the
    /// square's press toggling the popover, its label as the tooltip.
    fn title_bar_item<'a>(
        &'a self,
        item: TitleBarItem<'a>,
        is_open: bool,
        ink: Color,
    ) -> Element<'a, Message> {
        title_bar_item(self, item, is_open, ink)
    }

    /// The open item's popover below its square, over a transparent
    /// click-outside layer that closes it. Main window only, like the title
    /// bar.
    pub(in crate::app::view) fn title_bar_popover_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        title_bar_popover_overlay(self, window_id)
    }
}

fn title_bar_items_row(app: &Signex, ink: Color) -> Option<Element<'_, Message>> {
    let items = app.extensions.title_bar_items();
    if items.is_empty() {
        return None;
    }
    let open = app.extensions.open_title_bar_item();
    let mut strip: Row<Element<'_, Message>> = Row::new().align_y(Alignment::Center);
    for item in items {
        let is_open = open == Some(item.key);
        strip = strip
            .push(Space::new().width(ITEM_GAP).boxed())
            .push(app.title_bar_item(item, is_open, ink));
    }
    Some(strip.boxed())
}

fn title_bar_item<'a>(
    app: &'a Signex,
    item: TitleBarItem<'a>,
    is_open: bool,
    ink: Color,
) -> Element<'a, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let hover = ti(tokens.hover);
    let border = ti(tokens.border);
    // The control's own presses are not delivered (`TitleBarView`).
    let face = item
        .control(ViewContext::new(tokens, i18n).with_documents(DocumentReader::of(app)))
        .map(|_| Message::Ui(UiMsg::Noop));
    let square = button(
        container(face)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .clip(true),
    )
    .width(ITEM_W)
    .height(ChromeMetrics::DEFAULT.field)
    .padding(iced::Padding::ZERO)
    .on_press(item.pressed())
    .style(move |_: &iced::Theme, status| button::Style {
        background: (is_open
            || matches!(status, button::Status::Hovered | button::Status::Pressed))
        .then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..button::Style::default()
    });
    chrome_tooltip(
        container(square).clip(true).boxed(),
        t!(i18n, item.label),
        hover,
        border,
        ink,
    )
}

fn title_bar_popover_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Element<'_, Message>> {
    if app.ui_state.main_window_id != Some(window_id) {
        return None;
    }
    let open = app.extensions.open_title_bar_item()?;
    let items = app.extensions.title_bar_items();
    let count = items.len();
    let (index, item) = items
        .into_iter()
        .enumerate()
        .find(|(_, item)| item.key == open)?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let fullscreen = app.ui_state.main_window_is_fullscreen();
    let (_, trailing_w) =
        super::buttons::extents_for(&app.window_controls_layout(), fullscreen, true);
    let cx = ViewContext::new(tokens, app.ui_state.i18n.as_ref())
        .with_documents(DocumentReader::of(app));
    let body = item.popover(cx).map(Message::Extension);
    let card = container(body)
        .padding(SP.m)
        .style(crate::styles::modal_card(tokens));
    // The card claims the pointer, so a press on it does not close it.
    let card = mouse_area(card).interaction(iced::mouse::Interaction::Idle);
    let placed = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: crate::menu_bar::MENU_BAR_HEIGHT + POPOVER_GAP,
            right: item_right_inset(index, count, trailing_w),
            bottom: 0.0,
            left: 0.0,
        })
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top)
        .boxed();
    let outside = Signex::dismiss_layer_tinted(item.dismissed(), Color::TRANSPARENT);
    Some(
        iced::widget::Stack::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .push(outside)
            .push(placed)
            .boxed(),
    )
}
