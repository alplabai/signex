use iced::Task;

use super::*;

mod board_status;
pub(crate) mod chord;
mod command_palette;
pub(in crate::app) mod detached_panel_menu;
mod document;
mod escape;
#[cfg(test)]
pub(in crate::app) mod escape_popup_tests;
#[cfg(test)]
mod first_run_tour_tests;
#[cfg(test)]
mod grid_properties_tests;
pub(crate) mod input;
mod keyboard;
mod keymap;
pub(crate) mod library;
mod main_canvas_work;
#[cfg(test)]
mod net_color_tests;
mod overlay;
mod pcb;
pub(in crate::app) use overlay::dismiss_first_run_tour_task;
#[cfg(test)]
mod prefs_async_tests;
mod text_edit;
mod tool;
mod ui;
mod variant_status;
#[cfg(test)]
mod variant_status_tests;
pub(in crate::app) mod window_action;
mod window_surfaces;

impl Signex {
    pub(crate) fn dispatch_update(&mut self, message: Message) -> Task<Message> {
        dispatch_update(self, message)
    }

    /// Window lifecycle, docking, and native-chrome message family
    /// (namespaced, ADR-0001 D3). Main + secondary window open / close /
    /// resize / scale, detach + reattach of modals, undocked tabs and
    /// floating panels, and the borderless-chrome drag / resize /
    /// minimize / maximize buttons. Routed from `dispatch_update`.
    pub(crate) fn dispatch_window_message(&mut self, message: WindowMsg) -> Task<Message> {
        dispatch_window_message(self, message)
    }
}

