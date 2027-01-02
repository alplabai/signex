use iced::Task;

use super::super::*;

impl Signex {
    pub(super) fn dispatch_overlay_message(&mut self, message: OverlayMsg) -> Task<Message> {
        match message {
            OverlayMsg::TogglePanelList => {
                self.ui_state.panel_list_open = !self.ui_state.panel_list_open;
                // The two status-bar popovers never stand together.
                self.ui_state.grid_snap_popover = None;
                Task::none()
            }
            OverlayMsg::OpenPanel(kind) => {
                // The generic panel-list entry point. It used to send
                // *every* kind to the right column, so picking a panel
                // whose home is elsewhere — Projects, Components, ERC —
                // grew a second copy on the right (#641).
                self.ui_state.panel_list_open = false;
                let shown = self.show_panel(kind);
                // A panel opened into an empty dock gives the undocked
                // windows their panel contexts and History loads.
                Task::batch([shown, self.finish_update()])
            }
            OverlayMsg::PanelToggled(kind) => {
                self.ui_state.panel_list_open = false;
                let toggled = self.toggle_panel(kind);
                Task::batch([toggled, self.finish_update()])
            }
            OverlayMsg::PanelCloseRequested(kind) => {
                let closed = self.close_panel_anywhere(kind);
                Task::batch([closed, self.finish_update()])
            }
            OverlayMsg::OpenFind => self.handle_find_replace_open_requested(false),
            OverlayMsg::OpenReplace => self.handle_find_replace_open_requested(true),
            // Find shows in its own OS window whichever sheet it searches,
            // so a press in any window closes it (docs/DETACHED_MODALS.md).
            OverlayMsg::FindToggled if self.ui_state.find_replace.open => {
                self.handle_find_replace_message(crate::find_replace::FindReplaceMsg::Close)
            }
            OverlayMsg::FindToggled => self.handle_find_replace_open_requested(false),
            OverlayMsg::CloseKeyboardShortcuts => {
                self.ui_state.keyboard_shortcuts_open = false;
                Task::none()
            }
            OverlayMsg::CloseAbout => {
                self.ui_state.about_open = false;
                Task::none()
            }
            OverlayMsg::CopyAboutInfo => {
                let text = crate::about::version_info_text(&self.ui_state.branding.product_name);
                crate::io_ports::copy_text(text)
            }
            OverlayMsg::OpenLink(link) => {
                crate::about::open_link(self.ui_state.io.opener, link, |detail| {
                    Message::Overlay(OverlayMsg::LinkOpenFailed(detail))
                })
            }
            OverlayMsg::LinkOpenFailed(detail) => {
                self.document_view.error_notice =
                    Some(crate::app::state::ErrorNotice::link(detail));
                Task::none()
            }
            // Tools > Passive Network Calculator. Deliberately an in-app
            // modal and not an OS window: Signex runs borderless
            // (`bootstrap/new.rs`; only the macOS native title bar
            // differs), so a default
            // `iced::window::open` would arrive with a native title bar
            // that appears nowhere else in the app. Setting the flag while
            // it is already open is a no-op, matching every other modal
            // here.
            OverlayMsg::OpenPassiveCalculator => {
                self.ui_state.passive_calculator_open = true;
                Task::none()
            }
            OverlayMsg::ClosePassiveCalculator => {
                self.ui_state.passive_calculator_open = false;
                Task::none()
            }
            OverlayMsg::DismissErrorNotice => {
                // Inlined rather than a handler in `menu/export`, which
                // is where it used to live: the card is not export-only
                // (#532), so neither is clearing it.
                self.decline_origin_trust();
                self.held_drafts_card_dismissed();
                self.document_view.close_error_notice();
                Task::none()
            }
            OverlayMsg::DiskConflictOverwriteChosen => self.handle_disk_conflict_overwrite(),
            OverlayMsg::DiskConflictReloadChosen => self.handle_disk_conflict_reload(),
            OverlayMsg::DiskConflictSaveAsChosen => self.handle_disk_conflict_save_as(),
            OverlayMsg::UnboundSaveAsChosen => self.handle_unbound_save_as(),
            OverlayMsg::TimingDraftKeepOpenChosen => self.held_drafts_kept_open(),
            OverlayMsg::TimingDraftDiscardChosen => self.held_drafts_discarded(),
            OverlayMsg::ErrorNoticeCopyPressed => match &self.document_view.error_notice {
                Some(notice) => crate::io_ports::copy_text(notice.copy_text(&self.ui_state.i18n)),
                None => Task::none(),
            },
            OverlayMsg::DismissFirstRunTour => self.dismiss_first_run_tour(),
            OverlayMsg::ModalDragStart { modal, x, y } => self.handle_modal_drag_start(modal, x, y),
            OverlayMsg::ModalDragEnd => self.handle_modal_drag_end(),
            OverlayMsg::FocusAt {
                world_x,
                world_y,
                select,
            } => self.handle_focus_at(world_x, world_y, select),
            OverlayMsg::ToggleAutoFocus => self.handle_toggle_auto_focus(),
            OverlayMsg::GridSnapPopoverToggled(window) => {
                let open_here = self
                    .ui_state
                    .grid_snap_popover
                    .as_ref()
                    .is_some_and(|popover| popover.window == window);
                self.ui_state.grid_snap_popover =
                    (!open_here).then(|| Box::new(crate::status_bar::GridSnapPopover::new(window)));
                self.ui_state.panel_list_open = false;
                Task::none()
            }
            OverlayMsg::GridSnapPopoverDismissed => {
                self.ui_state.grid_snap_popover = None;
                Task::none()
            }
            OverlayMsg::GridSnapPreviewHovered(msg) => {
                if let Some(popover) = self.ui_state.grid_snap_popover.as_mut() {
                    popover.hover.update(msg);
                }
                Task::none()
            }
            // Help cards (#2262).
            OverlayMsg::ShortcutsFilterChanged(filter) => {
                self.ui_state.shortcut_sheet.filter = filter;
                Task::none()
            }
            OverlayMsg::ShortcutsFilterCleared => {
                self.ui_state.shortcut_sheet.filter.clear();
                Task::none()
            }
            OverlayMsg::ShortcutsScopePicked(scope) => {
                self.ui_state.shortcut_sheet.scope = scope;
                Task::none()
            }
            OverlayMsg::ShortcutsPreferencesPressed => {
                self.ui_state.keyboard_shortcuts_open = false;
                self.open_preferences_on(crate::preferences::PrefNav::Keyboard)
            }
            OverlayMsg::FirstRunTourWheelChangePressed => {
                self.open_preferences_on(crate::preferences::PrefNav::Appearance)
            }
        }
    }

