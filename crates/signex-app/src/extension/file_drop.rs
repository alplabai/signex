//! Which extension view takes a file dropped on the window: the same
//! views, in the same order, as an Esc (`escape.rs`).
//! `docs/EXTENSION_API.md`, "Files dropped on a surface", has the contract.

use std::path::Path;

use super::escape::{detached_key, escape_cx, shown_in_main};
use super::{DocumentReader, ExtensionMsg};
use crate::app::{Message, Signex};

/// The message the extension view in front of `window` sends for the
/// file `path`; `None` when no view is in front or none takes it, and
/// the host then handles the drop itself.
pub(crate) fn extension_file_drop(
    app: &Signex,
    window: iced::window::Id,
    path: &Path,
) -> Option<Message> {
    file_drop_answer(app, window, path).map(Message::Extension)
}

fn file_drop_answer(app: &Signex, window: iced::window::Id, path: &Path) -> Option<ExtensionMsg> {
    let ask = |view: &dyn super::ExtensionView, cx| view.file_dropped(cx, path);
    let cx = escape_cx(app);
    // A secondary window asks only the extension panel detached into it;
    // the full-window surface and the main panels are the main window's.
    if let Some(kind) = app.ui_state.windows.get(&window) {
        let key = detached_key(kind)?;
        return app.extensions.panel_answer(cx, |asked| asked == key, ask);
    }
    if let Some(kind) = app.full_window_surface() {
        let cx = cx.with_documents(DocumentReader::of(app));
        return app.extensions.full_window_answer(kind, cx, ask);
    }
    app.extensions.panel_answer(cx, shown_in_main(app), ask)
}
