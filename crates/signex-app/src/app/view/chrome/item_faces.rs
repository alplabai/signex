//! A title bar item sized to its content or split (#4039): the extension's
//! control in its square, then the item's text while the title bar has room
//! for it, and a split item's menu arrow after that body. A split item's
//! body press goes to the item's `update`; its arrow, like a whole square,
//! opens and closes the popover.
//!
//! The item is one framed control, like a text field: the field fill inside
//! a hairline of the field border, or the selected fill alone, with no
//! outline, while it is on (#4171). A
//! split item's body and arrow share that one frame, a hairline between
//! them; each part keeps its own hover and press inside it. The parts fill
//! the whole frame, so every pixel of it takes a press; the outline and the
//! divider are drawn over them in a layer that takes no events.

use iced::widget::{Space, container, row, stack};
use iced::{Alignment, Color, Element, Length, Widget as _};
use signex_i18n::t;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::graphite::chrome_tooltip;
use super::item_sizes::{
    ARROW_GLYPH, ARROW_W, ITEM_TEXT_SIZE, TEXT_CELL_LEAD, control_w, text_cell_w,
};
use crate::app::{Message, Signex, UiMsg};
use crate::extension::TitleBarItem;
use crate::kit::{inset, surface};
use crate::styles::tokens::{input_border, resolve};
use crate::styles::{HAIRLINE, Radii, ti};

/// Height of a shaped item's frame: the 24 px the title bar's framed items
/// are ruled at (#4039). A title bar metric of its own, not a list row's.
pub(super) const SHAPED_H: f32 = 24.0;
/// Corner radius of a shaped item's frame.
pub(super) const SHAPED_RADIUS: f32 = Radii::GRAPHITE.small;

impl Signex {
    /// The item `width` wide: its control, its text when `with_text`, and a
    /// split item's arrow, with its label as the tooltip (the arrow's own,
    /// when it has one).
    pub(super) fn title_bar_shaped_item<'a>(
        &'a self,
        item: TitleBarItem<'a>,
        ink: Color,
        width: f32,
        with_text: bool,
    ) -> Element<'a, Message> {
        title_bar_shaped_item(self, item, ink, width, with_text)
    }
}

/// A part's face inside the frame: no fill of its own until hovered,
/// pressed or `lit`, then `hover`, rounded at the frame's `corners` only.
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

/// The fill a part takes while hovered, pressed or its popover is open:
/// the hover colour, or while the item is `on` the theme's hover over a
/// selected fill (`selected_hover`), so the selected ink stays legible.
pub(super) fn part_hover(tokens: &ThemeTokens, on: bool) -> Color {
    if on {
        resolve(tokens).selected_hover
    } else {
        ti(tokens.hover)
    }
}

/// The ground of a shaped item: the field fill, or the selected fill while
/// `on`, at [`SHAPED_RADIUS`]. Its outline is [`shaped_outline`], drawn over
/// the parts.
pub(super) fn shaped_fill(
    tokens: &ThemeTokens,
    on: bool,
) -> impl Fn(&iced::Theme) -> container::Style + 'static {
    let resolved = resolve(tokens);
    let fill = if on {
        resolved.selected
    } else {
        resolved.field
    };
    surface::rounded_fill(Some(fill), SHAPED_RADIUS)
}

/// The outline of a shaped item: the text fields' hairline at
/// [`SHAPED_RADIUS`], no fill; none while the item is `on`, which shows the
/// selected fill alone (#4171).
pub(super) fn shaped_outline(
    tokens: &ThemeTokens,
    on: bool,
) -> impl Fn(&iced::Theme) -> container::Style + 'static {
    let framed = surface::framed(None, input_border(tokens), SHAPED_RADIUS);
    move |theme: &iced::Theme| {
        if on {
            container::Style::default()
        } else {
            framed(theme)
        }
    }
}

/// The font size the arrow's chevron is drawn for: the one whose box is
/// [`ARROW_GLYPH`] (#4171).
pub(super) fn arrow_chevron_font() -> f32 {
    ARROW_GLYPH / signex_widgets::chevron::SIDE_EM
}

