//! The Esc ladder's snapshot of what is open, read from live state.

use super::{OpenOverlays, OverlayId, RecoveryKind};
use crate::app::Signex;

impl Signex {
    /// The snapshot, with `modal_detached` saying which modals show in a
    /// window of their own (their in-window flag then reads closed).
    pub(super) fn open_overlays_where(
        &self,
        modal_detached: impl Fn(crate::app::state::ModalId) -> bool,
    ) -> OpenOverlays {
        open_overlays_where(self, modal_detached)
    }

    /// The keys of every open modal built on `kit::modal`, each with the
    /// overlay that paints it. A migrated modal adds the keys of its own
    /// spec here (`ModalSpec::keys`) while it is open, so the Esc ladder and
    /// the Enter claim read the same spec the modal is drawn from. Built on
    /// the kit so far: the Device Sheet Symbol picker, Create Rooms from
    /// Sheets, Create Sheet, Close Project and the Exit confirm. The order
    /// here means nothing: the frontmost is the one `PAINT_ORDER` paints last
    /// (`OpenOverlays::kit_modal_in_front`).
    pub(super) fn kit_modals_by_overlay(
        &self,
    ) -> Vec<(OverlayId, crate::kit::modal::ModalKeys<crate::app::Message>)> {
        kit_modals_by_overlay(self)
    }

    /// The keys of every open kit modal, in no order of precedence.
    #[cfg(test)]
    pub(crate) fn kit_modal_keys(&self) -> Vec<crate::kit::modal::ModalKeys<crate::app::Message>> {
        (self.kit_modals_by_overlay().into_iter())
            .map(|(_, keys)| keys)
            .collect()
    }
}

