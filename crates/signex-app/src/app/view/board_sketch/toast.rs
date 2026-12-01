//! The error toast of a refused board sketch commit (mockup row 110), just
//! above the mode bar at the canvas's bottom left: why the board did not
//! take the sketch and, for a profile that is not closed, where it is open,
//! as a link that frames it on the canvas. Its close button dismisses it.
//! The card is the shared toast's (#3350).

use iced::{Element, Length};
use signex_i18n::{I18n, RenderTranslatable as _, ids, t};
#[cfg(test)]
use signex_types::theme::ThemeId;
use signex_types::theme::ThemeTokens;

use crate::app::state::BoardSketchRefusalToast;
use crate::app::toast::{ToastCard, ToastDismiss, ToastLink, ToastTone};
use crate::app::{BoardSketchMsg, Message, PcbMsg};
use crate::styles::TypeScale;

const TS: TypeScale = TypeScale::DEFAULT;
/// The widest the toast grows, in body-text sizes; longer text wraps.
const TOAST_MAX_BODIES: f32 = 40.0;

fn sketch(event: BoardSketchMsg) -> Message {
    Message::Pcb(PcbMsg::Sketch(event))
}

/// The toast: the error glyph, the sentence with the place link on the line
/// below it when there is a place ("Zoom to the gap" on hover), and the
/// close button ("Dismiss"). The link sits under the sentence, as wide as
/// it: beside it the link was squeezed into a narrow column that wrapped
/// over three lines (#3391).
pub(super) fn refusal_toast<'a>(
    toast: &BoardSketchRefusalToast,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, Message> {
    let mut card = ToastCard::new(ToastTone::Error, toast.sentence.localized(i18n))
        .width(Length::Fit.max(TS.body * TOAST_MAX_BODIES))
        .link_below()
        .dismiss(ToastDismiss {
            tip: t!(i18n, ids::BOARD_SKETCH_REFUSED_DISMISS),
            on_press: sketch(BoardSketchMsg::RefusalToastDismissed),
        });
    if let Some(gap) = toast.gap.as_ref() {
        card = card.link(ToastLink {
            label: gap.place_label().localized(i18n),
            tip: t!(i18n, ids::BOARD_SKETCH_REFUSED_PLACE_TOOLTIP),
            on_press: sketch(BoardSketchMsg::RefusalGapClicked),
        });
    }
    card.view(tokens)
}

#[cfg(test)]
mod tests {
    use iced::Size;
    use signex_i18n::Translatable;
    use signex_types::pcb::Point;
    use signex_types::theme::theme_tokens;

    use super::*;
    use crate::app::state::RefusedGap;
    use crate::layout_probe::{find, lay_out_texts};

    /// #3391: the place link sits on one line under the sentence, not
    /// squeezed into a column beside it.
    #[test]
    fn the_place_link_is_one_line_under_the_sentence() {
        let tokens = theme_tokens(ThemeId::DEFAULT);
        let i18n = I18n::en_us();
        let toast = BoardSketchRefusalToast {
            sentence: Translatable::new(ids::BOARD_SKETCH_REFUSED_OUTLINE_NOT_CLOSED),
            gap: Some(RefusedGap {
                at: Point { x: 0.0, y: 20.75 },
                gap_mm: Some(41.5),
            }),
        };
        let texts: Vec<_> = lay_out_texts(
            refusal_toast(&toast, &tokens, &i18n),
            Size::new(1400.0, 900.0),
        )
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect();
        let sentence = find(
            &texts,
            "The sketch was not applied to the board: the outline is not closed.",
        );
        let place = find(&texts, "Gap at (0.00, 20.75) mm");
        assert!(
            place.bounds.y >= sentence.bounds.y + sentence.bounds.height,
            "the link is below the sentence: {texts:#?}"
        );
        assert!(
            place.bounds.height < 2.0 * TS.body * 1.2,
            "the link is one line: {texts:#?}"
        );
        assert!(
            (place.bounds.x - sentence.bounds.x).abs() < 0.5,
            "the link starts where the sentence starts: {texts:#?}"
        );
    }
}
