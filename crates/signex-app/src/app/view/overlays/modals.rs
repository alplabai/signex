//! Dialog and library-modal overlay builders — Preferences, Find &
//! Replace, keyboard shortcuts, the first-run tour, the simple confirm
//! dialogs, the detachable annotate/ERC dialogs, and the full stack of
//! centered-card-on-dim-backdrop library modals, plus the command
//! palette dropdown and the library-updates modal painted last.
//!
//! Extracted from the former 1223-line `collect_overlays` god-function
//! in `view/mod.rs` (behaviour-preserving decomposition). Each builder
//! owns one overlay's guard + widget tree; ordering is enforced by the
//! `collect_overlays` assembler.

use super::*;
use iced::Widget;
use iced::widget::container;

impl Signex {
    /// Preferences renders inline only if it hasn't been detached into
    /// its own OS window. Open-flow auto-detaches via
    /// `handle_preferences_open_requested`, so this in-window path is
    /// the fallback when the detach failed.
    pub(in crate::app::view) fn preferences_overlay(&self) -> Option<Element<'_, Message>> {
        preferences_overlay(self)
    }

    /// Find & Replace dialog.
    pub(in crate::app::view) fn find_replace_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        find_replace_overlay(self, window_id)
    }

    /// Find Similar Objects dialog (#1257). In-window only: it has no
    /// detached form.
    pub(in crate::app::view) fn find_similar_overlay(&self) -> Option<Element<'_, Message>> {
        find_similar_overlay(self)
    }

    /// Paste Array dialog (#1264). In-window only: it has no detached form.
    pub(in crate::app::view) fn paste_array_overlay(&self) -> Option<Element<'_, Message>> {
        paste_array_overlay(self)
    }

    /// The Place Image dialog (mockup row 204). In-window only.
    pub(in crate::app::view) fn place_image_overlay(&self) -> Option<Element<'_, Message>> {
        place_image_overlay(self)
    }

    /// The Create Union popover (mockup row 158), laid at the point it opened: a
    /// click-outside layer that cancels it, then the card.
    pub(in crate::app::view) fn union_popover_overlay(&self) -> Vec<Element<'_, Message>> {
        union_popover_overlay(self)
    }

    /// The Smart Paste dialog (mockup row 155). In-window only.
    pub(in crate::app::view) fn smart_paste_overlay(&self) -> Option<Element<'_, Message>> {
        smart_paste_overlay(self)
    }

    /// Keyboard-shortcuts reference modal.
    pub(in crate::app::view) fn keyboard_shortcuts_overlay(&self) -> Vec<Element<'_, Message>> {
        keyboard_shortcuts_overlay(self)
    }

    /// The shortcuts sheet as the content of its own OS window.
    pub(in crate::app::view) fn view_keyboard_shortcuts_window(&self) -> Element<'_, Message> {
        view_keyboard_shortcuts_window(self)
    }

    /// What the shortcuts sheet draws: the cached sections (built on the spot
    /// when the cache is empty) and the sheet's header facts.
    fn shortcut_sheet_inputs(
        &self,
    ) -> (
        std::borrow::Cow<'_, [crate::keyboard_shortcuts_modal::ShortcutSection]>,
        crate::keyboard_shortcuts_modal::SheetFacts,
    ) {
        shortcut_sheet_inputs(self)
    }

    /// Help ▸ About Signex dialog.
    pub(in crate::app::view) fn about_overlay(&self) -> Vec<Element<'_, Message>> {
        about_overlay(self)
    }

    /// Tools > Passive Network Calculator modal.
    pub(in crate::app::view) fn passive_calculator_overlay(&self) -> Option<Element<'_, Message>> {
        passive_calculator_overlay(self)
    }

    /// First-run onboarding tour overlay.
    pub(in crate::app::view) fn first_run_tour_overlay(&self) -> Option<Element<'_, Message>> {
        first_run_tour_overlay(self)
    }

    /// The recovery-copy prompt (#1164); shows the first queued offer.
    pub(in crate::app::view) fn autosave_recovery_overlay(&self) -> Option<Element<'_, Message>> {
        autosave_recovery_overlay(self)
    }

    // ── Simple, non-detachable confirm / property dialogs ────────────
    //
    // These eight used to be pushed into one `Vec` by a single
    // `simple_dialogs_overlay`, and the three below them by
    // `detachable_dialogs_overlay` (#535 part 2a). Splitting them is not
    // cosmetic: both round-2 Esc regressions lived in the *intra-vec*
    // push order inside those composites — grid-properties vs enable-VC,
    // and annotate vs its reset confirm — where paint order was real but
    // invisible from `collect_overlays`. The order is now stated once, in
    // the one place that owns paint order, which is also what lets the
    // upcoming `PAINT_ORDER` express it at all.
    //
    // Pure code motion: same conditions, same `view_*` calls, same
    // sequence.

    /// True while `modal` is showing in its own detached OS window rather
    /// than as an in-window card. The detachable builders below skip
    /// painting in that case, so the modal never renders in both windows
    /// at once.
    ///
    /// Visible to the whole `view` module since #547: `bars.rs` had two
    /// hand-rolled copies of this predicate and a third place —
    /// `has_blocking_modal` — that was missing it entirely.
    ///
    /// `pub(crate)` since #555: the input router asks the same question
    /// to decide which window a detachable modal's keys belong to.
    pub(crate) fn modal_detached(&self, modal: crate::app::state::ModalId) -> bool {
        modal_detached(self, modal)
    }

    pub(in crate::app::view) fn rename_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        rename_dialog_overlay(self)
    }

    pub(in crate::app::view) fn remove_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        remove_dialog_overlay(self)
    }

    pub(in crate::app::view) fn project_close_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        project_close_confirm_overlay(self)
    }

    pub(in crate::app::view) fn create_child_sheet_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        create_child_sheet_confirm_overlay(self)
    }

    pub(in crate::app::view) fn app_quit_confirm_overlay(&self) -> Option<Element<'_, Message>> {
        app_quit_confirm_overlay(self)
    }

    pub(in crate::app::view) fn enable_version_control_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        enable_version_control_overlay(self)
    }

    pub(in crate::app::view) fn grid_properties_overlay(&self) -> Option<Element<'_, Message>> {
        grid_properties_overlay(self)
    }

    pub(in crate::app::view) fn new_project_overlay(&self) -> Option<Element<'_, Message>> {
        new_project_overlay(self)
    }

    pub(in crate::app::view) fn assign_footprints_overlay(&self) -> Option<Element<'_, Message>> {
        assign_footprints_overlay(self)
    }

    pub(in crate::app::view) fn sheet_numbering_overlay(&self) -> Option<Element<'_, Message>> {
        sheet_numbering_overlay(self)
    }

    pub(in crate::app::view) fn sheet_sync_overlay(&self) -> Option<Element<'_, Message>> {
        sheet_sync_overlay(self)
    }

    /// Device Sheet Symbol's picker (#3511).
    pub(in crate::app::view) fn device_sheet_overlay(&self) -> Option<Element<'_, Message>> {
        device_sheet_overlay(self)
    }

    pub(in crate::app::view) fn board_reannotate_overlay(&self) -> Option<Element<'_, Message>> {
        board_reannotate_overlay(self)
    }

    /// Remove Unused Pad Shapes or Restore Pad Shapes (#3499), while open.
    pub(in crate::app::view) fn board_pad_shapes_overlay(&self) -> Option<Element<'_, Message>> {
        board_pad_shapes_overlay(self)
    }

    /// Design ▸ Differential Pair Classes… (#1282), while open.
    pub(in crate::app::view) fn diff_pair_classes_overlay(&self) -> Option<Element<'_, Message>> {
        diff_pair_classes_overlay(self)
    }

    /// Generate design notebook (#2945), while its options are open.
    pub(in crate::app::view) fn notebook_generate_overlay(&self) -> Option<Element<'_, Message>> {
        notebook_generate_overlay(self)
    }

    /// Design ▸ Rooms ▸ Create Rooms from Sheets (#2457).
    pub(in crate::app::view) fn create_rooms_overlay(&self) -> Option<Element<'_, Message>> {
        create_rooms_overlay(self)
    }

    pub(in crate::app::view) fn fab_outputs_overlay(&self) -> Option<Element<'_, Message>> {
        fab_outputs_overlay(self)
    }

    pub(in crate::app::view) fn board_output_overlay(&self) -> Option<Element<'_, Message>> {
        board_output_overlay(self)
    }

    /// Export Design Notebook PDF (mockup row 202).
    pub(in crate::app::view) fn notebook_pdf_overlay(&self) -> Option<Element<'_, Message>> {
        notebook_pdf_overlay(self)
    }

    pub(in crate::app::view) fn back_annotate_overlay(&self) -> Option<Element<'_, Message>> {
        back_annotate_overlay(self)
    }

    /// Compare Board with Schematic (#2462).
    pub(in crate::app::view) fn compare_board_overlay(&self) -> Option<Element<'_, Message>> {
        compare_board_overlay(self)
    }

    /// The confirmation before its Apply deletes from the board.
    pub(in crate::app::view) fn compare_board_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        compare_board_confirm_overlay(self)
    }

    /// Update PCB from Schematic (#1312); a headless `apply=true` run has no
    /// dialog.
    pub(in crate::app::view) fn update_pcb_overlay(&self) -> Option<Element<'_, Message>> {
        update_pcb_overlay(self)
    }

    /// New PCB / New Schematic setup (#2232).
    pub(in crate::app::view) fn document_setup_overlay(&self) -> Option<Element<'_, Message>> {
        document_setup_overlay(self)
    }

    pub(in crate::app::view) fn selection_filter_custom_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        selection_filter_custom_overlay(self)
    }

    // ── Detachable dialogs ───────────────────────────────────────────

    pub(in crate::app::view) fn annotate_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        annotate_dialog_overlay(self)
    }

    pub(in crate::app::view) fn annotate_reset_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        annotate_reset_confirm_overlay(self)
    }

    pub(in crate::app::view) fn reprefix_confirm_overlay(&self) -> Option<Element<'_, Message>> {
        reprefix_confirm_overlay(self)
    }

    pub(in crate::app::view) fn erc_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        erc_dialog_overlay(self)
    }

    /// The backdrop the in-window library cards sit on: the themed dialog
    /// scrim, as under every other in-window dialog.
    fn library_scrim<'a>(&self, card: Element<'a, Message>) -> Element<'a, Message> {
        library_scrim(self, card)
    }

    /// How a library dialog draws a symbol preview.
    fn preview_look(&self) -> crate::library::browser::PreviewLook {
        preview_look(self)
    }

    /// Whether the card of `modal` fills a window of its own.
    pub(in crate::app::view) fn dialog_fills_window(
        &self,
        modal: crate::app::state::ModalId,
        owner: Option<&std::path::Path>,
    ) -> bool {
        dialog_fills_window(self, modal, owner)
    }

    /// The card of a library dialog, shared by the in-window overlay (on a
    /// scrim) and the dialog's own window (centred, no scrim). `owner` names the
    /// browser for the two per-browser dialogs; `None` there means the first
    /// browser with the dialog open.
    pub(in crate::app::view) fn library_dialog_card(
        &self,
        modal: crate::app::state::ModalId,
        owner: Option<&std::path::Path>,
    ) -> Option<Element<'_, Message>> {
        library_dialog_card(self, modal, owner)
    }

    /// The browser (and its dialog state) a per-browser dialog is about:
    /// `owner` when given, else the first browser that has one open and no
    /// window of its own.
    fn browser_modal<'a, T>(
        &'a self,
        owner: Option<&std::path::Path>,
        pick: impl Fn(&'a crate::library::state::LibraryBrowserState) -> Option<&'a T>,
    ) -> Option<(&'a std::path::Path, &'a T)> {
        browser_modal(self, owner, pick)
    }

    /// Class registry of the editing library, else the user's default.
    fn row_classes_for(
        &self,
        lib_path: &std::path::Path,
    ) -> Vec<crate::fonts::ComponentClassEntry> {
        row_classes_for(self, lib_path)
    }

    /// Whether `path`'s browser has a dialog window of its own (either kind).
    pub(crate) fn browser_modal_has_window(&self, path: &std::path::Path) -> bool {
        browser_modal_has_window(self, path)
    }

    fn library_overlay(&self, modal: crate::app::state::ModalId) -> Option<Element<'_, Message>> {
        library_overlay(self, modal)
    }

    pub(in crate::app::view) fn library_picker_overlay(&self) -> Option<Element<'_, Message>> {
        library_picker_overlay(self)
    }

    /// Edit Component Details modal; the first browser with one open (and no
    /// window of its own) is painted.
    pub(in crate::app::view) fn edit_row_modal_overlay(&self) -> Vec<Element<'_, Message>> {
        edit_row_modal_overlay(self)
    }

    /// Delete Selected confirm modal; same rule as the edit modal.
    pub(in crate::app::view) fn delete_confirm_overlay(&self) -> Option<Element<'_, Message>> {
        delete_confirm_overlay(self)
    }

    pub(in crate::app::view) fn primitive_picker_overlay(&self) -> Option<Element<'_, Message>> {
        primitive_picker_overlay(self)
    }

    pub(in crate::app::view) fn document_options_overlay(&self) -> Option<Element<'_, Message>> {
        document_options_overlay(self)
    }

    pub(in crate::app::view) fn create_options_overlay(&self) -> Option<Element<'_, Message>> {
        create_options_overlay(self)
    }

    pub(in crate::app::view) fn stock_copy_overlay(&self) -> Option<Element<'_, Message>> {
        stock_copy_overlay(self)
    }

    pub(in crate::app::view) fn close_library_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        close_library_confirm_overlay(self)
    }

    pub(in crate::app::view) fn library_recovery_overlay(&self) -> Option<Element<'_, Message>> {
        library_recovery_overlay(self)
    }

    /// "Delete Symbol?" (mockup row 137): shown while the active symbol
    /// editor holds a current in-use warning, the same one the Esc ladder reads,
    /// except while its Re-bind's symbol picker is open (#2572).
    pub(in crate::app::view) fn symbol_delete_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        symbol_delete_confirm_overlay(self)
    }

    /// Command palette dropdown (Ctrl+Shift+P). Painted last so it sits
    /// above every other modal layer; click-outside dismisses through the
    /// backdrop (`command_palette_backdrop`). Pushes the backdrop then the
    /// dropdown.
    pub(in crate::app::view) fn command_palette_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        command_palette_overlay(self, window_id)
    }

    pub(in crate::app::view) fn library_updates_overlay(&self) -> Option<Element<'_, Message>> {
        library_updates_overlay(self)
    }

    pub(in crate::app::view) fn library_import_overlay(&self) -> Option<Element<'_, Message>> {
        library_import_overlay(self)
    }
}

