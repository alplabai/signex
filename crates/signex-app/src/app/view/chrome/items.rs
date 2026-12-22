//! The title bar's trailing items (#3072): one fixed square per item an
//! installed extension added, in install order and then each extension's
//! own order (#3892), after the theme toggle and before the window
//! controls, and the popover the open one shows below it. With no item the
//! title bar is the built-in one: no square, no width, no layer. An item
//! sized to its content or split (#4039) is drawn by `item_faces`, at the
//! width `item_sizes` gives it.

use iced::widget::{Row, Space, container, mouse_area};
use iced::{Alignment, Background, Border, Color, Element, Length, Widget as _};
use signex_widgets::button;

use super::SP;
use super::graphite::{THEME_W, chrome_tooltip};
use super::item_ring::{circle_radius, ringed};
use super::item_sizes::{control_w, square_h};
use crate::app::{Message, Signex, UiMsg};
use crate::extension::{TitleBarItem, TitleBarItemShape};
use crate::styles::tokens::resolve;
use crate::styles::{Radii, ti};

/// Side of an item's square, unless the item was added with its own: the
/// theme toggle's width.
pub(super) const ITEM_W: f32 = THEME_W;
/// Gap before each item.
pub(super) const ITEM_GAP: f32 = SP.s;
/// How far a popover card reaches up over the title bar's bottom edge.
const POPOVER_OVERLAP: f32 = 4.0;
/// Distance from the window's top to a popover card's top edge: 34, the
/// card over the bar's bottom 4 px (#4171).
pub(super) const POPOVER_TOP: f32 = crate::menu_bar::MENU_BAR_HEIGHT - POPOVER_OVERLAP;
/// Padding of a popover card that holds menu rows: the menu rows' inset.
pub(super) const MENU_POPOVER_PAD: f32 = 4.0;

/// Width `count` square items take in the right cluster
/// (`item_sizes::ItemSizes::total` of squares).
#[cfg(test)]
pub(super) fn items_width(count: usize) -> f32 {
    count as f32 * (ITEM_W + ITEM_GAP)
}

/// Distance from the window's right edge to the right edge of square item
/// `index` of `count`, with `trailing_w` of window controls
/// (`item_sizes::ItemSizes::right_inset` of squares).
#[cfg(test)]
pub(super) fn item_right_inset(index: usize, count: usize, trailing_w: f32) -> f32 {
    trailing_w + super::graphite::CLUSTER_PAD + items_width(count.saturating_sub(index + 1))
}

impl Signex {
    /// The items' squares, each after a gap, in their order; `None` with no
    /// item.
    pub(super) fn title_bar_items_row(&self, ink: Color) -> Option<Element<'_, Message>> {
        title_bar_items_row(self, ink)
    }

    /// One item's square: the extension's control clipped inside it, the
    /// square's press toggling the popover, its label as the tooltip.
    fn title_bar_item<'a>(&'a self, item: TitleBarItem<'a>, ink: Color) -> Element<'a, Message> {
        title_bar_item(self, item, ink)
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
    // A hidden item takes no width and no press (#4039).
    let items = app.extensions.visible_title_bar_items();
    if items.is_empty() {
        return None;
    }
    let sizes = app.title_bar_item_sizes(app.unsaved_pill_size());
    let mut strip: Row<Element<'_, Message>> = Row::new().align_y(Alignment::Center);
    for (index, item) in items.into_iter().enumerate() {
        // An item whose text is dropped, and not split, is its square.
        let square = !item.shape.is_split() && (item.shape.text().is_none() || !sizes.with_text());
        let face = if square {
            app.title_bar_item(item, ink)
        } else {
            app.title_bar_shaped_item(item, ink, sizes.width(index), sizes.with_text())
        };
        strip = strip.push(Space::new().width(ITEM_GAP).boxed()).push(face);
    }
    Some(strip.boxed())
}