    /// Project lifecycle family handler (namespaced, ADR-0001 D3).
    /// Covers the project-close / app-quit confirm modals, the Project
    /// tab and its `.snxprj` write completion, the Add-Existing / Add-New-Schematic file-picker
    /// completions, and the async git-commit completion.
    pub(crate) fn dispatch_project_message(&mut self, msg: ProjectMsg) -> Task<Message> {
        dispatch_project_message(self, msg)
    }

    /// Move Selection dialog family handler (namespaced, ADR-0001 D3).
    /// Altium numeric ΔX / ΔY move on the current selection.
    pub(crate) fn dispatch_move_selection_message(
        &mut self,
        msg: MoveSelectionMsg,
    ) -> Task<Message> {
        dispatch_move_selection_message(self, msg)
    }

    /// Right-click on a sheet canvas: end an armed placement, else open the
    /// canvas context menu owned by `window` (`None` = the main window).
    fn show_canvas_context_menu(
        &mut self,
        x: f32,
        y: f32,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        show_canvas_context_menu(self, x, y, window)
    }

    /// Context-menu subsystem handler (canvas / project-tree / tab menus +
    /// submenu hover state machine), namespaced (ADR-0001 D3).
    pub(crate) fn dispatch_context_menu_message(&mut self, msg: ContextMenuMsg) -> Task<Message> {
        dispatch_context_menu_message(self, msg)
    }

    /// Annotate dialog family handler (namespaced, ADR-0001 D3).
    pub(crate) fn dispatch_annotate_message(&mut self, msg: AnnotateMsg) -> Task<Message> {
        dispatch_annotate_message(self, msg)
    }

    /// ERC dialog family handler (namespaced, ADR-0001 D3).
    pub(crate) fn dispatch_erc_message(&mut self, msg: ErcMsg) -> Task<Message> {
        dispatch_erc_message(self, msg)
    }

    /// Cycle one pin-matrix cell of the project's stored rules, or of the
    /// machine's rules when the project stores none.
    pub(crate) fn handle_pin_matrix_cell_cycled(&mut self, row: u8, col: u8) -> Task<Message> {
        handle_pin_matrix_cell_cycled(self, row, col)
    }

    /// Preferences modal family handler (namespaced, ADR-0001 D3).
    pub(crate) fn dispatch_preferences_message(&mut self, msg: PreferencesMsg) -> Task<Message> {
        dispatch_preferences_message(self, msg)
    }

    /// Enable Version Control modal family handler (namespaced, ADR-0001 D3).
    pub(crate) fn dispatch_enable_version_control_message(
        &mut self,
        msg: EnableVersionControlMsg,
    ) -> Task<Message> {
        dispatch_enable_version_control_message(self, msg)
    }

    /// Rename modal family handler (namespaced, ADR-0001 D3).
    pub(crate) fn dispatch_rename_message(&mut self, msg: RenameMsg) -> Task<Message> {
        dispatch_rename_message(self, msg)
    }

    /// Remove-from-project modal family handler (namespaced, ADR-0001 D3).
    pub(crate) fn dispatch_remove_message(&mut self, msg: RemoveMsg) -> Task<Message> {
        dispatch_remove_message(self, msg)
    }

    /// The Remove or Close Project confirm when its card is in front of the
    /// main window: the overlay Esc would answer (#2262).
    pub(crate) fn confirm_in_front(&self) -> Option<crate::app::state::ModalId> {
        confirm_in_front(self)
    }

    /// What Enter does in `modal`'s card: Close Project saves all. `None`:
    /// Enter does nothing there, as in Remove, where only a click confirms.
    pub(crate) fn confirm_enter_message(
        &self,
        modal: crate::app::state::ModalId,
    ) -> Option<Message> {
        confirm_enter_message(self, modal)
    }

    /// Recompute the submenu close timer from the current hover zone
    /// booleans. If either the launcher row or the submenu panel is
    /// hovered the close timer is cancelled; once *both* are clear and
    /// a submenu is actually open, we arm the 150 ms delay. Called
    /// after every hover-zone change so the close timer state never
    /// contradicts the live hover flags.
    fn refresh_submenu_hover_state(&mut self) {
        refresh_submenu_hover_state(self)
    }
}