fn preferences_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let prefs_detached = app.modal_detached(crate::app::state::ModalId::Preferences);
    if !(app.ui_state.preferences_open && !prefs_detached) {
        return None;
    }
    let pref_view = crate::preferences::view(app.preferences_view_inputs())
        .map(|m| Message::Preferences(PreferencesMsg::Inner(m)))
        .boxed();
    Some(pref_view)
}

fn find_replace_overlay(app: &Signex, window_id: iced::window::Id) -> Option<Element<'_, Message>> {
    let ui = &app.ui_state;
    if !ui.find_replace.open || app.modal_detached(crate::app::state::ModalId::FindReplace) {
        return None;
    }
    // Only the window Find was opened in paints it (#2037).
    if !app.overlay_belongs_to(ui.find_replace.window, window_id) {
        return None;
    }
    Some(
        crate::find_replace::view(
            &ui.find_replace,
            &app.document_view.panel_ctx.tokens,
            &ui.i18n,
        )
        .map(Message::FindReplaceMsg)
        .boxed(),
    )
}

fn find_similar_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let state = app.ui_state.find_similar.as_deref()?;
    Some(
        crate::find_similar::view(
            state,
            &app.document_view.panel_ctx.tokens,
            &app.ui_state.i18n,
        )
        .map(|msg| {
            Message::Selection(crate::app::selection_request::SelectionRequest::FindSimilar(msg))
        })
        .boxed(),
    )
}

