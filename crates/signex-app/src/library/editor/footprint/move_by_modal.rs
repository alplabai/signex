//! v0.14 — "Move Selection By" typed-delta modal for the footprint editor.
//!
//! The user types an exact (dx, dy) mm offset instead of nudging by the
//! active grid step. Confirm feeds the parsed delta into the same
//! `footprint_nudge_selection` helper the one-step nudge uses (history
//! snapshot, `nudge_pads`, sketch mirror, primitive re-sync).
//!
//! The card is the shared `library::editor::move_by` one (the symbol
//! editor opens it too, #2602), X focused when the dialog opens
//! ([`focus_x_field`], returned by the footprint dispatcher). Mounted by
//! `app/view/overlays/bars.rs` (`footprint_move_by_overlay`), which draws
//! nothing while `move_by_modal` is `None`.

use iced::{Element, Task};

use signex_i18n::I18n;
use signex_types::theme::ThemeTokens;

use crate::app::FootprintDocument;
use crate::library::editor::move_by::{self, MoveByEvent};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// Widget id of the X field, focused when the dialog opens.
const X_FIELD: &str = "footprint.move_by.x";

/// Focus the X field and select its text: the task the footprint
/// dispatcher returns when the dialog opens.
pub fn focus_x_field<T: 'static>() -> Task<T> {
    move_by::focus_x_field(X_FIELD)
}

/// The footprint message the card's `event` is.
fn footprint_msg(event: MoveByEvent) -> FootprintEditorMsg {
    match event {
        MoveByEvent::XEdited(v) => FootprintEditorMsg::MoveBySetX(v),
        MoveByEvent::YEdited(v) => FootprintEditorMsg::MoveBySetY(v),
        MoveByEvent::Confirmed => FootprintEditorMsg::MoveByConfirm,
        MoveByEvent::Cancelled => FootprintEditorMsg::MoveByCancel,
    }
}

/// Build the Move-By modal card for the active footprint editor, at
/// `scale`. Returns `None` when the modal is closed (`move_by_modal` is
/// `None`), so the call site can no-op cleanly.
pub fn view_move_by_modal<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    scale: crate::styles::TextScale,
) -> Option<Element<'a, LibraryMessage>> {
    let modal = editor.gui.state.move_by_modal.as_ref()?;
    let path = editor.path.clone();
    let wrap = move |event| LibraryMessage::PrimitiveEditorEvent {
        path: path.clone(),
        msg: PrimitiveEdit::Footprint(footprint_msg(event)),
    };
    Some(move_by::view_card(
        modal,
        X_FIELD,
        wrap,
        (tokens, i18n),
        scale,
    ))
}
