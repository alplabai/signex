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
        let prefs_detached = self.modal_detached(crate::app::state::ModalId::Preferences);
        if !(self.ui_state.preferences_open && !prefs_detached) {
            return None;
        }
        let pref_view = crate::preferences::view(self.preferences_view_inputs())
            .map(|m| Message::Preferences(PreferencesMsg::Inner(m)))
            .boxed();
        Some(pref_view)
    }

    /// Find & Replace dialog.
    pub(in crate::app::view) fn find_replace_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        let ui = &self.ui_state;
        if !ui.find_replace.open || self.modal_detached(crate::app::state::ModalId::FindReplace) {
            return None;
        }
        // Only the window Find was opened in paints it (#2037).
        if !self.overlay_belongs_to(ui.find_replace.window, window_id) {
            return None;
        }
        Some(
            crate::find_replace::view(
                &ui.find_replace,
                &self.document_view.panel_ctx.tokens,
                &ui.i18n,
            )
            .map(Message::FindReplaceMsg)
            .boxed(),
        )
    }

    /// Find Similar Objects dialog (#1257). In-window only: it has no
    /// detached form.
    pub(in crate::app::view) fn find_similar_overlay(&self) -> Option<Element<'_, Message>> {
        let state = self.ui_state.find_similar.as_deref()?;
        Some(
            crate::find_similar::view(
                state,
                &self.document_view.panel_ctx.tokens,
                &self.ui_state.i18n,
            )
            .map(|msg| {
                Message::Selection(
                    crate::app::selection_request::SelectionRequest::FindSimilar(msg),
                )
            })
            .boxed(),
        )
    }

    /// Paste Array dialog (#1264). In-window only: it has no detached form.
    pub(in crate::app::view) fn paste_array_overlay(&self) -> Option<Element<'_, Message>> {
        let state = self.ui_state.paste_array.as_deref()?;
        Some(
            crate::paste_array::view(
                state,
                &self.document_view.panel_ctx.tokens,
                &self.ui_state.i18n,
            )
            .map(|msg| Message::Edit(crate::app::EditMsg::PasteArray(msg)))
            .boxed(),
        )
    }

    /// The Place Image dialog (mockup row 204). In-window only.
    pub(in crate::app::view) fn place_image_overlay(&self) -> Option<Element<'_, Message>> {
        let dialog = self.ui_state.image_cache.dialog.as_deref()?;
        let root = self.image_root(&dialog.target);
        Some(
            crate::app::images::dialog::view(
                dialog,
                self.ui_state.image_cache.assets.report(&root),
                &self.document_view.panel_ctx.tokens,
                &self.ui_state.i18n,
            )
            .map(|msg| Message::from(crate::app::ImagesMsg::Dialog(msg)))
            .boxed(),
        )
    }

    /// The Create Union popover (mockup row 158), laid at the point it opened: a
    /// click-outside layer that cancels it, then the card.
    pub(in crate::app::view) fn union_popover_overlay(&self) -> Vec<Element<'_, Message>> {
        let Some(popover) = self.ui_state.unions.popover.as_ref() else {
            return Vec::new();
        };
        let wrap = |msg| {
            Message::Edit(crate::app::EditMsg::Unions(
                crate::app::unions::UnionsMsg::Popover(msg),
            ))
        };
        let card = crate::app::unions::popover_view(
            popover,
            &self.ui_state.i18n,
            &self.document_view.panel_ctx.tokens,
        )
        .map(wrap)
        .boxed();
        Self::anchored_layers(
            wrap(crate::app::unions::UnionPopoverMsg::Cancelled),
            crate::app::view::context_menu::AnchoredMenu::new(card, popover.anchor),
        )
    }

    /// The Smart Paste dialog (mockup row 155). In-window only.
    pub(in crate::app::view) fn smart_paste_overlay(&self) -> Option<Element<'_, Message>> {
        let state = self.ui_state.smart_paste.as_deref()?;
        let size = crate::app::view::dialogs::fit_modal_size(
            self.ui_state.window_size,
            crate::smart_paste::DIALOG_SIZE,
        );
        let card = crate::smart_paste::view(
            state,
            size,
            &self.document_view.panel_ctx.tokens,
            &self.ui_state.i18n,
        )
        .map(|msg| Message::Edit(crate::app::EditMsg::SmartPasteDialog(msg)))
        .boxed();
        Some(self.wrap_centred_dialog(card, crate::smart_paste::DIALOG_SIZE))
    }

    /// Keyboard-shortcuts reference modal.
    pub(in crate::app::view) fn keyboard_shortcuts_overlay(&self) -> Vec<Element<'_, Message>> {
        let ui = &self.ui_state;
        if !ui.keyboard_shortcuts_open
            || self.modal_detached(crate::app::state::ModalId::KeyboardShortcuts)
        {
            return Vec::new();
        }
        let (sections, facts) = self.shortcut_sheet_inputs();
        let tokens = &self.document_view.panel_ctx.tokens;
        Self::dismiss_and_centre_dialog(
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

    /// The shortcuts sheet as the content of its own OS window.
    pub(in crate::app::view) fn view_keyboard_shortcuts_window(&self) -> Element<'_, Message> {
        let ui = &self.ui_state;
        let (sections, facts) = self.shortcut_sheet_inputs();
        crate::keyboard_shortcuts_modal::window_view(
            &ui.i18n,
            &self.document_view.panel_ctx.tokens,
            &sections,
            &ui.shortcut_sheet,
            &facts,
        )
    }

    /// What the shortcuts sheet draws: the cached sections (built on the spot
    /// when the cache is empty) and the sheet's header facts.
    fn shortcut_sheet_inputs(
        &self,
    ) -> (
        std::borrow::Cow<'_, [crate::keyboard_shortcuts_modal::ShortcutSection]>,
        crate::keyboard_shortcuts_modal::SheetFacts,
    ) {
        let ui = &self.ui_state;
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

    /// Help ▸ About Signex dialog.
    pub(in crate::app::view) fn about_overlay(&self) -> Vec<Element<'_, Message>> {
        let ui = &self.ui_state;
        if !ui.about_open || self.modal_detached(crate::app::state::ModalId::About) {
            return Vec::new();
        }
        let tokens = &self.document_view.panel_ctx.tokens;
        Self::dismiss_and_centre_dialog(
            Message::Overlay(OverlayMsg::CloseAbout),
            crate::about_modal::view(&ui.i18n, tokens),
            tokens,
        )
    }

    /// Tools > Passive Network Calculator modal.
    pub(in crate::app::view) fn passive_calculator_overlay(&self) -> Option<Element<'_, Message>> {
        let ui = &self.ui_state;
        if !ui.passive_calculator_open
            || self.modal_detached(crate::app::state::ModalId::PassiveCalculator)
        {
            return None;
        }
        Some(crate::passive_calculator_modal::view(
            &ui.i18n,
            &self.document_view.panel_ctx.tokens,
            &ui.passive_calculator,
        ))
    }

    /// First-run onboarding tour overlay.
    pub(in crate::app::view) fn first_run_tour_overlay(&self) -> Option<Element<'_, Message>> {
        if !self.ui_state.first_run_tour_open
            || self.modal_detached(crate::app::state::ModalId::FirstRunTour)
        {
            return None;
        }
        let ui = &self.ui_state;
        let facts =
            crate::first_run_tour::TourFacts::read(ui.wheel_mode, &ui.active_keymap, &ui.i18n);
        let tokens = &self.document_view.panel_ctx.tokens;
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

    /// The recovery-copy prompt (#1164); shows the first queued offer.
    pub(in crate::app::view) fn autosave_recovery_overlay(&self) -> Option<Element<'_, Message>> {
        if self.modal_detached(crate::app::state::ModalId::AutosaveRecovery) {
            return None;
        }
        self.document_state
            .autosave
            .current_offer()
            .map(|offer| self.view_autosave_recovery(offer))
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
        self.ui_state.windows.values().any(
            |kind| matches!(kind, crate::app::state::WindowKind::DetachedModal(x) if *x == modal),
        )
    }

    pub(in crate::app::view) fn rename_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.rename_dialog.is_some()
            && !self.modal_detached(crate::app::state::ModalId::RenameDialog))
        .then(|| self.view_rename_dialog())
    }

    pub(in crate::app::view) fn remove_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.remove_dialog.is_some()
            && !self.modal_detached(crate::app::state::ModalId::RemoveDialog))
        .then(|| self.view_remove_dialog())
    }

    pub(in crate::app::view) fn project_close_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        (self.ui_state.project_close_confirm.is_some()
            && !self.modal_detached(crate::app::state::ModalId::ProjectCloseConfirm))
        .then(|| self.view_project_close_confirm())
    }

    pub(in crate::app::view) fn create_child_sheet_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        (self.ui_state.create_child_sheet_confirm.is_some()
            && !self.modal_detached(crate::app::state::ModalId::CreateChildSheet))
        .then(|| self.view_create_child_sheet_confirm())
    }

    pub(in crate::app::view) fn app_quit_confirm_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.app_quit_confirm.is_some()
            && !self.modal_detached(crate::app::state::ModalId::AppQuitConfirm))
        .then(|| self.view_app_quit_confirm())
    }

    pub(in crate::app::view) fn enable_version_control_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        (self.ui_state.enable_version_control.is_some()
            && !self.modal_detached(crate::app::state::ModalId::EnableVersionControl))
        .then(|| self.view_enable_version_control_dialog())
    }

    pub(in crate::app::view) fn grid_properties_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.grid_properties.is_some()
            && !self.modal_detached(crate::app::state::ModalId::GridProperties))
        .then(|| self.view_grid_properties_dialog())
    }

    pub(in crate::app::view) fn new_project_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.new_project.is_some()
            && !self.modal_detached(crate::app::state::ModalId::NewProject))
        .then(|| self.view_new_project_dialog())
    }

    pub(in crate::app::view) fn assign_footprints_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .assign_footprints
            .is_some()
            .then(|| self.view_assign_footprints_dialog())
    }

    pub(in crate::app::view) fn sheet_numbering_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .sheet_numbering
            .is_some()
            .then(|| self.view_sheet_numbering_dialog())
    }

    pub(in crate::app::view) fn sheet_sync_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .sheet_sync
            .is_some()
            .then(|| self.view_sheet_sync_dialog())
    }

    /// Device Sheet Symbol's picker (#3511).
    pub(in crate::app::view) fn device_sheet_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .device_sheet
            .picker
            .is_some()
            .then(|| self.view_device_sheet_picker())
    }

    pub(in crate::app::view) fn board_reannotate_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .board_reannotate
            .is_some()
            .then(|| self.view_board_reannotate_dialog())
    }

    /// Remove Unused Pad Shapes or Restore Pad Shapes (#3499), while open.
    pub(in crate::app::view) fn board_pad_shapes_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .pad_shapes
            .is_some()
            .then(|| self.view_board_pad_shapes_dialog())
    }

    /// Design ▸ Differential Pair Classes… (#1282), while open.
    pub(in crate::app::view) fn diff_pair_classes_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .diff_pair_classes
            .is_some()
            .then(|| self.view_diff_pair_classes_dialog())
    }

    /// Generate design notebook (#2945), while its options are open.
    pub(in crate::app::view) fn notebook_generate_overlay(&self) -> Option<Element<'_, Message>> {
        let dialog = self.ui_state.notebook_generate.dialog.as_ref()?;
        Some(self.view_notebook_generate_dialog(dialog))
    }

    /// Design ▸ Rooms ▸ Create Rooms from Sheets (#2457).
    pub(in crate::app::view) fn create_rooms_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .rooms
            .create
            .is_some()
            .then(|| self.view_create_rooms_dialog())
    }

    pub(in crate::app::view) fn fab_outputs_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .fab_outputs
            .is_some()
            .then(|| self.view_fab_outputs_dialog())
    }

    pub(in crate::app::view) fn board_output_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .board_output
            .dialog
            .is_some()
            .then(|| self.view_board_output_dialog())
    }

    /// Export Design Notebook PDF (mockup row 202).
    pub(in crate::app::view) fn notebook_pdf_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .notebook_pdf
            .dialog
            .is_some()
            .then(|| self.view_notebook_pdf_dialog())
    }

    pub(in crate::app::view) fn back_annotate_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .back_annotate
            .is_some()
            .then(|| self.view_back_annotate_dialog())
    }

    /// Compare Board with Schematic (#2462).
    pub(in crate::app::view) fn compare_board_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .compare_board
            .is_some()
            .then(|| self.view_compare_board_dialog())
    }

    /// The confirmation before its Apply deletes from the board.
    pub(in crate::app::view) fn compare_board_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        self.ui_state
            .compare_board
            .as_ref()
            .is_some_and(|state| state.confirming)
            .then(|| self.view_compare_board_confirm())
    }

    /// Update PCB from Schematic (#1312); a headless `apply=true` run has no
    /// dialog.
    pub(in crate::app::view) fn update_pcb_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .update_pcb
            .as_ref()
            .is_some_and(|s| !s.apply)
            .then(|| self.view_update_pcb_dialog())
    }

    /// New PCB / New Schematic setup (#2232).
    pub(in crate::app::view) fn document_setup_overlay(&self) -> Option<Element<'_, Message>> {
        self.ui_state
            .document_setup
            .is_some()
            .then(|| self.view_document_setup_dialog())
    }

    pub(in crate::app::view) fn selection_filter_custom_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        (self.ui_state.selection_filter_custom.is_some()
            && !self.modal_detached(crate::app::state::ModalId::SelectionFilterCustom))
        .then(|| self.view_selection_filter_custom_dialog())
    }

    // ── Detachable dialogs ───────────────────────────────────────────

    pub(in crate::app::view) fn annotate_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.annotate_dialog_open
            && !self.modal_detached(crate::app::state::ModalId::AnnotateDialog))
        .then(|| self.view_annotate_dialog())
    }

    pub(in crate::app::view) fn annotate_reset_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        (self.ui_state.annotate_reset_confirm
            && !self.modal_detached(crate::app::state::ModalId::AnnotateResetConfirm))
        .then(|| self.view_annotate_reset_confirm())
    }

    pub(in crate::app::view) fn reprefix_confirm_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.reprefix_confirm.is_some()
            && !self.modal_detached(crate::app::state::ModalId::ReprefixConfirm))
        .then(|| self.view_reprefix_confirm())
    }

    pub(in crate::app::view) fn erc_dialog_overlay(&self) -> Option<Element<'_, Message>> {
        (self.ui_state.erc_dialog_open
            && !self.modal_detached(crate::app::state::ModalId::ErcDialog))
        .then(|| self.view_erc_dialog())
    }

    /// The backdrop the in-window library cards sit on: the themed dialog
    /// scrim, as under every other in-window dialog.
    fn library_scrim<'a>(&self, card: Element<'a, Message>) -> Element<'a, Message> {
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(crate::app::view::dialogs::scrim_style(
                &self.document_view.panel_ctx.tokens,
            ))
            .boxed()
    }

    /// How a library dialog draws a symbol preview.
    fn preview_look(&self) -> crate::library::browser::PreviewLook {
        let ctx = &self.document_view.panel_ctx;
        crate::library::browser::PreviewLook {
            canvas_colors: ctx.canvas_colors,
            grid: self.sheet_grid(),
            device_px_per_logical_px: ctx.device_px_per_logical_px,
        }
    }

    /// Whether the card of `modal` fills a window of its own.
    pub(in crate::app::view) fn dialog_fills_window(
        &self,
        modal: crate::app::state::ModalId,
        owner: Option<&std::path::Path>,
    ) -> bool {
        use crate::app::state::ModalId;
        // A per-browser dialog is detached per browser: another browser's
        // window does not make this browser's in-window card a window card.
        match modal {
            ModalId::LibraryEditRow | ModalId::LibraryDeleteConfirm => owner.is_some(),
            _ => owner.is_some() || self.modal_detached(modal),
        }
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
        use crate::app::state::ModalId;
        let tokens = &self.document_view.panel_ctx.tokens;
        let lib = &self.library;
        // In a dialog's own window the card fills the window.
        let windowed = self.dialog_fills_window(modal, owner);
        let card: Element<'_, Message> = match modal {
            ModalId::LibraryPicker => crate::library::picker::view(
                lib.picker.as_ref()?,
                tokens,
                &self.ui_state.i18n,
                windowed,
                self.preview_look(),
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryPrimitivePicker => crate::library::primitive_picker::view(
                lib,
                lib.primitive_picker.as_ref()?,
                tokens,
                &self.ui_state.i18n,
                windowed,
                self.preview_look(),
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryDocumentOptions => crate::library::document_options::view(
                lib.document_options.as_ref()?,
                tokens,
                &self.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryCreateOptions => crate::library::create_options::view(
                lib.create_options.as_ref()?,
                tokens,
                &self.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryStockCopy => crate::library::stock_copy::view(
                lib,
                lib.stock_copy.as_ref()?,
                tokens,
                &self.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryCloseConfirm => crate::library::close_prompt::view(
                &self.document_state.row_drafts,
                lib.close_library_confirm.as_ref()?,
                tokens,
                &self.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryRecovery => crate::library::recovery::view(
                lib.recovery.as_ref()?,
                self.recovery_project_file(),
                tokens,
                &self.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryUpdates => crate::library::updates_dialog::view(
                lib.library_updates.as_ref()?,
                tokens,
                &self.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryImport => crate::library::import_dialog::view(
                lib.import_dialog.as_deref()?,
                crate::library::import_dialog::ImportDialogContext {
                    running: lib.import.running.as_ref(),
                    project_open: self.document_state.active_project.is_some()
                        || (lib.import_dialog.as_deref().and_then(|d| d.project))
                            .is_some_and(|id| self.document_state.project_by_id(id).is_some()),
                    library_open: (lib.import_dialog.as_deref().and_then(|d| d.finished()))
                        .and_then(|r| r.library_file.as_deref())
                        .is_some_and(|file| lib.library_at(file).is_some()),
                    look: self.preview_look(),
                },
                tokens,
                &self.ui_state.i18n,
                windowed,
            )
            .map(Message::Library)
            .boxed(),
            ModalId::LibraryEditRow => {
                let (path, edit) = self.browser_modal(owner, |b| b.edit_modal.as_ref())?;
                let context = crate::library::edit_row_modal::EditRowContext::resolve(
                    lib,
                    path,
                    edit,
                    self.row_classes_for(path),
                );
                crate::library::edit_row_modal::view(
                    path,
                    edit,
                    tokens,
                    &self.ui_state.i18n,
                    windowed,
                    context,
                )
                .map(Message::Library)
                .boxed()
            }
            ModalId::LibraryDeleteConfirm => {
                let (path, confirm) = self.browser_modal(owner, |b| b.delete_confirm.as_ref())?;
                crate::library::edit_row_modal::view_delete_confirm(
                    path,
                    confirm,
                    tokens,
                    &self.ui_state.i18n,
                    windowed,
                )
                .map(Message::Library)
                .boxed()
            }
            ModalId::NetColorCustom => {
                if !self.ui_state.net_color_custom.show {
                    return None;
                }
                self.view_net_color_custom_picker()
            }
            _ => return None,
        };
        Some(card)
    }

    /// The browser (and its dialog state) a per-browser dialog is about:
    /// `owner` when given, else the first browser that has one open and no
    /// window of its own.
    fn browser_modal<'a, T>(
        &'a self,
        owner: Option<&std::path::Path>,
        pick: impl Fn(&'a crate::library::state::LibraryBrowserState) -> Option<&'a T>,
    ) -> Option<(&'a std::path::Path, &'a T)> {
        match owner {
            Some(path) => {
                let (key, browser) = self.library.library_browsers.get_key_value(path)?;
                pick(browser).map(|state| (key.as_path(), state))
            }
            None => self
                .library
                .library_browsers
                .iter()
                .find_map(|(key, browser)| {
                    (!self.browser_modal_has_window(key))
                        .then(|| pick(browser).map(|state| (key.as_path(), state)))
                        .flatten()
                }),
        }
    }

    /// Class registry of the editing library, else the user's default.
    fn row_classes_for(
        &self,
        lib_path: &std::path::Path,
    ) -> Vec<crate::fonts::ComponentClassEntry> {
        let from_lib: Vec<crate::fonts::ComponentClassEntry> = self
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
            self.ui_state.component_classes.clone()
        } else {
            from_lib
        }
    }

    /// Whether `path`'s browser has a dialog window of its own (either kind).
    pub(crate) fn browser_modal_has_window(&self, path: &std::path::Path) -> bool {
        self.ui_state
            .library_modal_owners
            .values()
            .any(|owner| owner == path)
    }

    fn library_overlay(&self, modal: crate::app::state::ModalId) -> Option<Element<'_, Message>> {
        if self.modal_detached(modal) {
            return None;
        }
        self.library_dialog_card(modal, None)
            .map(|card| self.library_scrim(card))
    }

    pub(in crate::app::view) fn library_picker_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryPicker)
    }

    /// Edit Component Details modal; the first browser with one open (and no
    /// window of its own) is painted.
    pub(in crate::app::view) fn edit_row_modal_overlay(&self) -> Vec<Element<'_, Message>> {
        self.library_dialog_card(crate::app::state::ModalId::LibraryEditRow, None)
            .map(|card| self.library_scrim(card))
            .into_iter()
            .collect()
    }

    /// Delete Selected confirm modal; same rule as the edit modal.
    pub(in crate::app::view) fn delete_confirm_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_dialog_card(crate::app::state::ModalId::LibraryDeleteConfirm, None)
            .map(|card| self.library_scrim(card))
    }

    pub(in crate::app::view) fn primitive_picker_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryPrimitivePicker)
    }

    pub(in crate::app::view) fn document_options_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryDocumentOptions)
    }

    pub(in crate::app::view) fn create_options_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryCreateOptions)
    }

    pub(in crate::app::view) fn stock_copy_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryStockCopy)
    }

    pub(in crate::app::view) fn close_library_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryCloseConfirm)
    }

    pub(in crate::app::view) fn library_recovery_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryRecovery)
    }

    /// "Delete Symbol?" (mockup row 137): shown while the active symbol
    /// editor holds a current in-use warning, the same one the Esc ladder reads,
    /// except while its Re-bind's symbol picker is open (#2572).
    pub(in crate::app::view) fn symbol_delete_confirm_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        if self.library.primitive_picker.is_some() {
            return None;
        }
        let ctx = &self.document_view.panel_ctx;
        let warning = ctx.symbol_editor.as_ref()?.delete_warning.as_ref()?;
        let card = crate::library::symbol_delete::view(warning, &ctx.tokens, &self.ui_state.i18n)
            .map(|msg| Message::Dock(crate::dock::DockMessage::Panel(msg)))
            .boxed();
        Some(self.library_scrim(card))
    }

    /// Command palette dropdown (Ctrl+Shift+P). Painted last so it sits
    /// above every other modal layer; click-outside dismisses through the
    /// backdrop (`command_palette_backdrop`). Pushes the backdrop then the
    /// dropdown.
    pub(in crate::app::view) fn command_palette_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        // Only the window the palette was opened in paints it (#2037).
        if !self.ui_state.command_palette.open
            || !self.overlay_belongs_to(self.ui_state.command_palette.window, window_id)
        {
            return Vec::new();
        }
        // The palette floats over an undimmed window (#3479 D1); the layer
        // only catches the click outside.
        vec![
            self.command_palette_backdrop(iced::Color::TRANSPARENT),
            self.view_command_palette_dropdown(),
        ]
    }

    pub(in crate::app::view) fn library_updates_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryUpdates)
    }

    pub(in crate::app::view) fn library_import_overlay(&self) -> Option<Element<'_, Message>> {
        self.library_overlay(crate::app::state::ModalId::LibraryImport)
    }
}