fn paste_array_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let state = app.ui_state.paste_array.as_deref()?;
    Some(
        crate::paste_array::view(
            state,
            &app.document_view.panel_ctx.tokens,
            &app.ui_state.i18n,
        )
        .map(|msg| Message::Edit(crate::app::EditMsg::PasteArray(msg)))
        .boxed(),
    )
}

fn place_image_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let dialog = app.ui_state.image_cache.dialog.as_deref()?;
    let root = app.image_root(&dialog.target);
    Some(
        crate::app::images::dialog::view(
            dialog,
            app.ui_state.image_cache.assets.report(&root),
            &app.document_view.panel_ctx.tokens,
            &app.ui_state.i18n,
        )
        .map(|msg| Message::from(crate::app::ImagesMsg::Dialog(msg)))
        .boxed(),
    )
}

fn union_popover_overlay(app: &Signex) -> Vec<Element<'_, Message>> {
    let Some(popover) = app.ui_state.unions.popover.as_ref() else {
        return Vec::new();
    };
    let wrap = |msg| {
        Message::Edit(crate::app::EditMsg::Unions(
            crate::app::unions::UnionsMsg::Popover(msg),
        ))
    };
    let card = crate::app::unions::popover_view(
        popover,
        &app.ui_state.i18n,
        &app.document_view.panel_ctx.tokens,
    )
    .map(wrap)
    .boxed();
    Signex::anchored_layers(
        wrap(crate::app::unions::UnionPopoverMsg::Cancelled),
        crate::app::view::context_menu::AnchoredMenu::new(card, popover.anchor),
    )
}

