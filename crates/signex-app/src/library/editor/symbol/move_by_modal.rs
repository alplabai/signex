//! The Move Selection By dialog of the symbol editor (#2602): the shared
//! `library::editor::move_by` card over the symbol's `gui.move_by`.
//! Mounted by `app/view/overlays/bars.rs` (`symbol_move_by_overlay`),
//! which draws nothing while the dialog is closed.

use std::path::Path;

use iced::{Element, Task};

use signex_i18n::I18n;
use signex_types::theme::ThemeTokens;

use crate::app::SymbolDocument;
use crate::library::editor::move_by;
use crate::library::messages::{LibraryMessage, PrimitiveEdit, SymbolEditorMsg};

/// Widget id of the X field, focused when the dialog opens.
const X_FIELD: &str = "symbol.move_by.x";

/// Focus the X field and select its text: the task the dispatcher returns
/// when the dialog opens.
pub fn focus_x_field<T: 'static>() -> Task<T> {
    move_by::focus_x_field(X_FIELD)
}

/// The dialog card for the symbol editor at `path`, at `scale`; `None`
/// while it is closed.
pub fn view_move_by_modal<'a>(
    editor: &'a SymbolDocument,
    path: &Path,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    scale: crate::styles::TextScale,
) -> Option<Element<'a, LibraryMessage>> {
    let modal = editor.gui.move_by.as_ref()?;
    let path = path.to_path_buf();
    let wrap = move |event| LibraryMessage::PrimitiveEditorEvent {
        path: path.clone(),
        msg: PrimitiveEdit::Symbol(SymbolEditorMsg::MoveBy(event)),
    };
    Some(move_by::view_card(
        modal,
        X_FIELD,
        wrap,
        (tokens, i18n),
        scale,
    ))
}