/// `base` drawn on while `on` (#4039): the selected fill and ink of the
/// theme, the look of a selected chip or tab. A square item's; a shaped
/// item's frame takes the selected fill instead ([`shaped_fill`]).
pub(super) fn on_look(
    base: impl Fn(&iced::Theme, button::Status) -> button::Style + 'static,
    on: bool,
    tokens: &ThemeTokens,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let resolved = resolve(tokens);
    crate::kit::button::lit(base, on, resolved.selected, resolved.selected_ink)
}

/// The layer over a shaped item's parts: its outline while not `on`, and a
/// split item's divider on the arrow's first column, inside the outline's
/// top and bottom hairlines. It holds no control, so every press goes to
/// the parts below.
fn shaped_overlay<'a>(tokens: &ThemeTokens, split: bool, on: bool) -> Element<'a, Message> {
    let inside: Element<'a, Message> = if split {
        row![
            Space::new().width(Length::Fill),
            crate::kit::divider::vertical(tokens),
            Space::new().width(ARROW_W - HAIRLINE)
        ]
        .height(Length::Fill)
        .boxed()
    } else {
        Space::new().boxed()
    };
    container(inside)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(inset::vertical(HAIRLINE))
        .style(shaped_outline(tokens, on))
        .boxed()
}

fn title_bar_shaped_item<'a>(
    app: &'a Signex,
    item: TitleBarItem<'a>,
    ink: Color,
    width: f32,
    with_text: bool,
) -> Element<'a, Message> {
    let is_open = item.is_open();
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
    let part_fill = part_hover(tokens, on);
    // The control's own presses are not delivered (`TitleBarView`).
    let face = item.control(cx).map(|_| Message::Ui(UiMsg::Noop));
    // The text as the view words it now, the one the width was measured on.
    let shown = if with_text { item.text(cx) } else { None };
    // With its text the control sits in the narrower cell after a lead,
    // so its icon is 8 from the frame and 5 from the text (#4171).
    let (lead, icon_w) = if shown.is_some() {
        (TEXT_CELL_LEAD, text_cell_w(item.shape))
    } else {
        (0.0, control_w(item.shape))
    };
    let icon = container(face)
        .width(icon_w)
        .height(Length::Fill)
        .center_x(icon_w)
        .center_y(Length::Fill)
        .clip(true);
    let mut content =
        row![Space::new().width(lead).boxed(), icon.boxed()].align_y(Alignment::Center);
    if let Some(shown) = shown {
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
        iced::border::left(SHAPED_RADIUS)
    } else {
        iced::border::radius(SHAPED_RADIUS)
    };
    // The body takes what the arrow leaves of `width`.
    let body = button(container(content).height(Length::Fill).clip(true))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding::ZERO)
        .on_press(item.body_press())
        .style(part_style(
            part_ink,
            part_fill,
            is_open && !split,
            body_corners,
        ));
    let parts: Element<'a, Message> = if split {
        let chevron = signex_widgets::chevron::chevron(true, arrow_chevron_font(), part_ink);
        let arrow = button(
            container(chevron)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding::ZERO.left(HAIRLINE))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        // The arrow fills the last `ARROW_W` of the item, the divider's
        // column and the outline's right hairline included; the glyph is
        // centred right of the divider, `ARROW_PAD` either side.
        .width(ARROW_W)
        .height(Length::Fill)
        .padding(iced::Padding::ZERO)
        .on_press(item.pressed())
        .style(part_style(
            part_ink,
            part_fill,
            is_open,
            iced::border::Radius::default().right(SHAPED_RADIUS),
        ));
        // Each part has its own tooltip: the arrow's may differ (#4039).
        // The body's may be worded at run time; the arrow keeps its label.
        let tip =
            |part: Element<'a, Message>, label| chrome_tooltip(part, label, hover, border, ink);
        row![
            tip(body.boxed(), item.tooltip(cx)),
            tip(arrow.boxed(), t!(i18n, item.menu_label()))
        ]
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .boxed()
    } else {
        chrome_tooltip(body.boxed(), item.tooltip(cx), hover, border, ink)
    };
    let ground = container(parts)
        .width(width)
        .height(SHAPED_H)
        .style(shaped_fill(tokens, on))
        .clip(true);
    stack![ground.boxed(), shaped_overlay(tokens, split, on)]
        .width(width)
        .height(SHAPED_H)
        .boxed()
}
