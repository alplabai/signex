//! The `Signex` entry points onto the Esc ladder.

use super::*;

impl Signex {
    /// Resolve the Esc ladder against live state, or `None` when no
    /// overlay claims the key.
    ///
    /// The single entry point for the `Message::EscapePressed` handler
    /// (#535). `OpenOverlays` stays private to this module: the ladder is
    /// one concern in one file, and callers only ever want the answer.
    pub(crate) fn escape_overlay_message(&self) -> Option<Message> {
        escape_overlay_message(self)
    }

    /// The keys of the kit modal Esc would close in the main window, or
    /// `None` when the frontmost overlay is not a kit modal. Enter reads
    /// them, so Enter and Esc answer the same card.
    pub(crate) fn kit_modal_in_front(&self) -> Option<crate::kit::modal::ModalKeys<Message>> {
        kit_modal_in_front(self)
    }

    /// The ladder for an Esc typed in the undocked tab `window`. A document
    /// pane's ⋯ menu paints only in main, so it is not that window's to
    /// close (#3251); the part ⋯ menu it closes is the one it shows (#3275).
    pub(crate) fn undocked_tab_escape_overlay_message(
        &self,
        window: Option<iced::window::Id>,
    ) -> Option<Message> {
        undocked_tab_escape_overlay_message(self, window)
    }

    /// What Esc does inside `modal`'s own detached window: exactly what
    /// Esc over that modal's in-window card would do, and nothing else
    /// (#547). Why the ladder is not walked, and what `None` means: see
    /// docs/DETACHED_MODALS.md, "Esc in a dialog's own window".
    pub(crate) fn detached_modal_escape_message(
        &self,
        modal: crate::app::state::ModalId,
    ) -> Option<Message> {
        detached_modal_escape_message(self, modal)
    }

    /// The one decision "a confirm or warning dialog owns the user's
    /// attention": the system menu bar greys its model rows and refuses them
    /// while it holds. Read from the same snapshot the Esc ladder uses, so
    /// both see the same open dialogs (docs/MENU_BAR.md, "Native macOS menu").
    ///
    /// The annotate-reset confirm is the one locking dialog the snapshot
    /// hides while detached; naming it as the Esc source keeps it counted.
    pub(crate) fn has_locking_confirm_modal(&self) -> bool {
        has_locking_confirm_modal(self)
    }

    /// Snapshot the open overlays for Esc resolution, from live state.
    ///
    /// Called from the `Message::EscapePressed` handler in
    /// `app/dispatch/mod.rs`, not from the subscription (#535). Building it
    /// here rather than inside `Subscription::with` is what lets a rung
    /// carry owned data (see `OpenOverlays::delete_confirm`) and what
    /// removes the one-update staleness the subscription snapshot had.
    ///
    /// `esc_from_detached` names the modal whose own detached window the
    /// Esc came from, if any — see `detached_modal_escape_message`. Every
    /// other caller passes `None`.
    fn open_overlays(&self, esc_from_detached: Option<crate::app::state::ModalId>) -> OpenOverlays {
        open_overlays(self, esc_from_detached)
    }

    /// How many dialogs that cover the Grid & Snap popover are open, in the
    /// main window or a window of their own (the Parameter Manager, which
    /// only opens in its own, included): the ones painted above it, the
    /// blocking cards that hide it (error card, print and BOM preview,
    /// netlist prompt, net colour picker) and the command palette. The
    /// popover closes when this grows, so every dialog closes it, trunk's
    /// new ones too, with no per-dialog line (`handlers/grid_snap_popover.rs`).
    pub(crate) fn dialogs_open_above_grid_snap_popover(&self) -> usize {
        dialogs_open_above_grid_snap_popover(self)
    }
}

fn escape_overlay_message(app: &Signex) -> Option<Message> {
    app.open_overlays(None).escape_message()
}

fn kit_modal_in_front(app: &Signex) -> Option<crate::kit::modal::ModalKeys<Message>> {
    app.open_overlays(None).kit_modal_in_front().cloned()
}

fn undocked_tab_escape_overlay_message(
    app: &Signex,
    window: Option<iced::window::Id>,
) -> Option<Message> {
    let mut overlays = app.open_overlays(None);
    overlays.pane_menu_open = false;
    overlays.surface_covers_canvas = false;
    overlays.part_menu = app.part_menu_escape_in(window);
    overlays.escape_message()
}

fn detached_modal_escape_message(
    app: &Signex,
    modal: crate::app::state::ModalId,
) -> Option<Message> {
    if modal == crate::app::state::ModalId::ParameterManager {
        return app
            .ui_state
            .parameter_manager_open
            .then_some(Message::ParameterManager(ParameterManagerMsg::Close));
    }
    // The import preview has no in-window card either; Esc is its Cancel.
    if modal == crate::app::state::ModalId::ParameterImport {
        return app
            .ui_state
            .parameter_import
            .is_some()
            .then(|| crate::app::parameter_io::ParameterIoMsg::PreviewCancelled.into());
    }
    if modal == crate::app::state::ModalId::PinImport {
        return app
            .ui_state
            .pin_import
            .is_some()
            .then(|| crate::app::pin_import::PinImportMsg::PreviewCancelled.into());
    }
    let id = modal_overlay_id(modal)?;
    app.open_overlays(Some(modal)).rung(id)
}

fn has_locking_confirm_modal(app: &Signex) -> bool {
    app.open_overlays(Some(crate::app::state::ModalId::AnnotateResetConfirm))
        .has_locking_confirm()
}

fn open_overlays(
    app: &Signex,
    esc_from_detached: Option<crate::app::state::ModalId>,
) -> OpenOverlays {
    // True while `modal` is showing in its own detached OS window
    // rather than as an in-window overlay. Several builders skip
    // painting the in-window card in that case (`view/overlays/bars.rs`,
    // `view/overlays/modals.rs`) — the Esc ladder must skip the
    // corresponding rung for the same reason, or Esc would dismiss a
    // dialog the user can't even see, while the real (detached) window
    // stays open untouched.
    //
    // Unless the Esc came from that very window, which is the one
    // case where the user IS looking at the card (#547).
    app.open_overlays_where(|modal: crate::app::state::ModalId| -> bool {
        esc_from_detached != Some(modal)
                && app.ui_state.windows.values().any(|kind| {
                    matches!(kind, crate::app::state::WindowKind::DetachedModal(m) if *m == modal)
                })
    })
}

fn dialogs_open_above_grid_snap_popover(app: &Signex) -> usize {
    use crate::app::view::overlay_id::{PAINT_ORDER, visible};
    let open = app.open_overlays_where(|_| false);
    let above = PAINT_ORDER
        .iter()
        .skip_while(|id| **id != OverlayId::GridSnapPopover)
        .skip(1);
    let blocking = visible(true).iter();
    blocking
        .chain(above)
        .filter(|id| open.rung(**id).is_some())
        .count()
        + usize::from(app.ui_state.parameter_manager_open)
        + usize::from(app.ui_state.command_palette.open)
}