fn dispatch_project_message(app: &mut Signex, msg: ProjectMsg) -> Task<Message> {
    match msg {
        ProjectMsg::Setup(msg) => app.dispatch_new_project_message(msg),
        ProjectMsg::DocumentSetup(msg) => app.dispatch_document_setup_message(msg),
        ProjectMsg::SaveAs(msg) => app.dispatch_save_project_as_message(msg),
        ProjectMsg::SetupProfilesWritten { note, undo, result } => {
            app.setup_profiles_written(note, *undo, result);
            Task::none()
        }
        ProjectMsg::StartScreen(msg) => app.dispatch_start_screen_message(msg),
        ProjectMsg::Thumbnail(msg) => app.dispatch_project_thumbnail_message(msg),
        ProjectMsg::SheetNumbering(msg) => app.dispatch_sheet_numbering_message(msg),
        ProjectMsg::CloseConfirm(choice) => app.handle_project_close_choice(choice),
        ProjectMsg::AssignFootprints(msg) => app.dispatch_assign_footprints_message(msg),
        ProjectMsg::CompiledDesign(msg) => app.dispatch_compiled_design_message(msg),
        ProjectMsg::BlockDiagramSync(msg) => app.dispatch_block_diagram_sync_message(msg),
        ProjectMsg::VariantPartEdit(msg) => app.dispatch_variant_part_edit_message(msg),
        ProjectMsg::SheetTemplates(msg) => app.dispatch_sheet_templates_message(msg),
        ProjectMsg::CloseRefsResolved { project_id, result } => {
            app.handle_close_refs_resolved(project_id, result)
        }
        ProjectMsg::UnreviewedWorkAnswered(answers) => app.handle_unreviewed_work_answered(answers),
        ProjectMsg::CloseAnywayAnswered(answers) => app.handle_close_anyway_answered(answers),
        ProjectMsg::CaseProbed {
            project_id,
            outcome,
        } => app.handle_case_probed(project_id, outcome),
        ProjectMsg::RootBound { project_id, result } => app.handle_root_bound(project_id, result),
        ProjectMsg::LooseFolderBound { folder, result } => {
            app.handle_loose_folder_bound(folder, result)
        }
        ProjectMsg::RootReleased {
            root,
            epoch,
            result,
        } => app.handle_root_released(&root, epoch, result),
        ProjectMsg::DocumentHeadersRead {
            project_id,
            reads,
            refused,
        } => {
            app.note_refused_header_reads(refused);
            app.handle_document_headers_read(project_id, reads)
        }
        ProjectMsg::FsFactsProbed(generation, facts) => {
            app.handle_project_fs_probed(generation, facts)
        }
        ProjectMsg::NavigatorAssembled(generation, assembly) => {
            app.handle_navigator_assembled(generation, assembly)
        }
        ProjectMsg::DescendRequested {
            window,
            from,
            symbol,
            path,
            placement,
        } => {
            let task = app.descend_requested(window, &from, symbol, path, placement);
            Task::batch([task, app.finish_update()])
        }
        ProjectMsg::PrimitiveOpenRequested(path) => {
            let task = app.handle_open_primitive(path);
            Task::batch([task, app.finish_update()])
        }
        ProjectMsg::SheetOpenRequested { path, open } => {
            let task = app.open_sheet(path, *open);
            Task::batch([task, app.finish_update()])
        }
        ProjectMsg::WindowHierarchyAssembled(root, generation, assembly) => {
            app.handle_window_hierarchy_assembled(&root, generation, assembly)
        }
        ProjectMsg::AppQuitConfirm(choice) => app.handle_app_quit_choice(choice),
        ProjectMsg::Tab(msg) => app.dispatch_project_tab_message(msg),
        ProjectMsg::Rules(msg) => app.dispatch_rules_tab_message(msg),
        ProjectMsg::Notebook(msg) => app.dispatch_notebook_message(msg),
        ProjectMsg::Git(msg) => app.dispatch_project_git_message(msg),
        ProjectMsg::MissingFont(msg) => app.dispatch_missing_font_message(msg),
        ProjectMsg::InstalledFontPicker(msg) => app.dispatch_installed_font_picker(msg),
        ProjectMsg::AddExistingFilePicked { project_id, paths } => {
            app.handle_add_existing_file_picked(project_id, paths)
        }
        ProjectMsg::AddExistingFilesCopied {
            project_id,
            project_dir,
            results,
        } => app.handle_add_existing_files_copied(project_id, &project_dir, results),
        ProjectMsg::AddNewSchematicWritten {
            project_id,
            path,
            result,
            designators,
        } => {
            app.handle_add_new_schematic_written(project_id, path, result, designators);
            Task::none()
        }
        ProjectMsg::CreateChildSheetPathChanged(text) => {
            app.handle_create_child_sheet_path_changed(text)
        }
        ProjectMsg::CreateChildSheetBrowse => app.handle_create_child_sheet_browse(),
        ProjectMsg::CreateChildSheetBrowsed(picked) => {
            app.handle_create_child_sheet_browsed(picked)
        }
        ProjectMsg::CreateChildSheetAnswered { create } => {
            app.handle_create_child_sheet_answered(create)
        }
        ProjectMsg::CreateChildSheetOpenExisting => app.handle_create_child_sheet_open_existing(),
        ProjectMsg::ChildSheetCreated {
            project_id,
            parent,
            symbol,
            path,
            result,
        } => app.handle_child_sheet_created(project_id, &parent, symbol, path, result),
        ProjectMsg::AddNewSchematicPicked {
            project_id,
            path,
            choice,
        } => crate::app::handlers::dock::project_navigation::add_schematic(
            app, project_id, path, choice,
        ),
        ProjectMsg::GitCommitDone {
            project_root,
            rel_path,
            result,
        } => app.handle_project_git_commit_done(project_root, rel_path, result),
        ProjectMsg::CommitWait(wait) => app.handle_commit_wait(wait),
        ProjectMsg::ProjectFolderRenamed { job, result } => {
            app.handle_project_folder_renamed(&job, result)
        }
        ProjectMsg::SheetFilesListed { ticket, result } => {
            app.handle_sheet_files_listed(ticket, result)
        }
        ProjectMsg::ProjectFileRenamed { job, result } => {
            app.handle_project_file_renamed(&job, result)
        }
    }
}

fn dispatch_move_selection_message(app: &mut Signex, msg: MoveSelectionMsg) -> Task<Message> {
    match msg {
        MoveSelectionMsg::Open => app.handle_open_move_selection_dialog(),
        MoveSelectionMsg::Close => Task::batch([
            app.handle_close_move_selection_dialog(),
            app.close_detached_modal(super::state::ModalId::MoveSelection),
        ]),
        MoveSelectionMsg::DxChanged(s) => {
            app.ui_state.move_selection.dx = s;
            Task::none()
        }
        MoveSelectionMsg::DyChanged(s) => {
            app.ui_state.move_selection.dy = s;
            Task::none()
        }
        MoveSelectionMsg::Apply => app.handle_move_selection_apply(),
    }
}