fn smart_paste_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let state = app.ui_state.smart_paste.as_deref()?;
    let size = crate::app::view::dialogs::fit_modal_size(
        app.ui_state.window_size,
        crate::smart_paste::DIALOG_SIZE,
    );
    let card = crate::smart_paste::view(
        state,
        size,
        &app.document_view.panel_ctx.tokens,
        &app.ui_state.i18n,
    )
    .map(|msg| Message::Edit(crate::app::EditMsg::SmartPasteDialog(msg)))
    .boxed();
    Some(app.wrap_centred_dialog(card, crate::smart_paste::DIALOG_SIZE))
}

fn keyboard_shortcuts_overlay(app: &Signex) -> Vec<Element<'_, Message>> {
    let ui = &app.ui_state;
    if !ui.keyboard_shortcuts_open
        || app.modal_detached(crate::app::state::ModalId::KeyboardShortcuts)
    {
        return Vec::new();
    }
    let (sections, facts) = app.shortcut_sheet_inputs();
    let tokens = &app.document_view.panel_ctx.tokens;
    Signex::dismiss_and_centre_dialog(
        Message::Overlay(OverlayMsg::CloseKeyboardShortcuts),
        crate::keyboard_shortcuts_modal::view(
            &ui.i18n,
            tokens,
            &sections,
            &ui.shortcut_sheet,
            &facts,
        ),
        tokens,
    )
}

