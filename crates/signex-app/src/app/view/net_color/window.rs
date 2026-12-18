//! The F5 palette's own window (mockup row 71, #2927). The window opens at
//! the card's size; when it is larger (maximised, or dragged larger) the
//! title bar and the body stay that size, a card centred on the theme scrim,
//! instead of stretching across the window.

use iced::widget::{Widget, container};
use iced::{Element, Length, Size};

use crate::app::state::ModalId;
use crate::app::{Message, Signex};
use crate::kit::surface;
use crate::styles::{ti, tokens::resolve};

impl Signex {
    /// `framed` (the title bar, when the window draws one, over the palette
    /// body) as a card of [`Self::net_color_palette_card_size`], centred.
    pub(in crate::app::view) fn view_net_color_palette_window<'a>(
        &'a self,
        framed: Element<'a, Message>,
        borderless: bool,
    ) -> Element<'a, Message> {
        view_net_color_palette_window(self, framed, borderless)
    }

    /// The palette card's size in layout units: the size its window opens
    /// at now (content, title bar, monitor fit), so a window of that size
    /// shows no scrim.
    pub(crate) fn net_color_palette_card_size(&self, borderless: bool) -> Size {
        net_color_palette_card_size(self, borderless)
    }
}

fn view_net_color_palette_window<'a>(
    app: &'a Signex,
    framed: Element<'a, Message>,
    borderless: bool,
) -> Element<'a, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let card = app.net_color_palette_card_size(borderless);
    let sized = container(framed)
        .width(Length::Fill.max(card.width))
        .height(Length::Fill.max(card.height));
    let scrim = resolve(tokens).scrim;
    let dimmed = container(sized)
        .center(Length::Fill)
        .style(surface::fill(Some(scrim)));
    // The scrim dims the window's own surface, as an in-window modal's
    // dims the app.
    let paper = ti(tokens.paper);
    container(dimmed)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(surface::fill(Some(paper)))
        .boxed()
}

fn net_color_palette_card_size(app: &Signex, borderless: bool) -> Size {
    let open = app.dialog_window_size_of(ModalId::NetColorPalette, None, borderless);
    let scale = app.ui_state.ui_scale;
    if scale > 0.0 && scale.is_finite() {
        Size::new(open.width / scale, open.height / scale)
    } else {
        open
    }
}