fn dispatch_update(app: &mut Signex, message: Message) -> Task<Message> {
    app.apply_pcb_renderer_dirty_hint(&message);

    match message {
        Message::PassiveCalculator(message) => {
            app.ui_state.passive_calculator.update(message);
            Task::none()
        }
        Message::Menu(msg) => app.handle_menu_message(msg),
        Message::Tab { window_id, msg } => {
            let task = app.handle_document_tab_message(window_id, msg);
            app.close_find_similar_if_sheet_changed();
            app.close_paste_array_if_sheet_changed();
            Task::batch([app.finish_update(), task])
        }
        Message::Dock(msg) => app.handle_dock_message(msg),
        Message::Input(msg) => app.dispatch_input_message(msg),
        Message::Library(msg) => app.dispatch_library_message(msg),
        Message::CommandPalette(msg) => app.dispatch_command_palette_message(msg),
        Message::Selection(request) => app.handle_selection_request(request),
        // Idle cursor move (the subscription forwards every one): only
        // the cached position changes, so skip the drag handlers and
        // `finish_update`'s per-event work (#111).
        // Dispatchers that skip `finish_update` leave the panel_ctx
        // mirrors / History dirty bit stale; the cheap (IO-free)
        // repair stays here, along with the drain + diagnostics
        // republish safety net (no-ops when nothing is queued).
        Message::Ui(UiMsg::DragMove(x, y)) if !app.is_layout_drag_active() => {
            app.interaction_state.last_mouse_pos = (x, y);
            app.sync_panel_ctx_mirrors();
            app.sync_diagnostics_panel_ctx();
            let history = app.refresh_history_panel_cheap();
            Task::batch([history, app.drain_pending_git_commits()])
        }
        Message::Ui(msg) => app.dispatch_ui_message(msg),
        // Canvas events keep their own top-level variants (hot path,
        // many emit sites). A deliberate pointer gesture dismisses the
        // first-run tour card (UX §4.3); a hover, and the fit and centre
        // commands a key or the menu sends, do not (#1994).
        Message::CanvasEvent(event) => {
            let dismissal = app.dismiss_first_run_tour_on(&event);
            Task::batch([dismissal, app.handle_canvas_interaction_event(event)])
        }
        Message::CanvasEventInWindow { window_id, event } => {
            let dismissal = app.dismiss_first_run_tour_on(&event);
            Task::batch([
                dismissal,
                app.handle_canvas_event_in_window(window_id, event),
            ])
        }
        Message::GridProperties(msg) => app.dispatch_grid_properties_message(msg),
        Message::SelectionFilter(msg) => app.dispatch_selection_filter_message(msg),
        Message::TextEdit(msg) => app.dispatch_text_edit_message(msg),
        Message::Tool(msg) => app.dispatch_tool_message(msg),
        Message::Edit(msg) => app.dispatch_edit_message(msg),
        Message::File(msg) => app.dispatch_file_message(msg),
        Message::Agent(msg) => app.dispatch_agent_message(msg),
        Message::Export(msg) => app.dispatch_export_message(msg),
        Message::PrintPreview(msg) => app.dispatch_print_preview_message(msg),
        Message::BomPreview(msg) => app.dispatch_bom_preview_message(msg),
        Message::Overlay(msg) => app.dispatch_overlay_message(msg),
        Message::FindReplaceMsg(msg) => app.handle_find_replace_message(msg),
        Message::ActiveBar(msg) => app.handle_active_bar_message(msg),
        Message::Project(msg) => {
            let task = app.dispatch_project_message(msg);
            Task::batch([task, app.finish_update()])
        }
        Message::ContextMenu(msg) => {
            // A right-click on the canvas is a gesture too (#1994).
            let dismissal = match msg {
                ContextMenuMsg::Show(..) => app.dismiss_first_run_tour(),
                _ => Task::none(),
            };
            // The menu takes the cursor: a card the canvas showed must go.
            if matches!(
                msg,
                ContextMenuMsg::Show(..)
                    | ContextMenuMsg::ShowProjectTree(_)
                    | ContextMenuMsg::ShowTab(_)
            ) {
                app.clear_canvas_hover();
            }
            Task::batch([dismissal, app.dispatch_context_menu_message(msg)])
        }
        Message::Annotate(msg) => app.dispatch_annotate_message(msg),
        Message::Erc(msg) => app.dispatch_erc_message(msg),
        Message::Preferences(msg) => app.dispatch_preferences_message(msg),
        Message::EnableVersionControl(msg) => app.dispatch_enable_version_control_message(msg),
        Message::Rename(msg) => app.dispatch_rename_message(msg),
        Message::Remove(msg) => app.dispatch_remove_message(msg),
        Message::Window(msg) => app.dispatch_window_message(msg),
        Message::DockLayout(msg) => app.dispatch_dock_layout_message(msg),
        Message::SearchPrefs(msg) => app.dispatch_search_prefs_message(msg),
        Message::Autosave(msg) => app.dispatch_autosave_message(msg),
        Message::MoveSelection(msg) => app.dispatch_move_selection_message(msg),
        Message::NetColor(msg) => app.dispatch_net_color_message(msg),
        Message::ParameterManager(msg) => app.dispatch_parameter_manager_message(msg),
        Message::PcbCanvas(msg) => app.dispatch_pcb_canvas_message(msg),
        Message::Pcb(msg) => app.dispatch_pcb_message(msg),
        Message::CrossProbe(msg) => app.dispatch_cross_probe_message(msg),
        Message::UpdatePcb(msg) => app.dispatch_update_pcb_message(msg),
        Message::PanZoomBench(msg) => app.dispatch_pan_zoom_bench_message(msg),
        #[cfg(feature = "input-bench")]
        Message::InputBench(msg) => app.dispatch_input_bench_message(msg),
        Message::DiffPairClasses(msg) => app.dispatch_diff_pair_classes_message(msg),
        Message::GerberViewer(msg) => app.dispatch_gerber_viewer_message(msg),
        Message::BlockDiagram(msg) => app.dispatch_block_diagram_message(msg),
        Message::Extension(msg) => app.route_extension_message(msg),
    }
}