fn view_keyboard_shortcuts_window(app: &Signex) -> Element<'_, Message> {
    let ui = &app.ui_state;
    let (sections, facts) = app.shortcut_sheet_inputs();
    crate::keyboard_shortcuts_modal::window_view(
        &ui.i18n,
        &app.document_view.panel_ctx.tokens,
        &sections,
        &ui.shortcut_sheet,
        &facts,
    )
}

fn shortcut_sheet_inputs(
    app: &Signex,
) -> (
    std::borrow::Cow<'_, [crate::keyboard_shortcuts_modal::ShortcutSection]>,
    crate::keyboard_shortcuts_modal::SheetFacts,
) {
    let ui = &app.ui_state;
    let sections = match &ui.shortcut_sections {
        Some(cached) => std::borrow::Cow::Borrowed(cached.as_slice()),
        None => std::borrow::Cow::Owned(crate::keyboard_shortcuts_modal::build_sections_with(
            &ui.i18n,
            &ui.keymap_profiles,
            &ui.extension_commands,
        )),
    };
    let facts = crate::keyboard_shortcuts_modal::SheetFacts::read(
        &ui.keymap_profiles,
        &ui.active_keymap,
        &ui.i18n,
    );
    (sections, facts)
}

fn about_overlay(app: &Signex) -> Vec<Element<'_, Message>> {
    let ui = &app.ui_state;
    if !ui.about_open || app.modal_detached(crate::app::state::ModalId::About) {
        return Vec::new();
    }
    let tokens = &app.document_view.panel_ctx.tokens;
    Signex::dismiss_and_centre_dialog(
        Message::Overlay(OverlayMsg::CloseAbout),
        crate::about_modal::view(&ui.i18n, tokens),
        tokens,
    )
}

fn passive_calculator_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let ui = &app.ui_state;
    if !ui.passive_calculator_open
        || app.modal_detached(crate::app::state::ModalId::PassiveCalculator)
    {
        return None;
    }
    Some(crate::passive_calculator_modal::view(
        &ui.i18n,
        &app.document_view.panel_ctx.tokens,
        &ui.passive_calculator,
    ))
}

fn first_run_tour_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    if !app.ui_state.first_run_tour_open
        || app.modal_detached(crate::app::state::ModalId::FirstRunTour)
    {
        return None;
    }
    let ui = &app.ui_state;
    let facts = crate::first_run_tour::TourFacts::read(ui.wheel_mode, &ui.active_keymap, &ui.i18n);
    let tokens = &app.document_view.panel_ctx.tokens;
    let card = crate::first_run_tour::view(&ui.i18n, tokens, &facts);
    Some(
        iced::widget::container(super::scroll_guard(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(crate::first_run_tour::MARGIN)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .boxed(),
    )
}

fn autosave_recovery_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    if app.modal_detached(crate::app::state::ModalId::AutosaveRecovery) {
        return None;
    }
    app.document_state
        .autosave
        .current_offer()
        .map(|offer| app.view_autosave_recovery(offer))
}

