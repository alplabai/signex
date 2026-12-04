//! The frame of a dialog's live preview (mockup rows 66 and 69), drawn by
//! the kit (`kit::preview_frame`): a bordered paper panel with a caption,
//! an optional corner control and the drawing.

use iced::Element;
use signex_i18n::Localized;
use signex_types::theme::ThemeTokens;

/// `drawing` in the preview frame, under `caption` and beside `corner`.
pub(crate) fn preview_frame<'a, M: 'a>(
    caption: Localized,
    drawing: Element<'a, M>,
    corner: Option<Element<'a, M>>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    crate::kit::preview_frame(tokens, caption, drawing, corner)
}