fn dispatch_window_message(app: &mut Signex, message: WindowMsg) -> Task<Message> {
    match message {
        WindowMsg::WindowResizedFor(id, w, h) => {
            // A minimised window reports 0x0: keep the last real size,
            // so nothing is fitted or laid out against it, and the
            // restore arrives as a resize to the size already stored.
            if !UiState::is_real_window_size((w, h)) {
                return Task::none();
            }
            let settle = app.note_window_geometry_changed(id);
            // Only main-window resizes drive layout math. Detached
            // modal + undocked-tab windows have their own sizes
            // that would otherwise clobber the main-window state.
            if app.ui_state.main_window_id == Some(id) {
                let before = app.canvas_bounds();
                app.ui_state.window_size = (w, h);
                app.follow_main_canvas_resize(before);
                return Task::batch([settle, app.main_window_monitor_task(id)]);
            }
            // An undocked tab window's own size places its overlays.
            app.follow_undocked_window_resize(id, (w, h));
            app.ui_state.set_undocked_window_size(id, (w, h));
            settle
        }
        WindowMsg::WindowMoved(id) => app.note_window_geometry_changed(id),
        WindowMsg::WindowGeometrySettled(id) => app.window_geometry_settled(id),
        WindowMsg::WindowGeometryRead(readout) => app.window_geometry_read(*readout),
        WindowMsg::WindowGeometrySaved(result) => app.window_geometry_saved(result),
        WindowMsg::TileRequested(layout) => app.tile(layout),
        WindowMsg::UntileRequested => app.untile_documents(),
        WindowMsg::TilePanePressed(pane) => app.focus_tile_pane(pane),
        WindowMsg::Pane(msg) => app.dispatch_pane_message(msg),
        WindowMsg::WindowScaleChanged(id, scale) => {
            // The CPU canvas caches its geometry, which was drawn with the
            // old scale; a move to another display keeps the logical
            // bounds, so nothing else would redraw it (#1887).
            // A window without a canvas (a detached modal or panel) has
            // nothing to redraw, and must not clear the main canvas.
            let has_canvas = app.ui_state.main_window_id == Some(id)
                || app.interaction_state.canvases.contains_key(&id);
            let changed = app.ui_state.set_window_os_scale(id, scale);
            if changed && app.ui_state.main_window_id == Some(id) {
                app.document_view.panel_ctx.device_px_per_logical_px =
                    app.ui_state.main_device_px_per_logical_px();
            }
            if changed && has_canvas {
                let slot = app.interaction_state.canvas_for_window_mut(id);
                slot.clear_bg_cache();
                slot.clear_content_cache();
            }
            // A scale with no text pointer yet gets one (#4194).
            app.ui_state
                .create_text_pointers()
                .map(|msg| Message::Window(WindowMsg::TextPointer(msg)))
        }
        WindowMsg::MainWindowOpened(id) => {
            app.ui_state.main_window_id = Some(id);
            app.ui_state.main_window_opened = true;
            // The app's faces are loaded now: measure the menu row (#4039).
            app.ui_state.refresh_menu_row_width();
            // Pull the real initial size from winit — opening the
            // window at Settings.size doesn't always land at
            // exactly that size (OS DPI scaling, display clamps).
            // Without this, Active-Bar dropdown positions are off
            // until the user physically resizes the window.
            let size_task = iced::window::size(id).map(move |size| {
                Message::Window(WindowMsg::WindowResizedFor(id, size.width, size.height))
            });
            // Read the scale factor: it picks the wordmark PNG tier and
            // sets the stroke floor of the canvases. Later changes (a
            // move to another screen) arrive as `Rescaled` events.
            let scale_task = window_scale_task(id);
            // Re-add Windows 11 DWM rounded corners + drop shadow
            // (silently no-ops on Windows 10 and non-Windows). Has
            // to run after the HWND is alive, hence here rather than
            // in bootstrap.
            let corners_task = crate::chrome::apply_rounded_corners::<Message>(id);
            let settle = app.note_window_geometry_changed(id);
            let graphics = app.probe_graphics();
            let pipelines = app.watch_pipelines();
            iced::Task::batch([
                size_task,
                scale_task,
                corners_task,
                settle,
                graphics,
                pipelines,
            ])
        }
        WindowMsg::GraphicsReported(report) => app.handle_graphics_reported(report),
        WindowMsg::PipelinesChecked(verdict) => app.handle_pipelines_checked(verdict),
        WindowMsg::SecondaryWindowClosed(id) => {
            // Main window closed → terminate the process.
            if app.ui_state.main_window_id == Some(id) {
                // No window is left to ask in: a keymap write that does
                // not save no longer holds the exit (#3325).
                app.ui_state.main_window_opened = false;
                return app.exit_once_exports_ended();
            }
            // The quit closes every window: what this one showed stays as it
            // was, and so does the saved layout (#4567).
            if app.ui_state.quit_end.is_final() {
                return Task::none();
            }
            app.ui_state.forget_window_os_scale(id);
            app.forget_window_geometry(id);
            app.ui_state.forget_undocked_window_size(id);
            app.close_overlays_owned_by(id);
            if app.ui_state.focused_window == Some(id) {
                app.ui_state.focused_window = None;
            }
            let mut layout_persist = Task::none();
            let mut quit_answer = Task::none();
            let mut dialog_cleanup = Task::none();
            let mut annotate_close = Task::none();
            let mut prefs_probe = Task::none();
            // Drop the entry and dismiss the backing modal state so
            // closing the OS window fully exits the modal instead of
            // reattaching a phantom copy to the main window on the
            // next view frame. Phase 3 will add undocked-tab cleanup
            // here too.
            let owner = app.ui_state.library_modal_owners.remove(&id);
            app.ui_state.modal_window_sizes.remove(&id);
            if let Some(kind) = app.ui_state.windows.remove(&id) {
                use super::state::{ModalId, WindowKind};
                match kind {
                    WindowKind::DetachedModal(modal) => match modal {
                        // The dialog's own close: its confirms go with it.
                        ModalId::AnnotateDialog => {
                            annotate_close = app.handle_close_annotate_dialog();
                        }
                        ModalId::AnnotateResetConfirm => {
                            app.ui_state.annotate_reset_confirm = false
                        }
                        ModalId::ReprefixConfirm => app.ui_state.reprefix_confirm = None,
                        ModalId::ErcDialog => app.ui_state.erc_dialog_open = false,
                        ModalId::Preferences => {
                            // Backstop for a Preferences window destroyed
                            // outside the guarded close paths (which all
                            // refuse to close while dirty): if unsaved
                            // live previews are still active, revert them
                            // so e.g. the experimental PCB GPU render
                            // toggle can't linger enabled with the
                            // checkbox showing unchecked. Gated on dirty
                            // so a clean close doesn't pay the full
                            // revert (keymap-profile rebuild + canvas
                            // cache clears — a visible re-tessellation
                            // hitch on a large board) for a no-op. A
                            // keymap write still running is not
                            // discarded: if it fails, its draft reopens
                            // (#3325).
                            if app.ui_state.preferences_dirty {
                                app.revert_preferences_drafts();
                                prefs_probe = app.probe_preferences_files();
                            }
                            app.ui_state.preferences_open = false;
                            // #4084: the panels stop previewing the text
                            // size, in every window.
                            app.ui_state.sync_text_scale();
                            app.sync_text_scale_mirrors();
                        }
                        ModalId::FindReplace => app.ui_state.find_replace.open = false,
                        ModalId::MoveSelection => app.ui_state.move_selection.open = false,
                        ModalId::NetColorPalette => app.ui_state.net_color_palette_open = false,
                        ModalId::ParameterManager => {
                            app.end_parameter_edit_runs();
                            app.ui_state.parameter_manager_open = false;
                            *app.ui_state.parameter_table = Default::default();
                        }
                        // A Cancel: nothing was applied.
                        ModalId::ParameterImport => app.ui_state.parameter_import = None,
                        ModalId::PinImport => app.ui_state.pin_import = None,
                        ModalId::RenameDialog => app.ui_state.rename_dialog = None,
                        ModalId::RemoveDialog => app.ui_state.remove_dialog = None,
                        ModalId::PrintPreview => app.dismiss_print_preview(),
                        ModalId::BomPreview => app.document_view.bom_preview = None,
                        ModalId::EnableVersionControl => {
                            app.close_enable_version_control_dialog();
                        }
                        ModalId::GridProperties => {
                            app.ui_state.grid_properties = None;
                        }
                        ModalId::SelectionFilterCustom => {
                            app.ui_state.selection_filter_custom = None;
                        }
                        // A Cancel, unless Create is writing: then the
                        // draft stays and the sync reopens the window.
                        ModalId::NewProject => {
                            if app
                                .ui_state
                                .new_project
                                .as_ref()
                                .is_some_and(|s| s.creating.is_none())
                            {
                                dialog_cleanup = app.cancel_new_project_dialog();
                            }
                        }
                        ModalId::About => app.ui_state.about_open = false,
                        ModalId::KeyboardShortcuts => app.ui_state.keyboard_shortcuts_open = false,
                        ModalId::PassiveCalculator => app.ui_state.passive_calculator_open = false,
                        ModalId::FirstRunTour => app.ui_state.first_run_tour_open = false,
                        ModalId::CreateChildSheet => app.ui_state.create_child_sheet_confirm = None,
                        // A window that went away without a close
                        // request is a Cancel, never a Discard.
                        ModalId::ErrorNotice => {
                            app.held_drafts_card_dismissed();
                            app.document_view.close_error_notice();
                        }
                        ModalId::NetlistIncompletePrompt => {
                            app.document_view.netlist_incomplete_prompt = None
                        }
                        ModalId::AutosaveRecovery => app.note_recovery_window_vanished(),
                        ModalId::ProjectCloseConfirm => app.project_close_prompt_vanished(),
                        // A prompt window that vanished is a Cancel: the
                        // pending system quit request is answered too.
                        ModalId::AppQuitConfirm => quit_answer = app.app_quit_prompt_vanished(),
                        // A window that vanished without a close request
                        // is a Cancel: nothing is written or deleted.
                        ModalId::LibraryPicker => app.library.picker = None,
                        ModalId::LibraryPrimitivePicker => app.library.primitive_picker = None,
                        ModalId::LibraryDocumentOptions => app.library.document_options = None,
                        ModalId::LibraryCreateOptions => app.library.create_options = None,
                        ModalId::LibraryStockCopy => app.library.stock_copy = None,
                        ModalId::LibraryUpdates => app.library.library_updates = None,
                        ModalId::LibraryImport => {
                            dialog_cleanup = app.import_dialog_window_vanished()
                        }
                        ModalId::LibraryCloseConfirm => app.library.close_library_confirm = None,
                        ModalId::NetColorCustom => app.ui_state.net_color_custom.show = false,
                        // Never auto-decided: the sync shows it again.
                        ModalId::LibraryRecovery => app.note_recovery_window_vanished(),
                        // The edit form keeps its typed text: the window comes
                        // back, twice at most, then it stays in the window.
                        ModalId::LibraryEditRow => {
                            if let Some(path) = owner {
                                let count = app
                                    .ui_state
                                    .edit_row_window_vanished
                                    .entry(path)
                                    .or_insert(0);
                                *count += 1;
                                if *count == 2 {
                                    crate::diagnostics::log_warning(
                                        "An Edit Component Details window closed twice \
                                             unanswered; it now stays in the main window",
                                    );
                                }
                            }
                        }
                        // A confirm that vanished is a Cancel.
                        ModalId::LibraryDeleteConfirm => {
                            if let Some(path) = owner
                                && let Some(browser) = app.library.library_browsers.get_mut(&path)
                            {
                                browser.delete_confirm = None;
                            }
                        }
                    },
                    // Closing an undocked-tab window is the reattach
                    // gesture — the tab itself stays in
                    // document_state.tabs. Drop the per-window
                    // canvas so we don't leak caches for a window
                    // that's gone.
                    WindowKind::UndockedTab { path, .. } => {
                        app.drop_undocked_window(id, Some(&path));
                    }
                    // Closing a detached panel reattaches it to the
                    // dock so the user doesn't lose access to the
                    // panel kind. It goes back to its home region
                    // rather than always to the right column, and
                    // `show_panel` makes it the active tab there.
                    // The `windows.remove` above already dropped
                    // this window, so the dock call is the whole
                    // job — no detached copy is left to focus.
                    // A window an extension's `close_message` closed
                    // leaves its panel closed, wherever it was (#4039).
                    WindowKind::DetachedPanel(kind) => {
                        let closing = &mut app.extensions.panel_windows_closing;
                        if let Some(at) = closing.iter().position(|w| *w == id) {
                            closing.remove(at);
                            app.document_view.dock.close_panel(kind);
                        } else {
                            app.document_view.dock.show_panel(kind);
                        }
                        layout_persist = app.persist_dock_layout_soon();
                    }
                    // The Component Preview lives as a tab in the
                    // main window; its state outlasts the
                    // detached OS window. Closing the OS window
                    // re-docks the editor to the main-window tab
                    // bar — `document_state.row_drafts` keeps the in-flight
                    // edits keyed by `(library_path, table,
                    // row_id)`, and the main-window tab
                    // already exists, so there's nothing to do
                    // here beyond letting the window-id mapping
                    // drop above.
                    WindowKind::ComponentEditor { .. } => {}
                }
            }
            Task::batch([
                layout_persist,
                quit_answer,
                annotate_close,
                dialog_cleanup,
                prefs_probe,
            ])
        }
        WindowMsg::DetachModal(modal) => app.handle_detach_modal(modal),
        WindowMsg::DetachedModalOpened { modal, id } => {
            // handle_detach_modal already inserted the entry when the
            // open was requested.  Re-inserting here is fine when the
            // window is still tracked, but if close_detached_modal
            // already removed it before this callback arrived (a race
            // where the user closes the dialog before the OS confirms
            // the window open), re-inserting would leave a stale entry
            // that blocks every subsequent open attempt.
            if app.ui_state.windows.contains_key(&id) {
                app.ui_state
                    .windows
                    .insert(id, super::state::WindowKind::DetachedModal(modal));
            }
            // Any lingering drag state belongs to the main window —
            // once the modal is popped out, the OS handles window
            // drags directly.
            app.ui_state.modal_dragging = None;
            // Win11 DWM rounded corners on the detached window so
            // its edges visually match the modal_card's 8 px
            // radius. Silent no-op on Win10 / non-Windows.
            // Without this the OS paints the window with hard
            // corners and the modal_card's rounded border is
            // hidden inside a square OS frame.
            //
            // Focus the window as it settles. A freshly-opened
            // detached window inherits `Level::Normal` and is not
            // raised by the OS, so it can appear *behind* the main
            // window — the user would have to move the main window
            // to find the dialog. Focusing here is permitted:
            // signex owns the foreground at the moment it opens the
            // modal, so the OS honours the request (unlike a
            // foreground grab from a background process).
            Task::batch([
                app.focus_new_project_name_once_open(modal),
                app.focus_move_selection_dx_once_open(modal),
                app.focus_rename_field_once_open(modal),
                crate::chrome::apply_rounded_corners::<Message>(id),
                iced::window::gain_focus(id),
                window_scale_task(id),
            ])
        }
        WindowMsg::UndockTab(idx) => app.handle_undock_tab(idx),
        WindowMsg::UndockedTabOpened { path, id } => {
            // The entry was inserted when the open was requested; if
            // the window closed before the OS confirmed the open, do
            // not resurrect it (stale window + canvas leak).
            if !app.ui_state.windows.contains_key(&id) {
                return Task::none();
            }
            let title = app
                .document_state
                .tabs
                .iter()
                .find(|t| t.path == path)
                .map(|t| t.title.clone())
                .unwrap_or_default();
            app.ui_state.windows.insert(
                id,
                super::state::WindowKind::UndockedTab {
                    path: path.clone(),
                    title,
                },
            );
            // Spin up a fresh canvas for this window, seeded from
            // the engine that the tab points at so the new window
            // renders the correct schematic from its first frame.
            // Pan/zoom/selection start at CanvasSlot::new
            // defaults — independent of the main canvas.
            // The tab need not be main's active one: its sheet names its
            // paper. A tab with no sheet keeps the main canvas's.
            let main = &app.interaction_state.canvas;
            let paper = app.document_state.engines.get(&path).map_or(
                (main.paper_width_mm, main.paper_height_mm),
                |engine| {
                    let size =
                        super::projector::effective_paper_size(&engine.document().paper_size);
                    crate::panels::paper_dimensions(&size)
                },
            );
            let per_window = app.seeded_canvas_slot(&path, paper);
            app.interaction_state.canvases.insert(id, per_window);
            // A PCB tab gets its own PCB canvas too, so panning one
            // window no longer moves the other (#494).
            if let Some(per_window_pcb) = app.new_pcb_canvas_for(&path) {
                app.interaction_state
                    .pcb_canvases
                    .insert(id, per_window_pcb);
            }
            // The main window no longer shows it: main's commands must
            // not keep editing the document that moved away.
            app.leave_undocked_active_tab(&path);
            app.refresh_window_panel_ctxs(None);
            // One pane fewer in the main window (#2249).
            app.settle_document_tiling();
            // Raise + focus the undocked tab window — like the
            // detached modal, it opens at `Level::Normal` and can
            // land behind the main window otherwise.
            Task::batch([iced::window::gain_focus(id), window_scale_task(id)])
        }
        WindowMsg::ReattachTab(id) => {
            // Pre-remove so the tab bar shows the reattached tab on
            // the next view frame even before the OS-level close
            // fires `SecondaryWindowClosed`. Clear the per-window
            // canvas here too — otherwise `SecondaryWindowClosed`
            // short-circuits on `windows.remove -> None` and the
            // canvas cache + selection leak.
            app.close_overlays_owned_by(id);
            app.ui_state.forget_undocked_window_size(id);
            let reattached = app.ui_state.windows.remove(&id);
            let tab = match &reattached {
                Some(super::state::WindowKind::UndockedTab { path, .. }) => Some(path.as_path()),
                _ => None,
            };
            // The tab is back in the main window, as a pane when tiled.
            app.drop_undocked_window(id, tab);
            iced::window::close(id)
        }
        WindowMsg::DetachFloatingPanel(idx) => app.handle_detach_floating_panel(idx),
        WindowMsg::DetachedPanelOpened { kind, id } => {
            // The entry was inserted when the open was requested; if
            // the window closed before the OS confirmed the open, do
            // not resurrect it (stale window + canvas leak).
            if !app.ui_state.windows.contains_key(&id) {
                return Task::none();
            }
            app.ui_state
                .windows
                .insert(id, super::state::WindowKind::DetachedPanel(kind));
            // Raise + focus the detached panel window — same
            // `Level::Normal` open-behind issue as the modal/tab.
            Task::batch([iced::window::gain_focus(id), window_scale_task(id)])
        }
        WindowMsg::FullWindow(msg) => app.dispatch_full_window_message(msg),
        WindowMsg::TextPointer(msg) => app
            .ui_state
            .update_text_pointer(msg)
            .map(|msg| Message::Window(WindowMsg::TextPointer(msg))),
        // Dock back closes the panel's window; `SecondaryWindowClosed`
        // then re-docks the panel in its home region, as the close does.
        WindowMsg::DetachedPanelDockBackPressed(id) => {
            if matches!(
                app.ui_state.windows.get(&id),
                Some(super::state::WindowKind::DetachedPanel(_))
            ) {
                iced::window::close(id)
            } else {
                Task::none()
            }
        }
        WindowMsg::StartMainWindowDrag => {
            // Title-bar drag diagnosis: the press reached a drag zone.
            let window = app.ui_state.main_window_id;
            tracing::debug!(?window, "title bar: drag zone pressed");
            match window {
                Some(id) => crate::chrome::start_window_drag(id),
                None => Task::none(),
            }
        }
        WindowMsg::StartMainWindowResize(direction) => match app.ui_state.main_window_id {
            Some(id) => crate::chrome::start_window_resize(id, direction),
            None => Task::none(),
        },
        WindowMsg::DialogTitleBarPressed(id) => crate::chrome::start_window_drag(id),
        WindowMsg::DialogEdgePressed(id, direction) => {
            crate::chrome::start_window_resize(id, direction)
        }
        WindowMsg::DialogCloseClicked(id) => {
            app.update(Message::Window(WindowMsg::WindowCloseRequested(id)))
        }
        WindowMsg::MinimizeMainWindow => match app.ui_state.main_window_id {
            Some(id) => iced::window::minimize(id, true),
            None => Task::none(),
        },
        WindowMsg::ToggleMaximizeMainWindow => match app.ui_state.main_window_id {
            Some(id) => iced::window::toggle_maximize(id),
            None => Task::none(),
        },
        WindowMsg::CloseMainWindow => app.handle_app_quit_started(),
        WindowMsg::LockedWindowClicked => match app.locking_confirm_window() {
            Some(id) => iced::window::gain_focus(id),
            None => Task::none(),
        },
        WindowMsg::WindowFocused(id) => {
            app.ui_state.focused_window = Some(id);
            Task::none()
        }
        WindowMsg::WindowUnfocused(id) => {
            if app.ui_state.focused_window == Some(id) {
                app.ui_state.focused_window = None;
            }
            // No edge pan behind Alt+Tab (#2872).
            app.forget_edge_pan_pointers();
            // A BOM column drag does not outlive the focus (#2616).
            app.end_bom_column_drag();
            app.end_pcb_drag_on_focus_loss(id)
        }
        WindowMsg::NativeMenuRowChosen(action) => app.handle_native_menu_row_chosen(action),
        WindowMsg::NativeMenuFailed(reason) => app.handle_native_menu_failed(&reason),
        WindowMsg::QuitRequested => {
            crate::diagnostics::log_info("Quit: the system asked Signex to quit");
            app.handle_app_quit_started()
        }
        WindowMsg::ControlsLayoutDetected(layout) => app.handle_controls_layout_detected(layout),
        WindowMsg::MainWindowMonitorSizeRead(size) => {
            app.ui_state.main_window_monitor_size = size;
            Task::none()
        }
        WindowMsg::WindowFullscreenChanged(id, fullscreen) => {
            // Undocked tabs and detached modals report their own flag.
            if app.ui_state.main_window_id == Some(id) {
                app.ui_state.main_window_fullscreen = fullscreen;
            }
            Task::none()
        }
        WindowMsg::WindowCloseRequested(id) => {
            // OS close request (Alt+F4 / native close). Windows are
            // opened with `exit_on_close_request: false`, so route the main window through
            // the unsaved-changes guard, a detached modal through its
            // own close message, and close any other window directly.
            if app.ui_state.main_window_id == Some(id) {
                // The window is gone before another read could finish.
                app.persist_main_geometry_on_close();
                app.handle_app_quit_started()
            } else if let Some(super::state::WindowKind::DetachedModal(modal)) =
                app.ui_state.windows.get(&id).cloned()
                && let Some(close) = app.window_close_message(id, modal)
            {
                // The native close button of a detached modal runs
                // the modal's own close message, so the dirty guard
                // (Preferences keeps the window open until the user
                // saves or discards), the state reset and the window
                // close are the same as for the in-body close.
                app.update(close)
            } else {
                iced::window::close(id)
            }
        }
    }
}

