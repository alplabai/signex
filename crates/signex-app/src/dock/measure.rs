//! Real text measurement for the collapsed rail, the dock tab strip and the
//! document tab strip's overflow (`tab_bar::overflow`).

use iced::advanced::text::{self, Paragraph as _};
use iced::{Pixels, Size};

type Para = <iced::Renderer as text::Renderer>::Paragraph;

/// Width in px of `label` on one line at `size`, shaped by the font system.
pub(super) fn text_width(label: &str, size: f32) -> f32 {
    text_width_in(label, size, signex_widgets::ui_font::regular())
}

/// [`text_width`] in `font`.
pub(crate) fn text_width_in(label: &str, size: f32, font: iced::Font) -> f32 {
    text_width_shaped(label, size, font, text::Shaping::Basic)
}

/// [`text_width_in`] with `shaping`: a text input draws its value and
/// placeholder with [`text::Shaping::Advanced`].
pub(crate) fn text_width_shaped(
    label: &str,
    size: f32,
    font: iced::Font,
    shaping: text::Shaping,
) -> f32 {
    // `main` loads the app's faces before any view; a test measures with
    // them too, whichever test runs first.
    #[cfg(test)]
    crate::layout_probe::load_app_fonts();
    let para = Para::with_text(text::Text {
        content: label,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font,
        align_x: text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping,
        wrapping: text::Wrapping::None,
        ellipsis: text::Ellipsis::None,
        hint_factor: None,
    });
    para.min_width()
}