fn show_canvas_context_menu(
    app: &mut Signex,
    x: f32,
    y: f32,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    // Right-click during placement ends it (armed tool, ghost, pending
    // power/port, paused preview, net-colour pen) instead of opening the
    // menu; on a board, a footprint Move (#2240). A Move left on a board
    // this window no longer shows is forgotten, so it cannot swallow this.
    app.drop_stale_pcb_carry();
    if app.has_own_pcb_carry() {
        app.end_pcb_carry();
        return Task::none();
    }
    // A board placement tool closes a Solid Region, or ends its shape and
    // then itself (#2373).
    if app.close_board_region() || app.step_back_board_tool() {
        return Task::none();
    }
    if app.is_pause_of_another(window) {
        return Task::none();
    }
    // A sheet drawing in progress goes first; the tool goes with the
    // next right-click, as on a board (Caner, 2026-12-11, #3849).
    if app.drop_schematic_gesture() {
        return Task::none();
    }
    let canvas = app.interaction_state.active_canvas();
    let placement_active = app.interaction_state.current_tool != Tool::Select
        || canvas.ghost_label.is_some()
        || canvas.ghost_symbol.is_some()
        || canvas.ghost_text.is_some()
        || canvas.placement_paused
        || app.interaction_state.placement.is_some()
        || app.interaction_state.pending_power.is_some()
        || app.interaction_state.pending_port.is_some()
        || app.ui_state.pending_net_color.is_some()
        || app.ui_state.reorder_picker.is_some()
        || app.ui_state.move_pick.is_some()
        || app.ui_state.lasso_polygon.is_some();
    if placement_active {
        app.clear_transient_schematic_tool_state();
        app.interaction_state.current_tool = Tool::Select;
        // Drop any app-level armed mode too.
        app.ui_state.pending_net_color = None;
        app.interaction_state.active_canvas_mut().pending_net_color = None;
        app.ui_state.reorder_picker = None;
        app.ui_state.move_pick = None;
        app.ui_state.command_replay.drop_pending_move();
        app.interaction_state
            .active_canvas_mut()
            .clear_overlay_cache();
        return Task::none();
    }
    // A dropdown another window opened is closed, not left invisible and
    // blocking this window's menu.
    if app.interaction_state.active_bar_menu.is_some()
        && app.interaction_state.active_bar_menu_window != window
    {
        app.interaction_state.active_bar_menu = None;
        app.interaction_state.active_bar_menu_window = None;
    }
    if app.interaction_state.active_bar_menu.is_none() {
        let world = app.cursor_world_now();
        app.close_all_context_menus();
        app.interaction_state.context_menu = Some(ContextMenuState {
            x,
            y,
            world,
            hit_object: app.sheet_object_at(world),
            window,
        });
    }
    app.read_reuse_blocks_in_view()
}

