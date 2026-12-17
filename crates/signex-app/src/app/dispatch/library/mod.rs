//! Library subsystem dispatcher. Routes
//! [`crate::library::LibraryMessage`] to the right side-effecting
//! handler.
//!
//! In the DBLib model the Component view is preview-only.
//! Symbol/Footprint/Sim render read-only here; the standalone
//! `.snxsym` / `.snxfpt` / `.snxsim` document tabs own actual
//! editing. The dispatcher's editor handlers are scoped to the five
//! Component Preview tabs (Preview / Parameters / Supply / Datasheet
//! / Simulation).
//!
//! This module is a thin router: every arm with real logic delegates
//! to a `handle_*` method (or free function) living in the matching
//! concern module below. Only the truly trivial arms (`Task::none()`,
//! a single state assignment) stay inline.

use iced::Task;
use signex_i18n::RenderTranslatable;

use super::super::*;
use crate::library::commands;
use crate::library::component_preview::apply_inline_edit;
use crate::library::editor::footprint::sketch_redundancy_task::dispatch_redundancy;
use crate::library::editor::footprint::sketch_solve_task::dispatch_pending;
use crate::library::editor::footprint::updates::{
    apply_footprint_clipboard_op, apply_footprint_primitive_edit,
};
use crate::library::messages::{
    BrowserEditMsg, CloseLibraryChoice, EditorMsg, FootprintEditorMsg, LibraryMessage, PickerMsg,
    PrimitiveEdit, PrimitivePickerMsg, SettingsMsg, SymbolEditorMsg,
};
use crate::library::state::{
    CloseLibraryConfirmState, DeleteConfirmState, DocumentOptionsModalState, EditRowModalState,
    EditorAddress, LibraryCreateOptionsState, PickerState, PreviewTab, PrimitivePickerState,
    PrimitivePickerTarget, RowDraft, RowEditorMut, row_editor_mut,
};
use signex_library::{PrimitiveKind, PrimitiveRef, RowId};

mod alternate_symbols;
#[cfg(test)]
mod broken_binding_tests;
mod browser;
#[cfg(test)]
mod close_preview_tests;
mod commit_pending;
mod component_preview;
mod components_panel;
mod components_panel_rows;
mod components_table;
#[cfg(test)]
mod datasheet_open_tests;
mod datasheet_save;
mod deferred_close;
mod document_options;
#[cfg(test)]
mod edit_modal_tests;
mod editor;
#[cfg(test)]
mod editor_reads_tests;
mod external_edits;
mod favorites;
#[cfg(test)]
mod global_list_tests;
#[cfg(test)]
mod grid_window_tests;
mod import_dialog;
#[cfg(test)]
mod lease_tests;
mod library_import;
mod lifecycle;
mod menu_escape;
#[cfg(test)]
mod menu_escape_tests;
#[cfg(test)]
mod missing_mount_tests;
mod new_component;
mod new_row;
mod origin_trust;
#[cfg(test)]
mod origin_trust_tests;
mod picker_keys;
#[cfg(test)]
mod preview_delete_guard_tests;
mod pricing;
#[cfg(test)]
mod pricing_tests;
mod primitive_copy;
#[cfg(test)]
mod primitive_copy_tests;
mod primitive_picker;
mod primitive_preview;
#[cfg(test)]
mod project_lease_tests;
#[cfg(test)]
mod range_filter_tests;
mod read_only;
mod recovery;
#[cfg(test)]
mod recovery_read_only_tests;
mod refresh;
mod registration;
mod rename_guard;
pub(crate) mod row_command;
#[cfg(test)]
mod row_flows_tests;
mod row_locks;
#[cfg(test)]
mod row_locks_tests;
mod row_summary;
#[cfg(test)]
mod row_summary_tests;
mod server_refusal;
#[cfg(test)]
mod thumbs_mount_tests;
#[cfg(test)]
pub(crate) use import_dialog::check_target as import_dialog_check_target;
pub(crate) use rename_guard::LIBRARY_BACKGROUND_WRITE_REFUSAL;
#[cfg(test)]
mod component_save_point_tests;
#[cfg(test)]
mod other_library_cascade_tests;
#[cfg(test)]
mod save_all_cascade_tests;
mod settings;
#[cfg(test)]
mod settings_tests;
mod sim_model_save;
#[cfg(test)]
mod stale_row_tests;
mod start_libraries;
mod step_file_read;
mod step_model;
#[cfg(test)]
mod step_model_tests;
mod stock_copy;
mod updates;
mod use_site;
mod write_done;
#[cfg(test)]
mod write_off_thread_tests;