/// Ask winit for a window's OS scale; the answer lands as
/// `WindowMsg::WindowScaleChanged` (#1887).
fn window_scale_task(id: iced::window::Id) -> Task<Message> {
    iced::window::scale_factor(id)
        .map(move |s| Message::Window(WindowMsg::WindowScaleChanged(id, s)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::{DockMessage, PanelPosition, PanelSite};
    use crate::panels::PanelKind;

    /// A detached Projects panel that was last docked in the bottom region,
    /// not its home (left).
    fn detached_from_bottom(app: &mut Signex) -> iced::window::Id {
        let kind = PanelKind::Projects;
        let dock = &mut app.document_view.dock;
        dock.close_panel(kind);
        dock.add_panel(PanelPosition::Bottom, kind);
        let Some(PanelSite::Docked(pos, idx)) = dock.locate(kind) else {
            panic!("Projects is docked at the bottom");
        };
        dock.update(DockMessage::UndockPanel(pos, idx));
        let Some(PanelSite::Floating(idx)) = dock.locate(kind) else {
            panic!("Projects floats");
        };
        let _ = app.update(Message::Window(WindowMsg::DetachFloatingPanel(idx)));
        let detached = app.ui_state.windows.iter().find_map(|(id, window)| {
            matches!(
                window,
                super::super::state::WindowKind::DetachedPanel(PanelKind::Projects)
            )
            .then_some(*id)
        });
        let Some(id) = detached else {
            panic!("Projects has a detached window");
        };
        assert!(app.document_view.dock.locate(kind).is_none());
        id
    }

    fn home_region_holds_projects(app: &Signex) -> bool {
        matches!(
            app.document_view.dock.locate(PanelKind::Projects),
            Some(PanelSite::Docked(PanelPosition::Left, _))
        )
    }

    /// DECISIONS 2026-11-20 (h): Dock back re-docks a detached panel in its
    /// home region, not the last region it was in (mockup row 8).
    #[test]
    fn dock_back_re_docks_a_detached_panel_in_its_home_region() {
        let (mut app, _boot) = Signex::new();
        let id = detached_from_bottom(&mut app);

        let close = app.update(Message::Window(WindowMsg::DetachedPanelDockBackPressed(id)));
        assert_ne!(close.units(), 0, "Dock back closes the window");
        let _ = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(id)));

        assert!(home_region_holds_projects(&app));
        assert!(
            !app.document_view
                .dock
                .panel_kinds(PanelPosition::Bottom)
                .contains(&PanelKind::Projects)
        );
    }

    /// The window's close re-docks the same way as Dock back.
    #[test]
    fn closing_a_detached_panel_window_re_docks_it_in_its_home_region() {
        let (mut app, _boot) = Signex::new();
        let id = detached_from_bottom(&mut app);

        let _ = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(id)));

        assert!(!app.ui_state.windows.contains_key(&id));
        assert!(home_region_holds_projects(&app));
    }
}