fn dispatch_context_menu_message(app: &mut Signex, msg: ContextMenuMsg) -> Task<Message> {
    match msg {
        ContextMenuMsg::ScopedToWindow(window, inner) => match *inner {
            // Hover state is global, not per document: no re-entry.
            hover @ (ContextMenuMsg::SubmenuHover(_)
            | ContextMenuMsg::SubmenuLeave
            | ContextMenuMsg::SubmenuEnterPanel
            | ContextMenuMsg::SubmenuLeavePanel) => app.dispatch_context_menu_message(hover),
            ContextMenuMsg::Show(x, y) => app.run_in_window_document(window, |app| {
                app.show_canvas_context_menu(x, y, app.overlay_owner(window))
            }),
            // A canvas menu's command row is gated and run against the
            // window the menu opened in, which the dispatch enters
            // itself (#2267).
            pick @ ContextMenuMsg::Action(ContextAction::Command { .. })
                if app.interaction_state.context_menu.is_some() =>
            {
                app.dispatch_context_menu_message(pick)
            }
            // Expanding or rebuilding the tree edits the window's own
            // tree; opening a tab, a dialog or a file is queued to the
            // main window like Edit Symbol (#2037).
            ContextMenuMsg::ProjectTreeAction(action) if !action.changes_only_the_shown_tree() => {
                app.handle_project_tree_action(action)
            }
            // The Variant Manager is a tab of the main window.
            pick @ ContextMenuMsg::Action(
                ContextAction::ShowInVariantManager(_) | ContextAction::NewVariant(_),
            ) => app.dispatch_context_menu_message(pick),
            other => {
                app.run_in_window_document(window, |app| app.dispatch_context_menu_message(other))
            }
        },
        ContextMenuMsg::Show(x, y) => app.show_canvas_context_menu(x, y, None),
        ContextMenuMsg::Close => {
            app.interaction_state.context_menu = None;
            app.interaction_state.context_submenu = None;
            app.interaction_state.pending_submenu = None;
            app.interaction_state.submenu_launcher_hovered = None;
            app.interaction_state.submenu_panel_hovered = false;
            app.interaction_state.submenu_unhovered_since = None;
            Task::none()
        }
        ContextMenuMsg::ShowProjectTree(key) => {
            // Close any canvas context menu so the two menus never
            // overlap, then anchor the new menu to `last_mouse_pos`
            // (iced 0.14 mouse_area does not forward cursor coords
            // with on_right_press, so we use the last tracked pos
            // from the global mouse-move subscription). Also clear
            // any submenu state from a *previous* right-click —
            // otherwise opening the project root, hovering "Add
            // New to Project ›", dismissing the menu, then right-
            // clicking a leaf row would still render the stale
            // submenu next to the new (leaf) menu.
            app.close_all_context_menus();
            let (x, y) = app.interaction_state.last_mouse_pos;
            app.interaction_state.project_tree_context_menu =
                Some(crate::app::ProjectTreeContextMenuState {
                    x,
                    y,
                    key,
                    add_new_only: false,
                    window: app.interaction_state.acting_window,
                });
            Task::none()
        }
        ContextMenuMsg::CloseProjectTree => {
            app.interaction_state.project_tree_context_menu = None;
            app.interaction_state.context_submenu = None;
            app.interaction_state.pending_submenu = None;
            app.interaction_state.submenu_launcher_hovered = None;
            app.interaction_state.submenu_panel_hovered = false;
            app.interaction_state.submenu_unhovered_since = None;
            Task::none()
        }
        ContextMenuMsg::ProjectTreeAction(action) => app.handle_project_tree_action(action),
        ContextMenuMsg::ShowTab(idx) => {
            // Mutually exclusive with the canvas + project-tree
            // menus — close them and any submenu state from a
            // previous right-click before anchoring the tab menu
            // at `last_mouse_pos`.
            app.close_all_context_menus();
            let (x, y) = app.interaction_state.last_mouse_pos;
            app.interaction_state.tab_context_menu =
                Some(crate::app::TabContextMenuState { x, y, tab_idx: idx });
            Task::none()
        }
        ContextMenuMsg::CloseTab => {
            app.interaction_state.tab_context_menu = None;
            app.interaction_state.context_submenu = None;
            app.interaction_state.pending_submenu = None;
            app.interaction_state.submenu_launcher_hovered = None;
            app.interaction_state.submenu_panel_hovered = false;
            app.interaction_state.submenu_unhovered_since = None;
            // The tab strip's "+N" menu shares the tab menu's Esc rung.
            app.ui_state.tab_overflow_menu_open = false;
            Task::none()
        }
        ContextMenuMsg::TabAction(action) => app.handle_tab_context_action(action),
        ContextMenuMsg::SubmenuOpen(kind) => {
            // Click-to-open. Toggles off if the same kind is fired
            // again so the header row works as a collapse handle.
            if app.interaction_state.context_submenu == Some(kind) {
                app.interaction_state.context_submenu = None;
            } else {
                app.interaction_state.context_submenu = Some(kind);
            }
            app.interaction_state.pending_submenu = None;
            app.interaction_state.submenu_unhovered_since = None;
            Task::none()
        }
        ContextMenuMsg::SubmenuHover(kind) => {
            // Cursor entered a launcher row — arm the hover-open
            // timer and mark the launcher zone as hovered. The
            // close timer (if any) gets cancelled by the zone
            // refresh below.
            app.interaction_state.pending_submenu = Some((kind, std::time::Instant::now()));
            app.interaction_state.submenu_launcher_hovered = Some(kind);
            app.refresh_submenu_hover_state();
            Task::none()
        }
        ContextMenuMsg::SubmenuLeave => {
            // Cursor left a launcher row. Cancel the pending open
            // only if we're leaving the same launcher that armed
            // it (avoids a stale launcher cancelling a fresh open).
            app.interaction_state.submenu_launcher_hovered = None;
            app.interaction_state.pending_submenu = None;
            app.refresh_submenu_hover_state();
            Task::none()
        }
        ContextMenuMsg::SubmenuEnterPanel => {
            app.interaction_state.submenu_panel_hovered = true;
            app.refresh_submenu_hover_state();
            Task::none()
        }
        ContextMenuMsg::SubmenuLeavePanel => {
            app.interaction_state.submenu_panel_hovered = false;
            app.refresh_submenu_hover_state();
            Task::none()
        }
        ContextMenuMsg::SubmenuTickHover => {
            if let Some((kind, started)) = app.interaction_state.pending_submenu
                && started.elapsed() >= std::time::Duration::from_millis(200)
            {
                app.interaction_state.context_submenu = Some(kind);
                app.interaction_state.pending_submenu = None;
                app.interaction_state.submenu_unhovered_since = None;
            }
            if let Some(since) = app.interaction_state.submenu_unhovered_since
                && since.elapsed() >= std::time::Duration::from_millis(150)
            {
                app.interaction_state.context_submenu = None;
                app.interaction_state.submenu_unhovered_since = None;
            }
            Task::none()
        }
        ContextMenuMsg::Action(action) => {
            let menu = app.interaction_state.context_menu.take();
            let opened_at = menu.as_ref().and_then(|menu| menu.world);
            let anchor = menu.as_ref().map_or((0.0, 0.0), |menu| (menu.x, menu.y));
            // The window the canvas menu opened in; `None` is the main one.
            let menu_window = menu.and_then(|menu| menu.window);
            // The project tree's menu closes with the canvas one: a row of
            // either runs a command, and neither may outlive the pick.
            app.interaction_state.project_tree_context_menu = None;
            app.interaction_state.context_submenu = None;
            app.interaction_state.pending_submenu = None;
            app.interaction_state.submenu_launcher_hovered = None;
            app.interaction_state.submenu_panel_hovered = false;
            app.interaction_state.submenu_unhovered_since = None;
            match action {
                ContextAction::Command { id, project } => {
                    let args = crate::app::command::CommandArgs::in_context(
                        crate::app::command::InvocationContext {
                            origin: opened_at,
                            project,
                            from_view: false,
                        },
                    );
                    // Gated and run in the menu's window, as a key or the
                    // undocked menu bar's `UiMsg::MenuInWindow` is.
                    app.dispatch_command(&id, args, menu_window)
                }
                ContextAction::OpenChildSheet => {
                    app.open_selected_child_sheet().unwrap_or_else(Task::none)
                }
                ContextAction::DeviceSheet(msg) => app.dispatch_device_sheet(msg),
                ContextAction::CreateChildSheet => match app.selected_child_sheet() {
                    Some((symbol, _)) => app.create_child_sheet_from_symbol(symbol),
                    None => Task::none(),
                },
                ContextAction::SyncSheetPins => {
                    app.sync_selected_sheet_pins();
                    // This dispatcher does not run `finish_update`; publish
                    // the outcome message to the Messages panel now.
                    app.sync_diagnostics_panel_ctx();
                    Task::none()
                }
                ContextAction::ActiveBar(active_bar_action) => {
                    app.handle_active_bar_action(active_bar_action)
                }
                ContextAction::ReuseBlock(event) => app.handle_reuse_block(event),
                ContextAction::ShowInVariantManager(project_id) => {
                    app.open_variant_manager_of(project_id, false)
                }
                ContextAction::NewVariant(project_id) => {
                    app.open_variant_manager_of(project_id, true)
                }
                ContextAction::VariantFit { parts, fitted } => {
                    app.pick_channel_fit(parts, Some(fitted));
                    Task::none()
                }
                ContextAction::VariantPartEdit(kind) => {
                    app.open_variant_part_edit(kind, anchor, menu_window)
                }
                ContextAction::SelectedPartFit { fitted } => {
                    app.fit_selected_part(fitted, menu_window)
                }
                ContextAction::ToggleSelectedPartsFit => app.toggle_selected_parts_fit(menu_window),
            }
        }
    }
}