use recovery::{
    handle_recovery_broken_binding, handle_recovery_git_missing, handle_recovery_library_missing,
    handle_recovery_library_missing_locate_result, open_error_notice, route_open_error,
};

impl Signex {
    /// Library arms that can queue a git commit (a primitive Save) or log a
    /// diagnostic run `finish_update` so the queue drains and the Messages
    /// panel republishes in the same frame (#111). Per-event traffic
    /// (editor cursor / drag ticks, search and range-filter keystrokes,
    /// non-Save primitive edits) cannot queue a commit, so it only does the
    /// cheap diagnostics republish instead of the full `finish_update`.
    pub(crate) fn dispatch_library_message(&mut self, msg: LibraryMessage) -> Task<Message> {
        let msg = self.board_sketch_tick_as_edit(msg);
        if let Some(refusal) = self.library_write_refusal(&msg) {
            crate::diagnostics::log_warning(refusal.render_en_us());
            self.document_view.error_notice =
                Some(crate::app::state::ErrorNotice::library_change(refusal));
            return self.finish_update();
        }
        if let Some(refusal) = self.primitive_edit_refusal(&msg) {
            rename_guard::log_refusal_once(&refusal);
            self.sync_diagnostics_panel_ctx();
            return Task::none();
        }
        let per_event = matches!(
            &msg,
            LibraryMessage::EditorEvent { .. }
                | LibraryMessage::BrowserSearchChanged { .. }
                | LibraryMessage::BrowserRangeFilter { .. }
                | LibraryMessage::PrimitiveEditorEvent {
                    msg: PrimitiveEdit::Symbol(_) | PrimitiveEdit::Footprint(_),
                    ..
                }
                | LibraryMessage::SketchDragTicked { .. }
        );
        let shown_row = self.shown_browser_row();
        let bake_card_was_shown = self.footprint_bake_card_shown();
        let task = self.route_library_message(msg);
        // A library opened or closed changes the paths the Favorites views match.
        self.note_favorite_folds();
        // Properties and its Pick buttons act on the row in the panel context
        // (mockup row 127), so any change of selection rebuilds it.
        if self.shown_browser_row() != shown_row {
            self.refresh_panel_ctx();
        }
        // The footprint Bake card is in Properties (mockup row 190): when the
        // preview opens, a refused Bake included, Properties comes forward.
        let reveal = if !bake_card_was_shown && self.footprint_bake_card_shown() {
            self.show_panel(crate::panels::PanelKind::Properties)
        } else {
            Task::none()
        };
        let task = Task::batch([
            task,
            reveal,
            self.refresh_components_details_if_stale(),
            self.refresh_browser_previews(),
        ]);
        if per_event {
            self.sync_diagnostics_panel_ctx();
            // A part-number keystroke in the preview retitles its tab.
            self.sync_component_tab_titles();
            // The sketch canvas's words (role tags, units) for an editor the
            // message opened or changed; a comparison once they are current.
            self.sync_sketch_canvas_text();
            // A footprint switch owes its sketch a display solve (#3343);
            // this path skips `finish_update`, which starts it otherwise.
            return Task::batch([task, self.start_open_solves()]);
        }
        let finished = self.finish_update();
        // After the view caches are current, so the rows asked for are the
        // rows the panel now lists.
        Task::batch([task, finished, self.request_components_thumbnails()])
    }