fn title_bar_item<'a>(app: &'a Signex, item: TitleBarItem<'a>, ink: Color) -> Element<'a, Message> {
    let is_open = item.is_open();
    let tokens = &app.document_view.panel_ctx.tokens;
    let hover = ti(tokens.hover);
    let border = ti(tokens.border);
    let cx = app.title_bar_view_context();
    let on = item.is_on(cx);
    // The control's own presses are not delivered (`TitleBarView`).
    let face = item.control(cx).map(|_| Message::Ui(UiMsg::Noop));
    let width = control_w(item.shape);
    let square = button(
        container(face)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .clip(true),
    )
    .width(width)
    .height(square_h(item.shape))
    .padding(iced::Padding::ZERO)
    .on_press(item.body_press())
    .style(super::item_faces::on_look(
        square_face(hover, ink, is_open, square_radius(item.shape, width)),
        on,
        tokens,
    ));
    // The ring sits outside the clipped square, over the gap around it.
    let ring = open_ring(item.shape, is_open, tokens);
    chrome_tooltip(
        ringed(container(square).clip(true).boxed(), ring),
        item.tooltip(cx),
        hover,
        border,
        ink,
    )
}

/// Corner radius of a bare control `width` wide: a circle for a round
/// item, else the control radius.
pub(super) fn square_radius(shape: TitleBarItemShape, width: f32) -> f32 {
    if shape.is_round() {
        circle_radius(width)
    } else {
        Radii::GRAPHITE.control
    }
}

/// The ring a bare control of `shape` shows: the theme's selected colour
/// around a round item while `is_open`, else none.
pub(super) fn open_ring(
    shape: TitleBarItemShape,
    is_open: bool,
    tokens: &signex_types::theme::ThemeTokens,
) -> Option<Color> {
    (shape.is_round() && is_open).then(|| resolve(tokens).selected)
}

/// The popover card's padding and whether it clips its content: padded
/// and unclipped as always; for a menu popover [`MENU_POPOVER_PAD`] and
/// unclipped; for a shape without popover padding no padding and clipped
/// to the card's bounds (a rectangle: the clip does not follow the card's
/// rounded corners).
pub(super) fn popover_frame(shape: TitleBarItemShape) -> (iced::Padding, bool) {
    if !shape.has_popover_padding() {
        (iced::Padding::ZERO, true)
    } else if shape.is_menu_popover() {
        (iced::Padding::from(MENU_POPOVER_PAD), false)
    } else {
        (iced::Padding::from(SP.m), false)
    }
}

/// A bare control's face: the `hover` fill while hovered, pressed or
/// `is_open`, at `radius`.
pub(super) fn square_face(
    hover: Color,
    ink: Color,
    is_open: bool,
    radius: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    move |_: &iced::Theme, status| button::Style {
        background: (is_open
            || matches!(status, button::Status::Hovered | button::Status::Pressed))
        .then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

fn title_bar_popover_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Element<'_, Message>> {
    if app.ui_state.main_window_id != Some(window_id) {
        return None;
    }
    let open = app.extensions.open_title_bar_item()?;
    let items = app.extensions.visible_title_bar_items();
    let (index, item) = items
        .into_iter()
        .enumerate()
        .find(|(_, item)| item.key == open)?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let fullscreen = app.ui_state.main_window_is_fullscreen();
    let (_, trailing_w) =
        super::buttons::extents_for(&app.window_controls_layout(), fullscreen, true);
    let body = item
        .popover(app.title_bar_view_context())
        .map(Message::Extension);
    let (padding, clip) = popover_frame(item.shape);
    let card = container(body)
        .padding(padding)
        .clip(clip)
        .style(crate::kit::chrome_faces::strips::floating_card_face(tokens));
    // The card claims the pointer, so a press on it does not close it.
    let card = mouse_area(card).interaction(iced::mouse::Interaction::Idle);
    let placed = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: POPOVER_TOP,
            right: app
                .title_bar_item_sizes(app.unsaved_pill_size())
                .right_inset(index, trailing_w),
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