fn dispatch_annotate_message(app: &mut Signex, msg: AnnotateMsg) -> Task<Message> {
    match msg {
        AnnotateMsg::Run(_) | AnnotateMsg::SetAllLocked(_) if app.annotate_preview_is_loading() => {
            // The dialog's rows are being reloaded; acting now would use
            // a lock set built from a list that is out of date. The
            // buttons are disabled meanwhile.
            Task::none()
        }
        AnnotateMsg::ReprefixPressed if app.annotate_preview_is_loading() => Task::none(),
        AnnotateMsg::ReprefixPressed => {
            let task = app.handle_reprefix_pressed();
            // Its refusals are Messages lines, on screen in this frame.
            app.sync_diagnostics_panel_ctx();
            task
        }
        AnnotateMsg::ReprefixRowsResolved { generation, result } => {
            let task = app.handle_reprefix_rows_resolved(generation, &result);
            app.sync_diagnostics_panel_ctx();
            task
        }
        AnnotateMsg::ReprefixSheetsRead { generation, result } => {
            let task = app.handle_reprefix_sheets_read(generation, &result);
            app.sync_diagnostics_panel_ctx();
            task
        }
        AnnotateMsg::ReprefixConfirmed => {
            let task = app.handle_reprefix_confirmed();
            app.sync_diagnostics_panel_ctx();
            task
        }
        AnnotateMsg::ReprefixCancelled => {
            let task = app.handle_reprefix_cancelled();
            app.sync_diagnostics_panel_ctx();
            task
        }
        // The preview reloads when the run ends.
        AnnotateMsg::Run(mode) => app.handle_annotate(mode),
        AnnotateMsg::PassSheetsRead { generation, result } => {
            let task = app.handle_annotate_sheets_read(generation, &result);
            app.sync_diagnostics_panel_ctx();
            task
        }
        AnnotateMsg::OpenDialog => {
            // A fresh session always re-reads the project from disk.
            app.invalidate_annotate_preview();
            let task = app.handle_open_annotate_dialog();
            Task::batch([task, app.refresh_annotate_preview()])
        }
        AnnotateMsg::PreviewLoaded { generation, result } => {
            app.handle_annotate_preview_loaded(generation, &result);
            Task::none()
        }
        AnnotateMsg::CloseDialog => app.handle_close_annotate_dialog(),
        AnnotateMsg::OrderChanged(order) => app.handle_annotate_order_changed(order),
        // The menu's Reset Schematic Designators is Reset & Renumber.
        AnnotateMsg::OpenResetConfirm => {
            app.handle_annotate_reset_pressed(signex_engine::AnnotateMode::ResetAndRenumber)
        }
        AnnotateMsg::ResetPressed(mode) => app.handle_annotate_reset_pressed(mode),
        AnnotateMsg::ListViewPicked(view) => {
            app.ui_state.annotate_session.list_view = view;
            Task::none()
        }
        AnnotateMsg::ListFilterEdited(filter) => {
            app.ui_state.annotate_session.filter = filter;
            Task::none()
        }
        AnnotateMsg::SheetTickToggled(path) => {
            app.handle_annotate_sheet_tick_toggled(path);
            Task::none()
        }
        AnnotateMsg::AllSheetsTicked(on) => {
            app.handle_annotate_all_sheets_ticked(on);
            Task::none()
        }
        AnnotateMsg::FixedOptionsToggled => {
            let session = &mut app.ui_state.annotate_session;
            session.fixed_options_open = !session.fixed_options_open;
            Task::none()
        }
        AnnotateMsg::CloseResetConfirm => app.handle_close_annotate_reset_confirm(),
        AnnotateMsg::ToggleLock(uuid) => {
            if app.ui_state.annotate_locked.contains(&uuid) {
                app.ui_state.annotate_locked.remove(&uuid);
            } else {
                app.ui_state.annotate_locked.insert(uuid);
            }
            app.recompute_annotate_entries();
            Task::none()
        }
        AnnotateMsg::SetAllLocked(lock) => {
            if lock {
                let uuids = app.annotate_preview_uuids();
                app.ui_state.annotate_locked.extend(uuids);
            } else {
                app.ui_state.annotate_locked.clear();
            }
            app.recompute_annotate_entries();
            Task::none()
        }
        AnnotateMsg::NumberingPicked(scheme) => {
            app.handle_annotate_numbering_picked(scheme);
            // The scheme is in the preview's fingerprint: the Start
            // column and the proposed numbers reload under it.
            app.refresh_annotate_preview()
        }
        AnnotateMsg::SheetPrefixEdited { path, text } => {
            app.handle_annotate_sheet_prefix_edited(path, text);
            Task::none()
        }
        AnnotateMsg::SheetPrefixSubmitted(path) => {
            app.handle_annotate_sheet_prefix_submitted(path);
            // The prefixes are in the preview's fingerprint, as the
            // scheme is: the proposed numbers reload under them.
            app.refresh_annotate_preview()
        }
    }
}