fn open_overlays_where(
    app: &Signex,
    modal_detached: impl Fn(crate::app::state::ModalId) -> bool,
) -> OpenOverlays {
    OpenOverlays {
        find_replace_open: app.ui_state.find_replace.open
            && !modal_detached(crate::app::state::ModalId::FindReplace),
        find_similar_open: app.ui_state.find_similar.is_some(),
        paste_array_open: app.ui_state.paste_array.is_some(),
        place_image_open: app.ui_state.image_cache.dialog.is_some(),
        union_popover_open: app.ui_state.unions.popover.is_some(),
        smart_paste_open: app.ui_state.smart_paste.is_some(),
        variant_part_edit_open: app.ui_state.variant_part_edit.is_some(),
        installed_font_picker_open: app.document_view.installed_font_picker.is_some(),
        reuse_block_picker_open: app.ui_state.snippets.picker.is_some(),
        // Painted over its own sheet only (`rich_note_editor_overlay`).
        rich_note_editor_open: (app.ui_state.rich_notes.editor.as_ref())
            .is_some_and(|editor| editor.sheet == app.document_state.active_path),
        kbd_shortcuts_open: app.ui_state.keyboard_shortcuts_open
            && !modal_detached(crate::app::state::ModalId::KeyboardShortcuts),
        about_open: app.ui_state.about_open && !modal_detached(crate::app::state::ModalId::About),
        first_run_tour_open: app.ui_state.first_run_tour_open
            && !modal_detached(crate::app::state::ModalId::FirstRunTour),
        autosave_recovery_open: app.document_state.autosave.current_offer().is_some(),
        prefs_open: app.ui_state.preferences_open
            && !modal_detached(crate::app::state::ModalId::Preferences),
        annotate_open: app.ui_state.annotate_dialog_open
            && !modal_detached(crate::app::state::ModalId::AnnotateDialog),
        erc_open: app.ui_state.erc_dialog_open
            && !modal_detached(crate::app::state::ModalId::ErcDialog),
        erc_save_profile_open: app.ui_state.save_profile_dialog.is_some(),
        rename_open: app.ui_state.rename_dialog.is_some(),
        remove_open: app.ui_state.remove_dialog.is_some(),
        enable_vc_open: app.ui_state.enable_version_control.is_some()
            && !modal_detached(crate::app::state::ModalId::EnableVersionControl),
        library_create_options_open: app.library.create_options.is_some()
            && !modal_detached(crate::app::state::ModalId::LibraryCreateOptions),
        passive_calculator_open: app.ui_state.passive_calculator_open
            && !modal_detached(crate::app::state::ModalId::PassiveCalculator),
        annotate_reset_confirm_open: app.ui_state.annotate_reset_confirm
            && !modal_detached(crate::app::state::ModalId::AnnotateResetConfirm),
        reprefix_confirm_open: app.ui_state.reprefix_confirm.is_some()
            && !modal_detached(crate::app::state::ModalId::ReprefixConfirm),
        app_quit_confirm_open: app.ui_state.app_quit_confirm.is_some(),
        project_close_confirm_open: app.ui_state.project_close_confirm.is_some(),
        create_child_sheet_confirm_open: app.ui_state.create_child_sheet_confirm.is_some(),
        grid_properties_open: app.ui_state.grid_properties.is_some()
            && !modal_detached(crate::app::state::ModalId::GridProperties),
        selection_filter_custom_open: app.ui_state.selection_filter_custom.is_some()
            && !modal_detached(crate::app::state::ModalId::SelectionFilterCustom),
        new_project_open: app.ui_state.new_project.is_some(),
        save_project_as_open: app.ui_state.save_project_as.is_some(),
        assign_footprints_open: app.ui_state.assign_footprints.is_some(),
        // A headless apply run has no dialog to close.
        update_pcb_open: app.ui_state.update_pcb.as_ref().is_some_and(|s| !s.apply),
        document_setup_open: app.ui_state.document_setup.is_some(),
        sheet_numbering_open: app.ui_state.sheet_numbering.is_some(),
        sheet_sync_open: app.ui_state.sheet_sync.is_some(),
        board_reannotate_open: app.ui_state.board_reannotate.is_some(),
        board_pad_shapes_open: app.ui_state.pad_shapes.is_some(),
        create_rooms_open: app.ui_state.rooms.create.is_some(),
        fab_outputs_open: app.ui_state.fab_outputs.is_some(),
        diff_pair_classes_open: app.ui_state.diff_pair_classes.is_some(),
        notebook_generate_open: app.ui_state.notebook_generate.dialog.is_some(),
        board_output_open: app.ui_state.board_output.dialog.is_some(),
        notebook_pdf_open: app.ui_state.notebook_pdf.dialog.is_some(),
        back_annotate_open: app.ui_state.back_annotate.is_some(),
        compare_board_open: app.ui_state.compare_board.is_some(),
        compare_board_confirm_open: app
            .ui_state
            .compare_board
            .as_ref()
            .is_some_and(|s| s.confirming),
        save_layout_open: app.ui_state.workspace_layouts.save.is_some(),
        manage_layouts_open: app.ui_state.workspace_layouts.manage.is_some(),
        manage_layouts_renaming: app
            .ui_state
            .workspace_layouts
            .manage
            .as_ref()
            .is_some_and(|dialog| dialog.rename.is_some()),
        library_picker_open: app.library.picker.is_some()
            && !modal_detached(crate::app::state::ModalId::LibraryPicker),
        library_picker_comparing: app
            .library
            .picker
            .as_ref()
            .is_some_and(|picker| picker.mode.is_comparing()),
        library_document_options_open: app.library.document_options.is_some()
            && !modal_detached(crate::app::state::ModalId::LibraryDocumentOptions),
        library_stock_copy_open: app.library.stock_copy.is_some()
            && !modal_detached(crate::app::state::ModalId::LibraryStockCopy),
        library_updates_open: app.library.library_updates.is_some()
            && !modal_detached(crate::app::state::ModalId::LibraryUpdates),
        library_import_open: app.library.import_dialog.is_some()
            && !modal_detached(crate::app::state::ModalId::LibraryImport),
        library_primitive_picker_open: app.library.primitive_picker.is_some()
            && !modal_detached(crate::app::state::ModalId::LibraryPrimitivePicker),
        close_library_confirm_open: app.library.close_library_confirm.is_some(),
        // The same read `symbol_delete_confirm_overlay` paints from.
        symbol_delete_open: app.library.primitive_picker.is_none()
            && app
                .document_view
                .panel_ctx
                .symbol_editor
                .as_ref()
                .is_some_and(|ctx| ctx.delete_warning.is_some()),
        // The same read `tab_view` paints the confirm from.
        length_group_delete_confirm_open: app.length_group_delete_confirm_shown(),
        recovery_kind: app
            .library
            .recovery
            .as_ref()
            .map(|recovery| match recovery {
                crate::library::recovery::RecoveryDialog::LibraryMissing { .. } => {
                    RecoveryKind::LibraryMissing
                }
                crate::library::recovery::RecoveryDialog::GitMissing { .. } => {
                    RecoveryKind::GitMissing
                }
                crate::library::recovery::RecoveryDialog::BrokenPrimitiveBinding { .. } => {
                    RecoveryKind::BrokenBinding
                }
            }),
        error_notice_open: app.document_view.error_notice.is_some(),
        error_notice_detached: modal_detached(crate::app::state::ModalId::ErrorNotice),
        netlist_incomplete_prompt_open: app.document_view.netlist_incomplete_prompt.is_some(),
        netlist_prompt_detached: modal_detached(
            crate::app::state::ModalId::NetlistIncompletePrompt,
        ),
        print_preview_open: app.document_view.preview.is_some()
            && !modal_detached(crate::app::state::ModalId::PrintPreview),
        bom_preview_open: app.document_view.bom_preview.is_some()
            && !modal_detached(crate::app::state::ModalId::BomPreview),
        net_color_custom_open: app.ui_state.net_color_custom.show
            && !modal_detached(crate::app::state::ModalId::NetColorCustom),
        // MUST mirror `delete_confirm_overlay`'s pick
        // (`view/overlays/modals.rs:291-316`): it iterates
        // `library_browsers` and returns on the FIRST entry with a
        // confirm open, so Esc has to cancel that same one or it
        // dismisses a card the user is not looking at.
        //
        // Two browser tabs can hold a confirm at once, and which of
        // them paints is then decided by `HashMap` iteration order.
        // That ambiguity predates this change and is not fixed here —
        // mirroring the builder keeps Esc and paint agreeing on
        // whichever one wins.
        delete_confirm: app
            .library
            .library_browsers
            .iter()
            .find(|(_, browser)| browser.delete_confirm.is_some())
            .map(|(path, _)| path.clone()),
        // MUST mirror `edit_row_modal_overlay`'s pick: first browser
        // with an open edit modal.
        edit_row_modal: app
            .library
            .library_browsers
            .iter()
            .find(|(_, browser)| browser.edit_modal.is_some())
            .map(|(path, _)| path.clone()),
        canvas_context_menu_open: app.interaction_state.context_menu.is_some(),
        // The tab strip's "+N" menu paints in the same slot (mockup row 5).
        tab_context_menu_open: app.interaction_state.tab_context_menu.is_some()
            || app.ui_state.tab_overflow_menu_open,
        project_tree_context_menu_open: app.interaction_state.project_tree_context_menu.is_some(),
        grid_picker_open: app.interaction_state.grid_picker.is_some(),
        zoom_presets_open: app.zoom_presets_shown(),
        // Open is not enough: it must paint, or Esc is swallowed for it.
        grid_snap_popover_open: app.grid_snap_popover_shown(),
        // Painted only while its window shows a board: no rung for a
        // popover left behind by a tab switch.
        board_status_popover_open: app
            .ui_state
            .board_status
            .popover
            .as_ref()
            .is_some_and(|p| app.status_board_target(p.window).is_some()),
        // The main window's menu only: one shown in a detached Properties
        // or an undocked document window is that window's Esc (#3251,
        // #3275).
        part_menu: app.part_menu_escape_in(app.ui_state.main_window_id),
        // Painted only while its pane is drawn.
        pane_menu_open: app
            .ui_state
            .workspace_layouts
            .panes
            .menu
            .is_some_and(|pane| app.tiled_pane_view().is_some_and(|v| pane < v.tabs.len())),
        // Painted only while its window shows a project's sheet or board.
        variant_popover_open: app.variant_popover_shown(),
        title_bar_popover: app.extensions.open_title_bar_dismissal(),
        agent_connections_ask_open: app.ui_state.preferences_pages.agent_connections_ask_open,
        // The ladder is the main window's; `undocked_tab_escape_overlay_message`
        // clears it for an undocked tab, whose canvas no surface covers.
        surface_covers_canvas: app.full_window_surface().is_some(),
        kit_modals: app.kit_modals_by_overlay(),
    }
}

fn kit_modals_by_overlay(
    app: &Signex,
) -> Vec<(OverlayId, crate::kit::modal::ModalKeys<crate::app::Message>)> {
    [
        (OverlayId::DeviceSheetPicker, app.device_sheet_picker_keys()),
        (OverlayId::CreateRooms, app.create_rooms_keys()),
        (
            OverlayId::CreateChildSheetConfirm,
            app.create_child_sheet_keys(),
        ),
        (
            OverlayId::ProjectCloseConfirm,
            app.project_close_confirm_keys(),
        ),
        (OverlayId::AppQuitConfirm, app.app_quit_confirm_keys()),
        (
            OverlayId::AgentConnectionsAsk,
            app.agent_connections_ask_keys(),
        ),
    ]
    .into_iter()
    .filter_map(|(id, keys)| Some((id, keys?)))
    .collect()
}