fn modal_detached(app: &Signex, modal: crate::app::state::ModalId) -> bool {
    app.ui_state
        .windows
        .values()
        .any(|kind| matches!(kind, crate::app::state::WindowKind::DetachedModal(x) if *x == modal))
}

fn rename_dialog_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.rename_dialog.is_some()
        && !app.modal_detached(crate::app::state::ModalId::RenameDialog))
    .then(|| app.view_rename_dialog())
}

fn remove_dialog_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.remove_dialog.is_some()
        && !app.modal_detached(crate::app::state::ModalId::RemoveDialog))
    .then(|| app.view_remove_dialog())
}

fn project_close_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.project_close_confirm.is_some()
        && !app.modal_detached(crate::app::state::ModalId::ProjectCloseConfirm))
    .then(|| app.view_project_close_confirm())
}

fn create_child_sheet_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.create_child_sheet_confirm.is_some()
        && !app.modal_detached(crate::app::state::ModalId::CreateChildSheet))
    .then(|| app.view_create_child_sheet_confirm())
}

fn app_quit_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.app_quit_confirm.is_some()
        && !app.modal_detached(crate::app::state::ModalId::AppQuitConfirm))
    .then(|| app.view_app_quit_confirm())
}

fn enable_version_control_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.enable_version_control.is_some()
        && !app.modal_detached(crate::app::state::ModalId::EnableVersionControl))
    .then(|| app.view_enable_version_control_dialog())
}

fn grid_properties_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.grid_properties.is_some()
        && !app.modal_detached(crate::app::state::ModalId::GridProperties))
    .then(|| app.view_grid_properties_dialog())
}

fn new_project_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.new_project.is_some()
        && !app.modal_detached(crate::app::state::ModalId::NewProject))
    .then(|| app.view_new_project_dialog())
}

fn assign_footprints_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .assign_footprints
        .is_some()
        .then(|| app.view_assign_footprints_dialog())
}

fn sheet_numbering_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .sheet_numbering
        .is_some()
        .then(|| app.view_sheet_numbering_dialog())
}

fn sheet_sync_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .sheet_sync
        .is_some()
        .then(|| app.view_sheet_sync_dialog())
}

fn device_sheet_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .device_sheet
        .picker
        .is_some()
        .then(|| app.view_device_sheet_picker())
}

fn board_reannotate_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .board_reannotate
        .is_some()
        .then(|| app.view_board_reannotate_dialog())
}

fn board_pad_shapes_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .pad_shapes
        .is_some()
        .then(|| app.view_board_pad_shapes_dialog())
}

fn diff_pair_classes_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .diff_pair_classes
        .is_some()
        .then(|| app.view_diff_pair_classes_dialog())
}

fn notebook_generate_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let dialog = app.ui_state.notebook_generate.dialog.as_ref()?;
    Some(app.view_notebook_generate_dialog(dialog))
}

fn create_rooms_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .rooms
        .create
        .is_some()
        .then(|| app.view_create_rooms_dialog())
}

fn fab_outputs_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .fab_outputs
        .is_some()
        .then(|| app.view_fab_outputs_dialog())
}

fn board_output_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .board_output
        .dialog
        .is_some()
        .then(|| app.view_board_output_dialog())
}

fn notebook_pdf_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .notebook_pdf
        .dialog
        .is_some()
        .then(|| app.view_notebook_pdf_dialog())
}

fn back_annotate_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .back_annotate
        .is_some()
        .then(|| app.view_back_annotate_dialog())
}

fn compare_board_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .compare_board
        .is_some()
        .then(|| app.view_compare_board_dialog())
}

fn compare_board_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .compare_board
        .as_ref()
        .is_some_and(|state| state.confirming)
        .then(|| app.view_compare_board_confirm())
}

fn update_pcb_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .update_pcb
        .as_ref()
        .is_some_and(|s| !s.apply)
        .then(|| app.view_update_pcb_dialog())
}

fn document_setup_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.ui_state
        .document_setup
        .is_some()
        .then(|| app.view_document_setup_dialog())
}

fn selection_filter_custom_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.selection_filter_custom.is_some()
        && !app.modal_detached(crate::app::state::ModalId::SelectionFilterCustom))
    .then(|| app.view_selection_filter_custom_dialog())
}

fn annotate_dialog_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.annotate_dialog_open
        && !app.modal_detached(crate::app::state::ModalId::AnnotateDialog))
    .then(|| app.view_annotate_dialog())
}