fn dispatch_erc_message(app: &mut Signex, msg: ErcMsg) -> Task<Message> {
    match msg {
        ErcMsg::Run => {
            let close_task = app.close_erc_dialog_for_run();
            let task = app.handle_run_erc();
            let finish = app.finish_update();
            Task::batch([close_task, finish, task])
        }
        ErcMsg::OpenDialog => app.handle_open_erc_dialog(),
        ErcMsg::CloseDialog => app.handle_close_erc_dialog(),
        ErcMsg::SeverityChanged(rule, sev) => app.handle_erc_severity_changed(rule, sev),
        ErcMsg::RunFinished { generation, result } => {
            app.handle_erc_run_finished(generation, &result)
        }
        ErcMsg::Live(msg) => app.dispatch_live_erc_message(msg),
        ErcMsg::StoreRulesInProject => app.handle_store_erc_rules_in_project(),
        ErcMsg::PinJunctionRepairRequested => {
            app.repair_pin_junctions();
            Task::none()
        }
        ErcMsg::ProfileSaveDialogOpened => app.handle_profile_save_dialog_opened(),
        ErcMsg::ProfileSaveNameChanged(name) => app.handle_profile_save_name_changed(name),
        ErcMsg::ProfileSaveVersionChanged(version) => {
            app.handle_profile_save_version_changed(version)
        }
        ErcMsg::ProfileSaveSubmitted => app.handle_profile_save_submitted(),
        ErcMsg::ProfileSaveOverwriteConfirmed => app.handle_profile_save_overwrite_confirmed(),
        ErcMsg::ProfileSaveCancelled => app.handle_profile_save_cancelled(),
        ErcMsg::UserDefaultLoaded(result) => app.handle_user_default_loaded(&result),
        ErcMsg::ProfileWriteFinished(result) => app.handle_profile_write_finished(&result),
        ErcMsg::ProfileWritesFlushed(result) => app.handle_profile_writes_flushed(&result),
        ErcMsg::ProfileWritesWaitedAtQuit(run) => {
            crate::app::handlers::erc::profile_quit_wait::handle_waited(app, &run)
        }
        ErcMsg::ProfileWritesRanAtQuit(run) => {
            crate::app::handlers::erc::profile_quit_wait::handle_ran_late(app, &run)
        }
        ErcMsg::ProfileSaved { project, result } => app.handle_profile_saved(project, &result),
        ErcMsg::ProfileUpdateRequested => app.handle_profile_update_requested(),
        ErcMsg::ProfileLoadedForUpdate { project, result } => {
            app.handle_profile_loaded_for_update(project, &result)
        }
        ErcMsg::ProfileUpdateConfirmed => app.handle_profile_update_confirmed(),
        ErcMsg::ProfileUpdateCancelled => app.handle_profile_update_cancelled(),
        ErcMsg::ProfileDriftChecked { project, result } => {
            app.handle_profile_drift_checked(project, &result)
        }
        ErcMsg::DefaultProfileMigrated(result) => app.handle_default_profile_migrated(&result),
        ErcMsg::RulesUndone => {
            let changed = app.undo_project_rules();
            app.rerun_erc_after_rules_edit(changed)
        }
        ErcMsg::RulesRedone => {
            let changed = app.redo_project_rules();
            app.rerun_erc_after_rules_edit(changed)
        }
        ErcMsg::PinMatrixCellCycled { row, col } => app.handle_pin_matrix_cell_cycled(row, col),
        ErcMsg::RulesChangedOnlyToggled(on) => {
            app.ui_state.erc_rule_list.changed_only = on;
            Task::none()
        }
        ErcMsg::RuleFilterChanged(query) => {
            app.ui_state.erc_rule_list.query = query;
            Task::none()
        }
        ErcMsg::ProfileMenuToggled => app.handle_erc_profile_menu_toggled(),
        ErcMsg::ProfileMenuRowChosen(action) => {
            app.ui_state.erc_profile_menu_open = false;
            app.dispatch_erc_message(action.message())
        }
        ErcMsg::Layout(msg) => app.handle_layout_rules_message(msg),
    }
}

fn handle_pin_matrix_cell_cycled(app: &mut Signex, row: u8, col: u8) -> Task<Message> {
    if app
        .edit_project_erc_rules(|rules| signex_erc::project_rules::cycle_pin_cell(rules, row, col))
    {
        return Task::none();
    }
    app.cycle_machine_pin_cell(row, col)
}

fn dispatch_preferences_message(app: &mut Signex, msg: PreferencesMsg) -> Task<Message> {
    let task = match msg {
        PreferencesMsg::Open => app.handle_preferences_open_requested(),
        PreferencesMsg::Close => app.handle_preferences_close_requested(),
        PreferencesMsg::Nav(nav) => app.handle_preferences_navigation_requested(nav),
        PreferencesMsg::Inner(msg) => app.handle_preferences_message(msg),
        PreferencesMsg::KeymapWriteNotSavedAtQuit => app.keep_keymap_draft_at_quit(),
        PreferencesMsg::KeymapWriteSavedAtQuit => app.resume_quit_after_wait(),
        PreferencesMsg::AgentConnectionsRequested { from_agent } => {
            app.handle_agent_connections_requested(from_agent)
        }
        PreferencesMsg::AgentConnectionsAnswered(turn_on) => {
            app.handle_agent_connections_answered(turn_on)
        }
        PreferencesMsg::AgentConnectionsAskGuardEnded { guard } => {
            app.handle_agent_connections_ask_guard_ended(guard)
        }
    };
    // Preferences handlers report real failures — a refused write, a
    // recovery action that could not move the broken file aside — and
    // this dispatcher does not run `finish_update`, so without this
    // those records sit in the ring buffer until some unrelated later
    // message republishes them. A log window that shows a failure
    // several actions after it happened is worse than useless: it
    // attaches the message to the wrong action.
    app.sync_diagnostics_panel_ctx();
    // Same reason: the draft, discard and Save paths change the zoom
    // speed the PCB / symbol / footprint canvases hold a copy of.
    app.sync_zoom_step();
    // Same reason: the panels draw at the text size the dialog previews
    // (#4084).
    app.sync_text_scale_mirrors();
    // Same reason: undocked windows hold their own copy of the tokens.
    app.sync_window_panel_ctx_shared();
    task
}

fn dispatch_enable_version_control_message(
    app: &mut Signex,
    msg: EnableVersionControlMsg,
) -> Task<Message> {
    match msg {
        edit @ (EnableVersionControlMsg::ToggleLfs
        | EnableVersionControlMsg::ToggleItem(_)
        | EnableVersionControlMsg::AllTicked
        | EnableVersionControlMsg::CommitMessageChanged(_)
        | EnableVersionControlMsg::CommitEverySaveToggled
        | EnableVersionControlMsg::AuthorNameChanged(_)
        | EnableVersionControlMsg::AuthorEmailChanged(_)) => {
            app.edit_enable_version_control(edit);
            Task::none()
        }
        EnableVersionControlMsg::AuthorProbed {
            project_dir,
            has_identity,
        } => {
            app.handle_enable_version_control_author_probed(&project_dir, has_identity);
            Task::none()
        }
        EnableVersionControlMsg::Confirm => app.handle_enable_version_control_confirm(),
        EnableVersionControlMsg::ItemsScanned {
            project_dir,
            result,
        } => {
            app.handle_enable_version_control_items_scanned(&project_dir, result);
            Task::none()
        }
        EnableVersionControlMsg::Finished {
            scope,
            project_dir,
            outcome,
        } => {
            app.handle_enable_version_control_finished(scope, project_dir, outcome);
            app.refresh_start_library_vcs()
        }
        EnableVersionControlMsg::Close => {
            app.close_enable_version_control_dialog();
            Task::none()
        }
    }
}

