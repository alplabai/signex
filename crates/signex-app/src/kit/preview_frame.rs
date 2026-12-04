//! The frame of a dialog's live preview (mockup rows 66 and 69): a bordered
//! paper panel with a caption, an optional corner control and the drawing.

use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::surface;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The padding inside the frame: `SP.xs` above and below, `SP.s` at the
/// sides.
pub fn padding() -> Padding {
    Padding::from([SP.xs, SP.s])
}

/// `drawing` in the preview frame, under `caption` and beside `corner`.
pub fn preview_frame<'a, M: 'a>(
    tokens: &ThemeTokens,
    caption: impl Into<Label<'a>>,
    drawing: Element<'a, M>,
    corner: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let ink = resolve(tokens).ink4;
    let head = Row::<Element<'a, M>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            text(caption)
                .size(TS.caption)
                .color(ink)
                .width(Length::Fill)
                .boxed(),
        )
        .push(corner.unwrap_or_else(|| Space::new().boxed()));
    let body = Column::<Element<'a, M>>::new()
        .spacing(SP.xs)
        .push(head.boxed())
        .push(drawing);
    container(body)
        .padding(padding())
        .width(Length::Fill)
        .style(surface::paper_frame(tokens))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The caption sits inside the padding, the drawing under it and the
    /// corner control at the right end of the caption line.
    #[test]
    fn the_caption_leads_and_the_drawing_follows() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let laid = lay_out_texts(
                preview_frame::<()>(
                    &t,
                    UserText::new("Preview"),
                    text(UserText::new("drawing")).boxed(),
                    Some(text(UserText::new("Fit")).boxed()),
                ),
                iced::Size::new(400.0, 300.0),
            );
            let (caption, drawing, corner) = (
                find(&laid, "Preview"),
                find(&laid, "drawing"),
                find(&laid, "Fit"),
            );
            assert!((caption.bounds.x - SP.s).abs() < 0.5, "{id:?}");
            assert!(caption.bounds.y >= SP.xs - 0.5, "{id:?}");
            assert!(drawing.bounds.y > caption.bounds.y, "{id:?}");
            assert!(corner.bounds.x > 300.0, "{id:?}");
        }
        assert_eq!(padding(), Padding::from([SP.xs, SP.s]));
    }
}