    /// Whether the footprint editor in view shows its Bake card.
    fn footprint_bake_card_shown(&self) -> bool {
        self.active_footprint_editor().is_some_and(
            crate::library::editor::standalone::sketch_exit::FootprintBakeCard::is_shown,
        )
    }

    fn route_library_message(&mut self, msg: LibraryMessage) -> Task<Message> {
        match msg {
            LibraryMessage::OpenLibraryDialog => self.handle_open_library_dialog(),
            LibraryMessage::OpenLibraryAt(None) => Task::none(),
            LibraryMessage::OpenLibraryAt(Some(path)) => self.handle_open_library_at(path),
            LibraryMessage::CloseLibrary(path) => self.handle_close_library(path),
            LibraryMessage::OpenPicker => {
                self.library.picker = Some(PickerState::default());
                self.library.sync_view_caches_in(&self.ui_state.i18n);
                Task::none()
            }
            LibraryMessage::ClosePicker => {
                // Closed without a pick: the row that opened it gets no
                // result line. A pick closes the picker itself, so a late
                // close finds none open and leaves the waiting row alone.
                if self.library.picker.take().is_some() {
                    self.note_placement_cancelled();
                }
                Task::none()
            }

            // ── New Component flow ───────────────────────────────────
            // v0.13 — No modal. Append a draft row directly to the
            // active library's first table, then OpenComponentRow so
            // the Library Browser tab focuses the new row. The user
            // fills in the PN inline in the table and picks the
            // symbol / footprint via the Properties panel.
            //
            // When no library is open OR no table exists, nothing can
            // be appended; the handler tells the Messages panel why.
            LibraryMessage::NewComponent => self.handle_new_component(),
            LibraryMessage::BrowserBeginAddTable { library_path } => {
                self.handle_browser_begin_add_table(library_path)
            }
            LibraryMessage::BrowserSetNewTableName {
                library_path,
                value,
            } => self.handle_browser_set_new_table_name(library_path, value),
            LibraryMessage::BrowserCancelAddTable { library_path } => {
                self.handle_browser_cancel_add_table(library_path)
            }
            LibraryMessage::BrowserDeleteTable {
                library_path,
                table,
            } => self.handle_browser_delete_table(library_path, table),
            LibraryMessage::BrowserTableMenuToggled {
                library_path,
                table,
            } => self.handle_browser_table_menu_toggled(library_path, table),
            LibraryMessage::BrowserDismissDeleteError { library_path } => {
                self.handle_browser_dismiss_delete_error(library_path)
            }
            LibraryMessage::BrowserCommitPending { library_path } => {
                self.handle_browser_commit_pending(library_path)
            }
            LibraryMessage::BrowserCommitPendingDone {
                library_path,
                result,
            } => self.handle_browser_commit_pending_done(&library_path, result),
            LibraryMessage::BrowserBeginRenameTable {
                library_path,
                table,
            } => self.handle_browser_begin_rename_table(library_path, table),
            LibraryMessage::BrowserSetRenameName {
                library_path,
                value,
            } => self.handle_browser_set_rename_name(library_path, value),
            LibraryMessage::BrowserCancelRenameTable { library_path } => {
                self.handle_browser_cancel_rename_table(library_path)
            }
            LibraryMessage::BrowserConfirmRenameTable { library_path } => {
                self.handle_browser_confirm_rename_table(library_path)
            }
            LibraryMessage::BrowserConfirmAddTable { library_path } => {
                self.handle_browser_confirm_add_table(library_path)
            }

            LibraryMessage::OpenComponentRow {
                library_path,
                table,
                row_id,
            } => self.handle_open_component_row(library_path, table, row_id),
            // The Component Preview's Open Symbol / Footprint Editor buttons
            // share the one open path, stock copy diversion included (#1891).
            LibraryMessage::OpenPrimitiveEditor { path } => self.handle_open_primitive(path),
            LibraryMessage::OpenFootprintEditorFromRow { path, row } => {
                self.handle_open_footprint_from_row(path, row)
            }
            LibraryMessage::EditorEvent {
                library_path,
                table,
                row_id,
                msg,
            } => self.handle_editor_event(EditorAddress::new(library_path, table, row_id), msg),
            LibraryMessage::Picker(msg) => self.handle_picker_message(msg),
            LibraryMessage::Settings(msg) => self.handle_library_settings_message(msg),
            LibraryMessage::JumpToUseSite(site) => self.handle_jump_to_use_site(site),
            LibraryMessage::Noop => Task::none(),

            LibraryMessage::ConfirmCloseLibrary {
                library_path,
                dirty_editors,
            } => self.handle_confirm_close_library(library_path, dirty_editors),
            LibraryMessage::CloseLibraryConfirm(choice) => {
                self.handle_close_library_confirm(choice)
            }
            LibraryMessage::PlaceLibraryComponent {
                library_path,
                table,
                row_id,
            } => self.handle_place_library_component(library_path, table, row_id),
            LibraryMessage::DriftChecked(report) => self.handle_library_drift_checked(*report),
            LibraryMessage::SymbolDeleteClosedSheetsScanned(report) => {
                self.handle_symbol_delete_closed_sheets_scanned(*report)
            }
            LibraryMessage::SymbolDeleteClosedSheetsVerified(verdict) => {
                self.handle_symbol_delete_closed_sheets_verified(*verdict)
            }
            LibraryMessage::LibraryUpdateSymbolsRead(read) => {
                self.handle_library_update_symbols_read(*read)
            }
            LibraryMessage::LibraryUpdateClosedSheetsChecked(checked) => {
                self.handle_library_update_closed_sheets_checked(*checked)
            }
            LibraryMessage::BoardPartResolved {
                board,
                window,
                arm_epoch,
                result,
            } => self.handle_board_part_resolved(board, window, arm_epoch, result),
            LibraryMessage::LibraryComponentResolved {
                target_sheet,
                arm_epoch,
                library_path,
                result,
            } => self.handle_library_component_resolved(
                target_sheet,
                arm_epoch,
                library_path,
                result,
            ),
            LibraryMessage::DesignatorsScanned { generation, result } => {
                if self.apply_designator_scan(generation, &result) {
                    // A drop armed from an undocked window commits there.
                    let window = self
                        .interaction_state
                        .placement
                        .as_ref()
                        .and_then(|s| self.undocked_window_of_other_sheet(&s.target_sheet));
                    match window {
                        Some(window) => {
                            self.run_in_window_document(window, |app| app.commit_pending_drop())
                        }
                        None => self.commit_pending_drop(),
                    }
                } else {
                    Task::none()
                }
            }
            LibraryMessage::PlacedPart(msg) => self.dispatch_placed_part_message(msg),
            LibraryMessage::SymbolChoiceResolved {
                target_sheet,
                engine_instance,
                symbol_id,
                request,
                label,
                result,
            } => self.handle_symbol_choice_resolved(
                crate::app::handlers::library_symbol_choice::SwitchContext {
                    target_sheet,
                    engine_instance,
                    symbol_id,
                    request,
                    label,
                },
                result,
            ),
            LibraryMessage::CreateLibraryAt(project_root) => {
                self.handle_create_library_for_project(project_root)
            }
            LibraryMessage::CreateLibraryAtPath {
                project_path,
                lib_path,
            } => self.handle_prompt_library_create_options(project_path, lib_path),
            LibraryMessage::LibraryCreateOptionsToggleLfs => {
                self.handle_library_create_options_toggle_lfs()
            }
            LibraryMessage::LibraryCreateOptionsToggleGit => {
                self.handle_library_create_options_toggle_git()
            }
            LibraryMessage::LibraryCreateOptionsCancel => {
                self.library.create_options = None;
                Task::none()
            }
            LibraryMessage::LibraryCreateOptionsConfirm => {
                self.handle_library_create_options_confirm()
            }
            LibraryMessage::LibraryCreateOptionsRelocateRequested => {
                self.handle_library_create_options_relocate()
            }
            LibraryMessage::LibraryCreateOptionsOpenExistingRequested => {
                self.handle_library_create_options_open_existing()
            }
            LibraryMessage::AddLibrarySymbolFilePicked { project_id, path } => {
                self.handle_add_library_symbol_file_picked(project_id, path)
            }
            LibraryMessage::AddLibraryFootprintFilePicked { project_id, path } => {
                self.handle_add_library_footprint_file_picked(project_id, path)
            }
            LibraryMessage::AddLibraryFileWritten {
                project_id,
                path,
                result,
            } => self.handle_add_library_file_written(project_id, path, result),
            LibraryMessage::ComponentPreviewOpened {
                path,
                table,
                row_id,
            } => self.handle_component_preview_opened(path, table, row_id),
            LibraryMessage::PrimitiveEditorEvent { path, msg } => {
                self.handle_primitive_editor_event(path, msg)
            }
            LibraryMessage::SketchDragTicked { path, tick } => {
                self.handle_sketch_drag_ticked(path, tick)
            }
            // ── Library Browser tab ──────────────────────────────────
            LibraryMessage::OpenLibraryBrowser(path) => self.handle_open_library_browser(path),
            LibraryMessage::LibraryEditorRequested => match self.library_editor_target() {
                Some(path) => self.handle_open_library_browser(path),
                None => Task::none(),
            },
            LibraryMessage::MountFinished { path, prepared } => {
                self.handle_mount_finished(path, prepared)
            }
            LibraryMessage::OriginTrustConfirmed {
                origin,
                path,
                intent,
            } => self.handle_origin_trust_confirmed(origin, path, intent),
            LibraryMessage::OriginTrustSaved {
                origin,
                path,
                intent,
                saved,
            } => self.handle_origin_trust_saved(origin, path, intent, saved),
            LibraryMessage::RefreshFinished {
                path,
                generation,
                snapshot,
            } => {
                let task = self.handle_refresh_finished(path, generation, snapshot);
                self.close_libraries_whose_writes_are_done();
                task
            }
            LibraryMessage::PreviewsReread { readout } => {
                self.handle_previews_reread(readout);
                self.close_libraries_whose_writes_are_done();
                Task::none()
            }
            LibraryMessage::EditorReloaded { readout } => {
                let task = self.handle_editor_reloaded(readout);
                self.close_libraries_whose_writes_are_done();
                task
            }
            LibraryMessage::PreviewTabResolved { readout } => {
                self.handle_preview_tab_resolved(readout);
                self.close_libraries_whose_writes_are_done();
                Task::none()
            }
            LibraryMessage::RenumberSymbolRead {
                path,
                address,
                symbol,
                readout,
            } => {
                self.handle_renumber_symbol_read(&path, &(address, symbol), readout);
                self.close_libraries_whose_writes_are_done();
                Task::none()
            }
            LibraryMessage::AlternateSymbolResolved { readout } => {
                self.handle_alternate_symbol_resolved(readout);
                self.close_libraries_whose_writes_are_done();
                Task::none()
            }
            LibraryMessage::RowSummariesRead {
                generation,
                readout,
            } => {
                self.handle_row_summaries_read(generation, readout);
                self.close_libraries_whose_writes_are_done();
                Task::none()
            }
            LibraryMessage::WriteFinished(done) => self.handle_write_finished(*done),
            LibraryMessage::BrowserSelectTable {
                library_path,
                table,
            } => self.handle_browser_select_table(library_path, table),
            LibraryMessage::BrowserSearchChanged {
                library_path,
                value,
            } => self.handle_browser_search_changed(library_path, value),
            LibraryMessage::BrowserRangeFilter { library_path, msg } => {
                self.handle_browser_range_filter(library_path, msg)
            }
            LibraryMessage::BrowserSortColumn {
                library_path,
                column_key,
            } => self.handle_browser_sort_column(library_path, column_key),
            LibraryMessage::BrowserSelectRow {
                library_path,
                table,
                row_id,
            } => self.handle_browser_select_row(library_path, table, row_id),
            LibraryMessage::BrowserGridScrolled {
                library_path,
                offset_y,
            } => self.handle_browser_grid_scrolled(library_path, offset_y),
            LibraryMessage::BrowserGridResized {
                library_path,
                viewport_h,
            } => self.handle_browser_grid_resized(library_path, viewport_h),
            LibraryMessage::BrowserAddComponent {
                library_path,
                table,
            } => self.handle_browser_add_component(library_path, table),
            LibraryMessage::BrowserDeleteRowRequest {
                library_path,
                table,
                row_id,
            } => self.handle_browser_delete_row_request(library_path, table, row_id),
            LibraryMessage::BrowserDeleteRowConfirm {
                library_path,
                table,
                row_id,
            } => self.handle_browser_delete_row_confirm(library_path, table, row_id),
            LibraryMessage::BrowserDeleteRowCancel { library_path } => {
                self.handle_browser_delete_row_cancel(library_path)
            }
            LibraryMessage::OpenPrimitivePicker { kind, target } => {
                self.handle_open_primitive_picker(kind, target)
            }
            LibraryMessage::PrimitivePicker(msg) => self.handle_primitive_picker_msg(msg),
            LibraryMessage::BrowserOpenEditModal {
                library_path,
                table,
                row_id,
            } => self.handle_browser_open_edit_modal(library_path, table, row_id),
            LibraryMessage::BrowserEdit { library_path, msg } => {
                self.handle_browser_edit_msg(library_path, msg)
            }
            LibraryMessage::BrowserCellEdit {
                library_path,
                row_id,
                column,
                value,
            } => self.handle_browser_cell_edit(library_path, row_id, column, value),
            LibraryMessage::BrowserCellCommit {
                library_path,
                table,
                row_id,
                column,
            } => self.handle_browser_cell_commit(library_path, table, row_id, column),
            LibraryMessage::BrowserCellCancel {
                library_path,
                row_id,
                column,
            } => self.handle_browser_cell_cancel(library_path, row_id, column),
            LibraryMessage::BrowserSetLifecycleFilter {
                library_path,
                filter,
            } => self.handle_browser_set_lifecycle_filter(library_path, filter),
            LibraryMessage::BrowserClassFilterClicked { library_path, key } => {
                self.handle_browser_class_filter_clicked(library_path, key)
            }
            // ── Document Options modal (Tools ▸ Document Options) ──
            LibraryMessage::OpenDocumentOptions { library_path } => {
                self.handle_open_document_options(library_path)
            }
            LibraryMessage::DocumentOptionsSetSheetColor(c) => {
                self.handle_document_options_set_sheet_color(c)
            }
            LibraryMessage::DocumentOptionsToggleGrid => self.handle_document_options_toggle_grid(),
            LibraryMessage::DocumentOptionsGridSpacingPicked(mm) => {
                self.handle_document_options_grid_spacing_picked(mm)
            }
            LibraryMessage::DocumentOptionsUnitPicked(unit) => {
                self.handle_document_options_unit_picked(unit)
            }
            LibraryMessage::DocumentOptionsApply => self.handle_document_options_apply(),
            LibraryMessage::DocumentOptionsCancel => {
                self.library.document_options = None;
                Task::none()
            }

            // Recovery dialogs (Stage 10).
            LibraryMessage::RecoveryLibraryMissing(choice) => {
                handle_recovery_library_missing(self, choice)
            }
            LibraryMessage::RecoveryLibraryMissingLocateResult(picked) => {
                handle_recovery_library_missing_locate_result(self, picked)
            }
            LibraryMessage::RecoveryGitMissing(choice) => handle_recovery_git_missing(self, choice),
            LibraryMessage::GitReinitFinished { path, result } => {
                let task = recovery::handle_git_reinit_finished(self, path, result);
                self.close_libraries_whose_writes_are_done();
                task
            }
            LibraryMessage::RecoveryBrokenBinding(choice) => {
                handle_recovery_broken_binding(self, choice)
            }

            // ── Library Updates Available modal (Stage 16) ─────────
            LibraryMessage::LibraryUpdatesToggleSelection(symbol_uuid) => {
                self.handle_library_updates_toggle_selection(symbol_uuid)
            }
            LibraryMessage::LibraryUpdatesConflictAnswered {
                symbol_uuid,
                field,
                choice,
            } => self.handle_library_updates_conflict_answered(symbol_uuid, field, choice),
            LibraryMessage::LibraryUpdatesApply => self.handle_library_updates_apply(),
            LibraryMessage::LibraryUpdatesSkipAll => self.handle_library_updates_skip_all(),
            LibraryMessage::LibraryUpdatesCancel => {
                self.library.library_updates = None;
                self.show_next_queued_updates();
                Task::none()
            }
            LibraryMessage::LibraryUpdatesSelectAllToggled => {
                self.handle_library_updates_select_all_toggled()
            }

            // ── Components Panel (Stage 9) ────────────────────────────
            LibraryMessage::ComponentsPanelToggleLibrary(root) => {
                self.handle_components_panel_toggle_library(root)
            }
            LibraryMessage::ComponentsPanelSourceFilterChanged(source) => {
                let panel = &mut self.library.components_panel;
                panel.source_filter = source;
                Task::none()
            }
            LibraryMessage::ComponentsPanelAddMenuToggled => {
                let panel = &mut self.library.components_panel;
                panel.add_menu_open = !panel.add_menu_open;
                Task::none()
            }
            LibraryMessage::ComponentsPanelRowPressed(key) => {
                self.handle_components_panel_row_pressed(key)
            }
            LibraryMessage::ComponentsPanelRowRightClicked(key) => {
                self.handle_components_panel_row_right_clicked(key)
            }
            LibraryMessage::ComponentsPanelRowEntered(key) => {
                self.library.components_panel.hovered = Some(key);
                Task::none()
            }
            LibraryMessage::ComponentsPanelRowExited(key) => {
                let panel = &mut self.library.components_panel;
                if panel.hovered.as_ref() == Some(&key) {
                    panel.hovered = None;
                }
                Task::none()
            }
            LibraryMessage::ComponentsPanelRowMenuDismissed => {
                self.library.components_panel.row_menu = None;
                Task::none()
            }
            LibraryMessage::ComponentsPanelRowMenuPicked(action) => {
                self.handle_components_panel_row_menu_picked(action)
            }
            LibraryMessage::ComponentsPanelSplitDragStarted => {
                self.library.components_panel.split_dragging = true;
                self.handle_layout_drag_started(DragTarget::ComponentsSplit);
                Task::none()
            }
            LibraryMessage::ComponentsPanelSplitHovered(is_hovered) => {
                self.library.components_panel.split_hovered = is_hovered;
                Task::none()
            }
            LibraryMessage::ComponentsPanelPreviewMoved(pane, gesture) => {
                let zoom_step = self.ui_state.effective_zoom_step();
                self.library
                    .components_panel
                    .preview_views
                    .apply(pane, gesture, zoom_step);
                Task::none()
            }
            LibraryMessage::ComponentsPanelDetailsLoaded {
                key,
                generation,
                result,
            } => {
                self.library
                    .components_panel
                    .details
                    .finish(&key, generation, result);
                Task::none()
            }
            LibraryMessage::PropertiesFootprintCardLoaded { key, result } => {
                self.finish_footprint_card_load(key, result);
                Task::none()
            }
            LibraryMessage::ComponentsPanelFootprintPicked(reference) => {
                self.handle_components_panel_footprint_picked(reference)
            }
            LibraryMessage::ComponentsPanelSetFilter(value) => {
                self.library.components_panel.filter = value;
                Task::none()
            }
            LibraryMessage::IdClashNoticesDismissed => {
                self.library.id_clash_notices.clear();
                Task::none()
            }
            LibraryMessage::ComponentsPanelAddLibrary(source) => {
                self.handle_components_panel_add_library(source)
            }
            LibraryMessage::ComponentsPanelAddLibraryAt { source, path } => {
                // A library added while the Libraries page shows gets its
                // version control read like the rest (#2591).
                let picked = path.is_some();
                let added = self.handle_components_panel_add_library_at(source, path);
                let read = if picked {
                    self.refresh_start_library_vcs()
                } else {
                    Task::none()
                };
                Task::batch([added, read])
            }
            LibraryMessage::ComponentsPanelPromoteToGlobal(path) => {
                self.handle_components_panel_promote_to_global(path)
            }
            LibraryMessage::ComponentsPanelPlace {
                library_path,
                table,
                row_id,
            } => self.handle_components_panel_place(library_path, table, row_id),
            LibraryMessage::ExternalEditsPollTicked => {
                // Also catches a write turn released by a dropped task.
                self.close_libraries_whose_writes_are_done();
                self.handle_external_edits_poll_ticked()
            }
            LibraryMessage::ExternalEditsPolled(changed) => {
                self.handle_external_edits_polled(changed)
            }
            LibraryMessage::Lock(msg) => self.handle_row_lock(msg),
            LibraryMessage::PricingRefreshFinished {
                library_path,
                outcome,
            } => self.handle_pricing_refresh_finished(library_path, outcome),
            LibraryMessage::StockCopy(msg) => self.handle_stock_copy(msg),
            LibraryMessage::Import(msg) => self.handle_library_import(msg),
            LibraryMessage::ComponentsPanelRowStylePicked(style) => {
                self.handle_components_panel_row_style_picked(style)
            }
            LibraryMessage::ComponentsPanelThumbnailsLoaded(read) => {
                self.library.components_panel.thumbs.finish(read);
                Task::none()
            }
            LibraryMessage::ComponentsPanelOpenProjectClicked => {
                Task::done(Message::Menu(crate::menu_bar::MenuMessage::OpenProject))
            }
            LibraryMessage::ComponentsTable(msg) => self.handle_components_table(msg),
            LibraryMessage::Favorites(msg) => self.handle_favorites(msg),
            LibraryMessage::BrowserPreviewLoaded {
                key,
                generation,
                result,
            } => self.handle_browser_preview_loaded(key, generation, result),
            LibraryMessage::BrowserMoreMenuToggled { library_path } => {
                self.handle_browser_more_menu_toggled(library_path)
            }
            LibraryMessage::BrowserColumnsMenuToggled { library_path } => {
                if let Some(browser) = self.library.library_browsers.get_mut(&library_path) {
                    browser.columns_menu_open = !browser.columns_menu_open;
                }
                Task::none()
            }
            LibraryMessage::BrowserColumnToggled {
                library_path,
                column_key,
            } => {
                if let Some(browser) = self.library.library_browsers.get_mut(&library_path) {
                    browser.toggle_column(column_key);
                }
                Task::none()
            }
            LibraryMessage::BrowserPreviewToggled { library_path } => {
                if let Some(browser) = self.library.library_browsers.get_mut(&library_path) {
                    browser.preview_open = !browser.preview_open;
                }
                Task::none()
            }
        }
    }
}