fn annotate_reset_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.annotate_reset_confirm
        && !app.modal_detached(crate::app::state::ModalId::AnnotateResetConfirm))
    .then(|| app.view_annotate_reset_confirm())
}

fn reprefix_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.reprefix_confirm.is_some()
        && !app.modal_detached(crate::app::state::ModalId::ReprefixConfirm))
    .then(|| app.view_reprefix_confirm())
}

fn erc_dialog_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    (app.ui_state.erc_dialog_open && !app.modal_detached(crate::app::state::ModalId::ErcDialog))
        .then(|| app.view_erc_dialog())
}

fn library_scrim<'a>(app: &Signex, card: Element<'a, Message>) -> Element<'a, Message> {
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(crate::app::view::dialogs::scrim_style(
            &app.document_view.panel_ctx.tokens,
        ))
        .boxed()
}

fn preview_look(app: &Signex) -> crate::library::browser::PreviewLook {
    let ctx = &app.document_view.panel_ctx;
    crate::library::browser::PreviewLook {
        canvas_colors: ctx.canvas_colors,
        grid: app.sheet_grid(),
        device_px_per_logical_px: ctx.device_px_per_logical_px,
    }
}

fn dialog_fills_window(
    app: &Signex,
    modal: crate::app::state::ModalId,
    owner: Option<&std::path::Path>,
) -> bool {
    use crate::app::state::ModalId;
    // A per-browser dialog is detached per browser: another browser's
    // window does not make this browser's in-window card a window card.
    match modal {
        ModalId::LibraryEditRow | ModalId::LibraryDeleteConfirm => owner.is_some(),
        _ => owner.is_some() || app.modal_detached(modal),
    }
}