fn dispatch_rename_message(app: &mut Signex, msg: RenameMsg) -> Task<Message> {
    match msg {
        RenameMsg::BufferChanged(s) => {
            app.handle_rename_buffer_changed(s);
            Task::none()
        }
        RenameMsg::Submit => crate::app::handlers::dock::project_navigation::submit_rename(app),
        RenameMsg::Close => {
            // A folder move in flight reports its result into this
            // dialog; closing it would hide that outcome.
            if !app.document_state.project_folder_renames.is_empty() {
                return Task::none();
            }
            app.ui_state.rename_dialog = None;
            Task::none()
        }
        RenameMsg::FileRenamed(done) => app.handle_file_renamed(*done),
        RenameMsg::LibraryRenamed(done) => app.handle_library_renamed(*done),
        RenameMsg::LibraryRenameRolledBack(done) => app.handle_library_rename_rolled_back(*done),
    }
}

fn dispatch_remove_message(app: &mut Signex, msg: RemoveMsg) -> Task<Message> {
    match msg {
        RemoveMsg::Confirm(choice) => app.handle_remove_confirm(choice),
        RemoveMsg::ExcludeDirty(choice) => app.handle_exclude_dirty_choice(choice),
        RemoveMsg::Close => {
            app.ui_state.remove_dialog = None;
            Task::none()
        }
        RemoveMsg::Deleted(done) => app.handle_path_deleted(*done),
        // Selecting a card removes nothing; the footer action does.
        RemoveMsg::ChoicePicked(choice) => {
            if let Some(dialog) = app.ui_state.remove_dialog.as_mut() {
                dialog.choice = Some(choice);
            }
            Task::none()
        }
    }
}

fn confirm_in_front(app: &Signex) -> Option<crate::app::state::ModalId> {
    use crate::app::state::ModalId;
    match app.escape_overlay_message()? {
        Message::Remove(RemoveMsg::Close) => Some(ModalId::RemoveDialog),
        Message::Project(ProjectMsg::CloseConfirm(crate::app::ProjectCloseChoice::Cancel)) => {
            Some(ModalId::ProjectCloseConfirm)
        }
        _ => None,
    }
}

fn confirm_enter_message(app: &Signex, modal: crate::app::state::ModalId) -> Option<Message> {
    use crate::app::state::ModalId;
    match modal {
        // Not while Save All is withheld: only a read-only project's
        // settings are unsaved (#2904).
        ModalId::ProjectCloseConfirm => (app.ui_state.project_close_confirm.as_ref())
            .filter(|c| app.save_all_offered(&c.dirty_paths, c.dirty_rows.len()))
            .map(|_| {
                Message::Project(ProjectMsg::CloseConfirm(
                    crate::app::ProjectCloseChoice::SaveAll,
                ))
            }),
        _ => None,
    }
}

fn refresh_submenu_hover_state(app: &mut Signex) {
    let any_hovered = app.interaction_state.submenu_launcher_hovered.is_some()
        || app.interaction_state.submenu_panel_hovered;
    if any_hovered {
        app.interaction_state.submenu_unhovered_since = None;
    } else if app.interaction_state.context_submenu.is_some()
        && app.interaction_state.submenu_unhovered_since.is_none()
    {
        app.interaction_state.submenu_unhovered_since = Some(std::time::Instant::now());
    }
}

/// Persist the first-run tour dismissal on a blocking worker, never in
/// `update` (#1469).
pub(in crate::app) fn dismiss_first_run_tour_task() -> Task<Message> {
    crate::fonts::background_pref_write("first_run_tour_dismissed", || {
        crate::fonts::write_first_run_tour_dismissed(true)
    })
}

impl Signex {
    /// Close the first-run tour card on a deliberate pointer gesture on a
    /// canvas ([`crate::canvas::CanvasEvent::is_user_gesture`]) and persist
    /// that, off the update thread. Nothing for a hover or a key's command.
    pub(super) fn dismiss_first_run_tour_on(
        &mut self,
        event: &crate::canvas::CanvasEvent,
    ) -> Task<Message> {
        dismiss_first_run_tour_on(self, event)
    }

    /// Close the first-run tour card if it is open, and persist that.
    pub(super) fn dismiss_first_run_tour(&mut self) -> Task<Message> {
        dismiss_first_run_tour(self)
    }

    /// Close every right-click menu (canvas, document tab, project tree,
    /// dock tab, Components row, Start screen row, board layer tab, the
    /// Properties part ⋯ menu of every window) and their submenu state.
    /// Each menu's open handler calls this first, so exactly one is ever
    /// open.
    pub(crate) fn close_all_context_menus(&mut self) {
        close_all_context_menus(self)
    }
}

fn dismiss_first_run_tour_on(
    app: &mut Signex,
    event: &crate::canvas::CanvasEvent,
) -> Task<Message> {
    if event.is_user_gesture() {
        app.dismiss_first_run_tour()
    } else {
        Task::none()
    }
}

fn dismiss_first_run_tour(app: &mut Signex) -> Task<Message> {
    if !app.ui_state.first_run_tour_open {
        return Task::none();
    }
    app.ui_state.first_run_tour_open = false;
    dismiss_first_run_tour_task()
}

fn close_all_context_menus(app: &mut Signex) {
    let document = &mut app.document_view;
    let panels =
        std::iter::once(&mut document.panel_ctx).chain(document.window_panel_ctx.values_mut());
    for ctx in panels {
        ctx.part_panel.menu_for = None;
    }
    let interaction = &mut app.interaction_state;
    interaction.context_menu = None;
    interaction.tab_context_menu = None;
    interaction.start_row_menu = None;
    interaction.pcb_layer_tab_menu = None;
    interaction.pcb_layer_set_menu = None;
    interaction.project_tree_context_menu = None;
    interaction.context_submenu = None;
    interaction.pending_submenu = None;
    interaction.submenu_launcher_hovered = None;
    interaction.submenu_panel_hovered = false;
    interaction.submenu_unhovered_since = None;
    app.document_view.dock.tab_menu = None;
    app.library.components_panel.row_menu = None;
    app.ui_state.schematic_layout.row_menu = None;
    app.ui_state.tab_overflow_menu_open = false;
}

#[cfg(test)]
#[path = "context_menu_window_tests.rs"]
mod context_menu_window_tests;
