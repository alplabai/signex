//! What the dialogs drawn by `kit::modal` share: the spec of a card that
//! keeps its design width (capped to the window), drags by its title bar
//! with the app's drag message and offset, and is the whole window once the
//! dialog is detached into an OS window of its own.

use signex_widgets::Label;

use crate::app::state::ModalId;
use crate::app::{Message, OverlayMsg, Signex};
use crate::kit::modal::{ModalKeys, ModalSize, ModalSpec};

impl Signex {
    /// The spec of the in-window or detached card of `modal`: `title` in the
    /// title bar, `close` for the X and Esc, the width of `design` capped to
    /// the window, and a body that pads and scrolls itself (`own_scroll`),
    /// since the window sizing (`modal_sizing`) measures those bodies.
    pub(in crate::app::view) fn kit_dialog_spec<'a>(
        &self,
        id: &'static str,
        modal: ModalId,
        title: Label<'a>,
        close: Message,
        design: (f32, f32),
    ) -> ModalSpec<'a, Message> {
        kit_dialog_spec(self, id, modal, title, close, design)
    }

    /// The spec of the card of a dialog drawn in the main window at a fixed
    /// design size: `design.0` capped to the window, `design.1` as designed,
    /// and a body that pads and scrolls itself (`own_scroll`). It is placed by
    /// `wrap_centred_dialog` or `wrap_dialog`, as before, so its position is
    /// unchanged. Its keys are not registered: Esc and Enter stay with the
    /// Esc ladder and the dialog's own claims.
    pub(in crate::app::view) fn kit_sized_spec<'a>(
        &self,
        id: &'static str,
        title: Label<'a>,
        close: Message,
        design: (f32, f32),
    ) -> ModalSpec<'a, Message> {
        kit_sized_spec(self, id, title, close, design)
    }

    /// The spec of a detachable dialog that a window-wide wrapper places
    /// (`wrap_dialog`): with `in_window` (its card width and height) it is
    /// that card, dragged by its title bar; with `None` it is the whole OS
    /// window, no title bar. Its keys are not registered, as for
    /// [`Self::kit_sized_spec`].
    pub(in crate::app::view) fn kit_detachable_spec<'a>(
        &self,
        id: &'static str,
        modal: ModalId,
        title: Label<'a>,
        close: Message,
        in_window: Option<(f32, f32)>,
    ) -> ModalSpec<'a, Message> {
        kit_detachable_spec(self, id, modal, title, close, in_window)
    }

    /// The keys of `modal`'s spec while its card paints in the main window:
    /// Esc is `close`; Enter does nothing (swallowed, never the keymap's).
    pub(crate) fn kit_dialog_keys(
        &self,
        id: &'static str,
        modal: ModalId,
        close: Message,
    ) -> Option<ModalKeys<Message>> {
        kit_dialog_keys(self, id, modal, close)
    }
}

fn kit_dialog_spec<'a>(
    app: &Signex,
    id: &'static str,
    modal: ModalId,
    title: Label<'a>,
    close: Message,
    design: (f32, f32),
) -> ModalSpec<'a, Message> {
    let detached = app.modal_detached(modal);
    let width = crate::kit::fit_to_window(app.ui_state.window_size, (design.0, 0.0)).0;
    let spec = ModalSpec::new(id, title, ModalSize::Medium, close)
        .sized(width, None)
        .own_scroll()
        .windowed(detached);
    if detached {
        return spec;
    }
    let (x, y) = app.interaction_state.last_mouse_pos;
    let offset = app
        .ui_state
        .modal_offsets
        .get(&modal)
        .copied()
        .unwrap_or_default();
    spec.draggable(
        Message::Overlay(OverlayMsg::ModalDragStart { modal, x, y }),
        offset,
    )
}

fn kit_sized_spec<'a>(
    app: &Signex,
    id: &'static str,
    title: Label<'a>,
    close: Message,
    design: (f32, f32),
) -> ModalSpec<'a, Message> {
    let width = super::widgets::modal_card_width(app.ui_state.window_size, design.0);
    ModalSpec::new(id, title, ModalSize::Medium, close)
        .sized(width, Some(design.1))
        .own_scroll()
}

fn kit_detachable_spec<'a>(
    app: &Signex,
    id: &'static str,
    modal: ModalId,
    title: Label<'a>,
    close: Message,
    in_window: Option<(f32, f32)>,
) -> ModalSpec<'a, Message> {
    let spec = ModalSpec::new(id, title, ModalSize::Medium, close).own_scroll();
    let Some((width, height)) = in_window else {
        return spec.windowed(true);
    };
    let (x, y) = app.interaction_state.last_mouse_pos;
    let offset = app
        .ui_state
        .modal_offsets
        .get(&modal)
        .copied()
        .unwrap_or_default();
    spec.sized(width, Some(height)).draggable(
        Message::Overlay(OverlayMsg::ModalDragStart { modal, x, y }),
        offset,
    )
}

fn kit_dialog_keys(
    app: &Signex,
    id: &'static str,
    modal: ModalId,
    close: Message,
) -> Option<ModalKeys<Message>> {
    (!app.modal_detached(modal)).then(|| ModalKeys {
        id,
        escape: close,
        enter: None,
    })
}