fn library_dialog_card<'a>(
    app: &'a Signex,
    modal: crate::app::state::ModalId,
    owner: Option<&std::path::Path>,
) -> Option<Element<'a, Message>> {
    use crate::app::state::ModalId;
    let tokens = &app.document_view.panel_ctx.tokens;
    let lib = &app.library;
    // In a dialog's own window the card fills the window.
    let windowed = app.dialog_fills_window(modal, owner);
    let card: Element<'_, Message> = match modal {
        ModalId::LibraryPicker => crate::library::picker::view(
            lib.picker.as_ref()?,
            tokens,
            &app.ui_state.i18n,
            windowed,
            app.preview_look(),
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryPrimitivePicker => crate::library::primitive_picker::view(
            lib,
            lib.primitive_picker.as_ref()?,
            tokens,
            &app.ui_state.i18n,
            windowed,
            app.preview_look(),
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryDocumentOptions => crate::library::document_options::view(
            lib.document_options.as_ref()?,
            tokens,
            &app.ui_state.i18n,
            windowed,
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryCreateOptions => crate::library::create_options::view(
            lib.create_options.as_ref()?,
            tokens,
            &app.ui_state.i18n,
            windowed,
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryStockCopy => crate::library::stock_copy::view(
            lib,
            lib.stock_copy.as_ref()?,
            tokens,
            &app.ui_state.i18n,
            windowed,
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryCloseConfirm => crate::library::close_prompt::view(
            &app.document_state.row_drafts,
            lib.close_library_confirm.as_ref()?,
            tokens,
            &app.ui_state.i18n,
            windowed,
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryRecovery => crate::library::recovery::view(
            lib.recovery.as_ref()?,
            app.recovery_project_file(),
            tokens,
            &app.ui_state.i18n,
            windowed,
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryUpdates => crate::library::updates_dialog::view(
            lib.library_updates.as_ref()?,
            tokens,
            &app.ui_state.i18n,
            windowed,
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryImport => crate::library::import_dialog::view(
            lib.import_dialog.as_deref()?,
            crate::library::import_dialog::ImportDialogContext {
                running: lib.import.running.as_ref(),
                project_open: app.document_state.active_project.is_some()
                    || (lib.import_dialog.as_deref().and_then(|d| d.project))
                        .is_some_and(|id| app.document_state.project_by_id(id).is_some()),
                library_open: (lib.import_dialog.as_deref().and_then(|d| d.finished()))
                    .and_then(|r| r.library_file.as_deref())
                    .is_some_and(|file| lib.library_at(file).is_some()),
                look: app.preview_look(),
            },
            tokens,
            &app.ui_state.i18n,
            windowed,
        )
        .map(Message::Library)
        .boxed(),
        ModalId::LibraryEditRow => {
            let (path, edit) = app.browser_modal(owner, |b| b.edit_modal.as_ref())?;
            let context = crate::library::edit_row_modal::EditRowContext::resolve(
                lib,
                path,
                edit,
                app.row_classes_for(path),
            );
            crate::library::edit_row_modal::view(
                path,
                edit,
                tokens,
                &app.ui_state.i18n,
                windowed,
                context,
            )
            .map(Message::Library)
            .boxed()
        }
        ModalId::LibraryDeleteConfirm => {
            let (path, confirm) = app.browser_modal(owner, |b| b.delete_confirm.as_ref())?;
            crate::library::edit_row_modal::view_delete_confirm(
                path,
                confirm,
                tokens,
                &app.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed()
        }
        ModalId::NetColorCustom => {
            if !app.ui_state.net_color_custom.show {
                return None;
            }
            app.view_net_color_custom_picker()
        }
        _ => return None,
    };
    Some(card)
}

fn browser_modal<'a, T>(
    app: &'a Signex,
    owner: Option<&std::path::Path>,
    pick: impl Fn(&'a crate::library::state::LibraryBrowserState) -> Option<&'a T>,
) -> Option<(&'a std::path::Path, &'a T)> {
    match owner {
        Some(path) => {
            let (key, browser) = app.library.library_browsers.get_key_value(path)?;
            pick(browser).map(|state| (key.as_path(), state))
        }
        None => app
            .library
            .library_browsers
            .iter()
            .find_map(|(key, browser)| {
                (!app.browser_modal_has_window(key))
                    .then(|| pick(browser).map(|state| (key.as_path(), state)))
                    .flatten()
            }),
    }
}

fn row_classes_for(
    app: &Signex,
    lib_path: &std::path::Path,
) -> Vec<crate::fonts::ComponentClassEntry> {
    let from_lib: Vec<crate::fonts::ComponentClassEntry> = app
        .library
        .library_at(lib_path)
        .map(|lib| {
            lib.cached_classes
                .iter()
                .map(|c| crate::fonts::ComponentClassEntry {
                    key: c.key.clone(),
                    label: c.label.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    if from_lib.is_empty() {
        app.ui_state.component_classes.clone()
    } else {
        from_lib
    }
}

fn browser_modal_has_window(app: &Signex, path: &std::path::Path) -> bool {
    app.ui_state
        .library_modal_owners
        .values()
        .any(|owner| owner == path)
}

fn library_overlay(
    app: &Signex,
    modal: crate::app::state::ModalId,
) -> Option<Element<'_, Message>> {
    if app.modal_detached(modal) {
        return None;
    }
    app.library_dialog_card(modal, None)
        .map(|card| app.library_scrim(card))
}

fn library_picker_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryPicker)
}

fn edit_row_modal_overlay(app: &Signex) -> Vec<Element<'_, Message>> {
    app.library_dialog_card(crate::app::state::ModalId::LibraryEditRow, None)
        .map(|card| app.library_scrim(card))
        .into_iter()
        .collect()
}

fn delete_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_dialog_card(crate::app::state::ModalId::LibraryDeleteConfirm, None)
        .map(|card| app.library_scrim(card))
}

fn primitive_picker_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryPrimitivePicker)
}

fn document_options_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryDocumentOptions)
}

fn create_options_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryCreateOptions)
}

fn stock_copy_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryStockCopy)
}

fn close_library_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryCloseConfirm)
}

fn library_recovery_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryRecovery)
}

fn symbol_delete_confirm_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    if app.library.primitive_picker.is_some() {
        return None;
    }
    let ctx = &app.document_view.panel_ctx;
    let warning = ctx.symbol_editor.as_ref()?.delete_warning.as_ref()?;
    let card = crate::library::symbol_delete::view(warning, &ctx.tokens, &app.ui_state.i18n)
        .map(|msg| Message::Dock(crate::dock::DockMessage::Panel(msg)))
        .boxed();
    Some(app.library_scrim(card))
}

fn command_palette_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    // Only the window the palette was opened in paints it (#2037).
    if !app.ui_state.command_palette.open
        || !app.overlay_belongs_to(app.ui_state.command_palette.window, window_id)
    {
        return Vec::new();
    }
    // The palette floats over an undimmed window (#3479 D1); the layer
    // only catches the click outside.
    vec![
        app.command_palette_backdrop(iced::Color::TRANSPARENT),
        app.view_command_palette_dropdown(),
    ]
}

fn library_updates_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryUpdates)
}

fn library_import_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    app.library_overlay(crate::app::state::ModalId::LibraryImport)
}
