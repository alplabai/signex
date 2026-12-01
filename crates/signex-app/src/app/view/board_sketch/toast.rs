//! The error toast of a refused board sketch commit (mockup row 110), just
//! above the mode bar at the canvas's bottom left: why the board did not
//! take the sketch and, for a profile that is not closed, where it is open,
//! as a link that frames it on the canvas. Its close button dismisses it.
//! The card is the shared toast's (#3350).

use iced::{Element, Length};
use signex_i18n::{I18n, RenderTranslatable as _, ids, t};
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

/// The toast: the error glyph, the sentence, the place link when there is
/// a place ("Zoom to the gap" on hover), and the close button ("Dismiss").
pub(super) fn refusal_toast<'a>(
    toast: &BoardSketchRefusalToast,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, Message> {
    let mut card = ToastCard::new(ToastTone::Error, toast.sentence.localized(i18n))
        .width(Length::Fit.max(TS.body * TOAST_MAX_BODIES))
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
