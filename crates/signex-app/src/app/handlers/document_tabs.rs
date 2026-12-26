use iced::Task;

use super::super::*;

impl Signex {
    pub(crate) fn handle_document_tab_message(
        &mut self,
        window_id: iced::window::Id,
        msg: TabMessage,
    ) -> Task<Message> {
        handle_document_tab_message(self, window_id, msg)
    }

    /// Enter in Find a tab: the first tab of the main strip that matches
    /// the field becomes active and the field empties, so the whole strip
    /// shows again with that tab in view. A blank field or no match changes
    /// nothing.
    fn activate_first_found_tab(&mut self) -> Task<Message> {
        activate_first_found_tab(self)
    }

    /// Activate the next (or previous) schematic tab, wrapping at the ends
    /// and stepping over non-schematic tabs. A no-op unless a schematic tab
    /// is active, and when it is the only one.
    pub(crate) fn step_schematic_sheet(&mut self, forward: bool) -> Task<Message> {
        step_schematic_sheet(self, forward)
    }

    /// Activate the next / previous document tab of any kind, wrapping.
    pub(crate) fn step_document_tab(&mut self, forward: bool) -> Task<Message> {
        step_document_tab(self, forward)
    }

    /// Close a tab and discard its in-flight draft. Callers that already
    /// resolved unsaved work (Close Project / Remove / Discard All) rely on
    /// this dropping the draft.
    pub(crate) fn close_tab_now(&mut self, idx: usize) -> Task<Message> {
        close_tab_now(self, idx)
    }

    /// Close a tab the user asked to close, keeping a dirty symbol,
    /// footprint or Component Preview draft alive in the background like a
    /// dirty schematic engine (#110). Reopening the tab restores the draft;
    /// Save All / Close Library still see it, so nothing is lost silently.
    pub(crate) fn close_tab_parking_dirty(&mut self, idx: usize) -> Task<Message> {
        close_tab_parking_dirty(self, idx)
    }

    /// [`Self::close_tab_parking_dirty`] for a tab that is not the active one,
    /// from a caller that is not the person (an agent, #1924): the active
    /// tab's session (move pick and float, inline text edit, shape anchor,
    /// tool, selection) is left as it was, and the person's pending
    /// title-block draft stays pending.
    pub(crate) fn close_background_tab_parking_dirty(&mut self, idx: usize) -> Task<Message> {
        close_background_tab_parking_dirty(self, idx)
    }

    fn close_tab(&mut self, idx: usize, park_dirty: bool, keep_session: bool) -> Task<Message> {
        close_tab(self, idx, park_dirty, keep_session)
    }

    pub(crate) fn handle_tab_context_action(
        &mut self,
        action: crate::app::TabContextAction,
    ) -> Task<Message> {
        handle_tab_context_action(self, action)
    }

    /// Whether the document at `path` lives in its own undocked window, and
    /// so is not on the main window's tab strip.
    pub(crate) fn tab_is_undocked(&self, path: &std::path::Path) -> bool {
        tab_is_undocked(self, path)
    }

    /// The indices, in strip order, of the tabs the main window's strip
    /// holds: every tab but an undocked one, a document page tab staying
    /// while its owner is undocked. The one rule for the strip's Find a tab
    /// field and its "+N" menu.
    pub(crate) fn main_strip_tab_indices(&self) -> Vec<usize> {
        main_strip_tab_indices(self)
    }

    /// The indices, ascending, of the tabs after `idx` that the main tab
    /// strip shows. An undocked tab has its own window and is never closed
    /// from the strip's menu; nor does the menu of an undocked tab's own
    /// one-tab strip reach the main window, so it gets an empty list.
    pub(crate) fn strip_tabs_right_of(&self, idx: usize) -> Vec<usize> {
        strip_tabs_right_of(self, idx)
    }

    /// The text Copy Path puts on the clipboard for tab `idx`: its file path
    /// as displayed, or `None` for a tab with no file behind it.
    pub(crate) fn tab_copy_path_text(&self, idx: usize) -> Option<String> {
        tab_copy_path_text(self, idx)
    }

    /// The tree key of the Projects panel row whose file is `path`, or `None`
    /// when no open project lists it. Rows resolve to files the way opening
    /// them does (`tree_path_to_file_path`), and compare under the case rule
    /// of the project's volume, as saving does.
    pub(crate) fn project_tree_key_of_file(
        &self,
        path: &std::path::Path,
    ) -> Option<signex_widgets::tree_view::TreeKey> {
        project_tree_key_of_file(self, path)
    }

    /// Reveal in Projects: show the Projects panel, open the folders above
    /// the tab's file row and select the row with the tree's own Select.
    fn reveal_tab_in_projects(&mut self, idx: usize) -> Task<Message> {
        reveal_tab_in_projects(self, idx)
    }
}

fn handle_document_tab_message(
    app: &mut Signex,
    window_id: iced::window::Id,
    msg: TabMessage,
) -> Task<Message> {
    let is_main = app.ui_state.main_window_id == Some(window_id);
    match msg {
        TabMessage::Select(idx) => {
            // If a drag is in flight from a different tab in the
            // same bar, treat release-on-idx as a drop/reorder
            // instead of a tab switch: dragging a tab onto another
            // moves it there. This mirrors the dock-region reorder
            // below in `dock::mod.rs`. Reordering is only meaningful
            // on the main tab bar — undocked windows show a single
            // tab, so a drag ending on their own tab is a no-op.
            if is_main
                && let Some((from, _, _)) = app.ui_state.tab_dragging
                && from != idx
                && from < app.document_state.tabs.len()
                && idx < app.document_state.tabs.len()
            {
                let tab = app.document_state.tabs.remove(from);
                app.document_state.tabs.insert(idx, tab);
                // Preserve the active tab visually — if the
                // dragged tab was active, it follows the move;
                // otherwise adjust the index to account for the
                // shift.
                let active = app.document_state.active_tab;
                app.document_state.active_tab = if active == from {
                    idx
                } else if from < active && idx >= active {
                    active - 1
                } else if from > active && idx <= active {
                    active + 1
                } else {
                    active
                };
                // A Layer Stack tab stays after its board's, a Pin
                // table tab after its symbol's.
                let active = app.document_state.active_tab;
                let active = crate::app::layer_stack_tab::keep_pages_after_boards(
                    &mut app.document_state.tabs,
                    active,
                );
                app.document_state.active_tab =
                    crate::app::pin_table_tab::keep_pin_tables_after_symbols(
                        &mut app.document_state.tabs,
                        active,
                    );
                // A pinned Project tab stays first: no tab drops before
                // it, and a pinned tab dragged right goes back.
                app.keep_pinned_tabs_first();
                app.ui_state.tab_dragging = None;
                return Task::none();
            }
            // Tab switch only mutates the shared active_tab when the
            // main window drove the click. Undocked windows own one
            // tab and must not clobber the main bar's active index.
            if is_main
                && idx < app.document_state.tabs.len()
                && idx != app.document_state.active_tab
            {
                app.park_active_schematic_session();
                app.document_state.active_tab = idx;
                app.sync_active_tab();
                // A block diagram brought to the front is checked
                // against its sheets (#3179).
                app.ui_state.tab_dragging = None;
                return app.check_focused_block_diagram();
            }
            // Always clear the drag state on release. The
            // press-handler arms it on every mouse-down; if
            // the cursor never moved past the threshold (which
            // gates the ghost in `view`), we still need to
            // reset state so the next render doesn't paint the
            // ghost on the resting cursor.
            app.ui_state.tab_dragging = None;
            Task::none()
        }
        TabMessage::ContextMenu(idx) => {
            // Right-click on a tab — route to the overlay
            // dispatcher so the menu opens with all the standard
            // hover/dismiss plumbing (mutex with the canvas /
            // project-tree menus, hover-tick subscription armed,
            // etc.). Only the main tab bar produces these — the
            // single-tab undocked window has nothing useful to
            // offer in a context menu.
            if !is_main {
                return Task::none();
            }
            Task::done(Message::ContextMenu(ContextMenuMsg::ShowTab(idx)))
        }
        TabMessage::CloseClicked(idx) => {
            // Same path as the menu's "Close [filename]". An undocked
            // window's single tab has no strip index to close.
            if !is_main {
                return Task::none();
            }
            app.ui_state.tab_dragging = None;
            app.handle_tab_context_action(crate::app::TabContextAction::Close(idx))
        }
        TabMessage::StartDrag(idx) => {
            // Drag-to-reorder / drag-out-to-detach originates only
            // from the main tab bar. The single-tab bar inside an
            // undocked window has nothing to drag into.
            if !is_main {
                return Task::none();
            }
            // Seed the drag anchor from the live cursor: the press
            // message carries no position, so `last_mouse_pos` is the
            // only real coordinate available for the next DragMove's
            // threshold check.
            let (mx, my) = app.interaction_state.last_mouse_pos;
            app.ui_state.tab_dragging = Some((idx, mx, my));
            Task::none()
        }
        // The "+N" menu belongs to the main window's strip (mockup row 5).
        TabMessage::OverflowMenuToggled => {
            let open = is_main && !app.ui_state.tab_overflow_menu_open;
            if open {
                app.close_all_context_menus();
            }
            app.ui_state.tab_overflow_menu_open = open;
            if open {
                // The Find a tab row is the menu's last row (ruling D7).
                iced::widget::operation::focus(crate::tab_bar::find::FIND_INPUT_ID)
            } else {
                app.ui_state.tab_find.query.clear();
                Task::none()
            }
        }
        // Closing the menu drops the filter: with the field in the menu
        // and no button once every match shows, it could not be cleared.
        TabMessage::OverflowMenuDismissed => {
            app.ui_state.tab_overflow_menu_open = false;
            app.ui_state.tab_find.query.clear();
            Task::none()
        }
        // Picking a hidden tab activates it; the strip's fit always
        // shows the active tab, so it comes into view.
        TabMessage::OverflowTabPicked(idx) => {
            app.ui_state.tab_overflow_menu_open = false;
            app.ui_state.tab_find.query.clear();
            if !is_main || idx >= app.document_state.tabs.len() {
                return Task::none();
            }
            let mut check = Task::none();
            if idx != app.document_state.active_tab {
                app.park_active_schematic_session();
                app.document_state.active_tab = idx;
                app.sync_active_tab();
                // As a click on its tab: a block diagram picked here is
                // checked against its sheets (#3179).
                check = app.check_focused_block_diagram();
            }
            let reveal = crate::tab_bar::reveal_active_tab(idx, app.document_state.tabs.len());
            Task::batch([reveal, check])
        }
        // Find a tab belongs to the main window's strip (mockup row 5).
        TabMessage::FindQueryChanged(query) => {
            if is_main {
                app.ui_state.tab_find.query = query;
            }
            Task::none()
        }
        TabMessage::FindCleared => {
            if is_main {
                app.ui_state.tab_find.query.clear();
            }
            Task::none()
        }
        TabMessage::FindSubmitted => {
            if !is_main {
                return Task::none();
            }
            app.activate_first_found_tab()
        }
    }
}

fn activate_first_found_tab(app: &mut Signex) -> Task<Message> {
    let query = app.ui_state.tab_find.query.clone();
    if query.trim().is_empty() {
        return Task::none();
    }
    let tabs = &app.document_state.tabs;
    let projects = &app.document_state.projects;
    let i18n = &app.ui_state.i18n;
    let found = app
        .main_strip_tab_indices()
        .into_iter()
        .find(|&i| crate::tab_bar::find::tab_matches(&tabs[i], &query, projects, i18n));
    let Some(idx) = found else {
        return Task::none();
    };
    app.ui_state.tab_find.query.clear();
    app.ui_state.tab_overflow_menu_open = false;
    if idx != app.document_state.active_tab {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
    crate::tab_bar::reveal_active_tab(idx, app.document_state.tabs.len())
}

fn step_schematic_sheet(app: &mut Signex, forward: bool) -> Task<Message> {
    let tabs = &app.document_state.tabs;
    let sheets: Vec<usize> = tabs
        .iter()
        .enumerate()
        .filter(|(_, tab)| matches!(tab.kind, TabKind::Schematic))
        .map(|(idx, _)| idx)
        .collect();
    let active = app.document_state.active_tab;
    let Some(pos) = sheets.iter().position(|idx| *idx == active) else {
        return Task::none();
    };
    let next = if forward {
        sheets[(pos + 1) % sheets.len()]
    } else {
        sheets[(pos + sheets.len() - 1) % sheets.len()]
    };
    if next != active {
        app.park_active_schematic_session();
        app.document_state.active_tab = next;
        app.sync_active_tab();
    }
    Task::none()
}

fn step_document_tab(app: &mut Signex, forward: bool) -> Task<Message> {
    let count = app.document_state.tabs.len();
    let active = app.document_state.active_tab;
    if count < 2 || active >= count {
        return Task::none();
    }
    let next = if forward {
        (active + 1) % count
    } else {
        (active + count - 1) % count
    };
    app.park_active_schematic_session();
    app.document_state.active_tab = next;
    app.sync_active_tab();
    Task::none()
}

fn close_tab_now(app: &mut Signex, idx: usize) -> Task<Message> {
    app.close_tab(idx, false, false)
}

fn close_tab_parking_dirty(app: &mut Signex, idx: usize) -> Task<Message> {
    app.close_tab(idx, true, false)
}

fn close_background_tab_parking_dirty(app: &mut Signex, idx: usize) -> Task<Message> {
    debug_assert_ne!(idx, app.document_state.active_tab);
    app.close_tab(idx, true, true)
}

fn close_tab(app: &mut Signex, idx: usize, park_dirty: bool, keep_session: bool) -> Task<Message> {
    // A document page tab (Layer Stack, Polygon Manager, Pin table)
    // shares its owner's path but holds no document: nothing below,
    // which acts on that path, may run for it.
    if app
        .document_state
        .tabs
        .get(idx)
        .is_some_and(|tab| tab.kind.is_document_page())
    {
        app.close_document_page_tab(idx, keep_session);
        return Task::none();
    }
    // The Gerber Viewer holds no document either; its path is its
    // package's, which no engine or draft is keyed by.
    if app
        .document_state
        .tabs
        .get(idx)
        .is_some_and(|tab| tab.kind.is_gerber_viewer())
    {
        return app.close_gerber_viewer_tab(idx, keep_session);
    }
    // An Export Job's draft is keyed by its path (`app/output_job`).
    if let Some(tab) = app.document_state.tabs.get(idx)
        && tab.kind.is_output_job()
    {
        return app.close_output_job_tab(idx, park_dirty, keep_session);
    }
    // A block diagram is held by its slice, not by an engine or a draft.
    if app
        .document_state
        .tabs
        .get(idx)
        .is_some_and(|tab| tab.kind.is_block_diagram())
    {
        return app.close_block_diagram_tab(idx, keep_session);
    }
    // A notebook's text stays with its project (`app/notebook_tab`).
    if app
        .document_state
        .tabs
        .get(idx)
        .is_some_and(|tab| tab.kind.as_notebook().is_some())
    {
        return app.close_notebook_tab(idx, keep_session);
    }
    // A held design report stays with its project (#2978).
    if app
        .document_state
        .tabs
        .get(idx)
        .is_some_and(|tab| tab.kind.as_design_report().is_some())
    {
        return app.close_design_report_tab(idx, keep_session);
    }
    if let Some(tab) = app.document_state.tabs.get(idx) {
        let path = tab.path.clone();
        if park_dirty && !keep_session {
            // The user's own close: this sheet's drafts become its edit,
            // so the sheet parks dirty like any other edit. Another
            // sheet's drafts stay pending.
            app.commit_title_block_drafts_where(|sheet| sheet == path);
            // A timing source the sheet refused asks first (#3579).
            if app.ask_if_held_on(&path) {
                return Task::none();
            }
        }
        // A board in sketch mode takes its sketch before the dirty
        // check parks it; a refused bake keeps the tab open (#2234).
        if park_dirty && !app.settle_board_sketch_of(Some(path.as_path())) {
            return Task::none();
        }
    }
    if idx >= app.document_state.tabs.len() {
        tracing::warn!(
            target: "signex::tabs",
            idx,
            len = app.document_state.tabs.len(),
            "close tab: index out of range, ignored",
        );
        return Task::none();
    }
    let closing_path = app.document_state.tabs[idx].path.clone();
    // A History restore still running for this document must not land in
    // a tab reopened later, but its worker may still write the file, so
    // the claim stays (and saves stay refused) until it reports (#859).
    app.document_state
        .pending_restores
        .cancel_retaining(&closing_path);
    // Capture the tab kind before removal so the editor-state
    // cleanup below can run after the tab is dropped.
    let closing_kind = app.document_state.tabs[idx].kind.clone();

    // If the tab has an undocked window open, close that window
    // too — otherwise it'd be an orphan showing "No document open"
    // indefinitely. The window's `SecondaryWindowClosed` cleans up
    // `canvases[id]` + `ui_state.windows[id]`.
    use crate::app::state::WindowKind;
    let orphan_window_ids: Vec<iced::window::Id> = app
        .ui_state
        .windows
        .iter()
        .filter_map(|(id, kind)| match (kind, &closing_kind) {
            (WindowKind::UndockedTab { path, .. }, _) if path == &closing_path => Some(*id),
            // Component Preview windows are addressed by the DBLib
            // row tier `(library_path, table, row_id)`.
            (
                WindowKind::ComponentEditor {
                    library_path,
                    table,
                    row_id,
                },
                crate::app::TabKind::ComponentEditor(ce),
            ) if library_path == &ce.library_path && table == &ce.table && row_id == &ce.row_id => {
                Some(*id)
            }
            _ => None,
        })
        .collect();

    // Park dirty engines: when the file is dirty, keep its
    // engine entry alive so reopening the tab restores the in-memory
    // edits. Drop the engine only when the file is clean.
    app.document_state.note_documents_changed();
    if !app.document_state.is_document_dirty(&closing_path) {
        app.document_state.remove_engine(&closing_path);
    } else {
        app.document_state.mark_closed_sheet_parked(&closing_path);
    }
    if app.document_state.active_path.as_ref() == Some(&closing_path) {
        app.document_state.active_path = None;
    }
    // The part on the cursor was armed for this sheet.
    if app
        .interaction_state
        .placement
        .as_ref()
        .is_some_and(|s| s.target_sheet == closing_path)
    {
        app.cancel_placement_session();
    }
    // A Repour report owed for this board has no board to wait for. Its
    // page tabs closed above without reaching here, so this is the
    // board's own tab, and its pages go with it.
    (app.interaction_state.pcb_ratsnest).drop_owed_report(&closing_path);
    // So is a `query_unrouted_connections` waiting for its counts: it is
    // refused now, never answered later.
    let unrouted_refused = app.refuse_unrouted_queries_of(&closing_path);
    // A loose sheet's designator note is keyed by its own path; forget it
    // so reopening the sheet says it again (a project's is forgotten on
    // project close).
    if app.document_state.document_project(&closing_path).is_none() {
        app.document_state
            .instance_note_scopes
            .remove(&closing_path);
    }

    // Drop the editor state when the tab is a Component Preview,
    // unless the user asked to close a dirty one: that draft is parked
    // (it stays in `document_state.row_drafts`, where Save All / Close Library
    // find it).
    if let crate::app::TabKind::ComponentEditor(ref ce) = closing_kind {
        let address = crate::library::state::EditorAddress::new(
            ce.library_path.clone(),
            ce.table.clone(),
            ce.row_id,
        );
        let parked = park_dirty && app.row_has_unsaved_edits(&address);
        if !parked {
            app.close_row_editor(&address);
            app.library.alternate_generations.remove(&address);
        }
    }
    // Standalone primitive editor tabs — drop the per-tab editor
    // state on close, unless the user asked to close a dirty one: that
    // draft is parked with its dirty marker, so Save All can still
    // write it. A dropped draft takes its marker with it: a stale
    // mark with no editor behind it would make quit's Save All fail on
    // a file nobody can save.
    if let crate::app::TabKind::SymbolEditor(ref p) | crate::app::TabKind::FootprintEditor(ref p) =
        closing_kind
        && !(park_dirty && app.document_state.is_document_dirty(p))
    {
        app.keep_owed_cascade(p);
        app.document_state.symbol_editors.remove(p);
        if app
            .library
            .pending_symbol_delete
            .as_ref()
            .is_some_and(|d| d.path == *p)
        {
            app.library.pending_symbol_delete = None;
        }
        app.document_state.footprint_editors.remove(p);
        app.document_state.mark_document_clean(p);
    }
    if matches!(closing_kind, crate::app::TabKind::SymbolEditor(_)) {
        app.drop_pin_table_tab_of(&closing_path);
    }
    if matches!(closing_kind, crate::app::TabKind::Pcb) {
        app.drop_board_pages_of(&closing_path);
        app.park_or_drop_closing_pcb(idx, park_dirty);
    }
    // Library Browser tabs — drop the per-browser state on close.
    // The library itself stays mounted; only the tab-scoped UI
    // state (active table, search buffer, selection) goes away.
    if let crate::app::TabKind::LibraryBrowser(ref p) = closing_kind {
        app.library.library_browsers.remove(p);
    }
    app.document_state.tabs.remove(idx);
    // A parked draft keeps its baseline; nothing left means a later engine
    // for the file must start without one (#1865).
    if !app.document_state.engines.contains_key(&closing_path)
        && !app.document_state.holds_pcb(&closing_path)
        && !app.has_tab_for(&closing_path)
    {
        app.document_state
            .document_saves
            .forget_disk_records(&closing_path);
    }
    app.document_view.tab_placements.forget(&closing_path);
    // A zone count, note box or rail rename still typed or waiting on a
    // sheet that closed clean, or by a close that discards, goes with it
    // (#3320).
    app.drop_drafts_of_closed_sheets();
    // The remembered page setup is session memory for an open document;
    // once no tab holds the path any more it has nothing to restore into.
    // A dirty tab parked in the background comes back with its unsaved
    // edits when reopened, so it gets its page setup back too.
    let parked_dirty = park_dirty && app.document_state.is_document_dirty(&closing_path);
    let no_tab_left = !app
        .document_state
        .tabs
        .iter()
        .any(|tab| tab.path == closing_path);
    // A Mirror card is session state of the tab's editor (#2859), and so
    // is its Import DXF card (#2818).
    if no_tab_left {
        app.library.mirror_cards.remove(&closing_path);
        app.library.footprint_origins.remove(&closing_path);
        app.interaction_state
            .footprint_dxf_dialogs
            .remove(&closing_path);
    }
    // Nothing of the document is left: its save failure or queued save
    // must not name a later document at the same path.
    if no_tab_left && !app.document_state.is_document_dirty(&closing_path) {
        app.document_state
            .document_saves
            .forget_where(|p| p == closing_path);
    }
    if no_tab_left {
        app.drop_canvas_marks(&closing_path);
        app.document_state.forget_edit_checks(&closing_path);
        (app.interaction_state.pcb_ratsnest).forget_before(&closing_path);
    }
    if !parked_dirty && no_tab_left {
        crate::app::state::forget_page_setup(
            &mut app.document_view.page_setup_memory,
            app.document_view.preview.as_mut(),
            &closing_path,
        );
    }
    // A tab left of the active one shifted it down a slot: follow it
    // so focus stays on the same document.
    // Removing the tail while active also clamps one slot down.
    let active = app.document_state.active_tab;
    if active > 0 && (idx < active || active >= app.document_state.tabs.len()) {
        app.document_state.active_tab -= 1;
    }
    if keep_session {
        // `sync_active_tab` settles the tiling on the other path.
        app.settle_document_tiling();
    } else {
        app.sync_active_tab();
    }
    // Refresh so the open-dot drops immediately on tab close. The
    // dirty dot stays since the dirty mark is untouched.
    app.refresh_panel_ctx();

    // A document that is gone (or was discarded before the close) has
    // nothing left to recover, whether or not autosave is still on.
    let sweep = app.autosave_sweep();
    let sweep = Task::batch([sweep, unrouted_refused]);
    Task::batch(
        orphan_window_ids
            .into_iter()
            .map(iced::window::close)
            .chain(std::iter::once(sweep)),
    )
}

fn handle_tab_context_action(
    app: &mut Signex,
    action: crate::app::TabContextAction,
) -> Task<Message> {
    use crate::app::TabContextAction as A;
    // Dismiss the menu first — every action takes effect
    // immediately and a lingering menu is always wrong after.
    app.interaction_state.tab_context_menu = None;

    match action {
        // An unsaved design report asks first (#2978).
        A::Close(idx) => app
            .ask_before_closing_report(idx)
            .unwrap_or_else(|| app.close_tab_parking_dirty(idx)),
        A::CloseAllOthers(keep_idx) => {
            // Close every tab except `keep_idx`, descending so
            // each `close_tab_now(i)` removes a tab without
            // shifting the indices of tabs we haven't visited
            // yet. The kept tab's index does shift as tabs
            // below it close, but `close_tab_now` re-points
            // `active_tab` at the same document after each
            // removal, so no kept path is threaded through.
            let mut indices: Vec<usize> = (0..app.document_state.tabs.len())
                .filter(|&i| i != keep_idx)
                .collect();
            indices.sort_unstable_by(|a, b| b.cmp(a));
            // A refused timing draft asks before anything closes (#3579).
            if app.ask_before_closing_tabs(&indices, false) {
                return Task::none();
            }
            let mut tasks = Vec::with_capacity(indices.len());
            for i in indices {
                tasks.push(app.close_tab_parking_dirty(i));
            }
            if tasks.is_empty() {
                Task::none()
            } else {
                Task::batch(tasks)
            }
        }
        A::CloseAll => {
            let all: Vec<usize> = (0..app.document_state.tabs.len()).collect();
            if app.ask_before_closing_tabs(&all, true) {
                return Task::none();
            }
            app.cancel_in_flight_reads();
            let mut tasks = Vec::new();
            for idx in (0..app.document_state.tabs.len()).rev() {
                tasks.push(app.close_tab_parking_dirty(idx));
            }
            if tasks.is_empty() {
                Task::none()
            } else {
                Task::batch(tasks)
            }
        }
        A::Undock(idx) => Task::done(Message::Window(WindowMsg::UndockTab(idx))),
        A::CloseToTheRight(idx) => {
            // Descending, as Close All Other Documents: each close
            // leaves the indices still to visit where they were.
            let mut indices = app.strip_tabs_right_of(idx);
            indices.reverse();
            if app.ask_before_closing_tabs(&indices, false) {
                return Task::none();
            }
            let tasks: Vec<Task<Message>> = indices
                .into_iter()
                .map(|i| app.close_tab_parking_dirty(i))
                .collect();
            Task::batch(tasks)
        }
        A::CopyPath(idx) => match app.tab_copy_path_text(idx) {
            Some(text) => iced::clipboard::write(text).discard(),
            None => Task::none(),
        },
        A::RevealInProjects(idx) => app.reveal_tab_in_projects(idx),
        A::TogglePin(idx) => {
            app.toggle_tab_pin(idx);
            Task::none()
        }
    }
}

fn tab_is_undocked(app: &Signex, path: &std::path::Path) -> bool {
    use crate::app::state::WindowKind;
    app.ui_state
        .windows
        .values()
        .any(|kind| matches!(kind, WindowKind::UndockedTab { path: shown, .. } if shown == path))
}

fn main_strip_tab_indices(app: &Signex) -> Vec<usize> {
    let tabs = &app.document_state.tabs;
    let docked: std::collections::HashSet<std::path::PathBuf> = tabs
        .iter()
        .filter(|tab| !app.tab_is_undocked(&tab.path))
        .map(|tab| tab.path.clone())
        .collect();
    crate::tab_bar::visible_tab_indices(tabs, &docked, true)
}

fn strip_tabs_right_of(app: &Signex, idx: usize) -> Vec<usize> {
    let Some(tab) = app.document_state.tabs.get(idx) else {
        return Vec::new();
    };
    // A document page tab stays on the main strip while its owner is
    // undocked.
    let left_main = |tab: &TabInfo| !tab.kind.is_document_page() && app.tab_is_undocked(&tab.path);
    if left_main(tab) {
        return Vec::new();
    }
    app.document_state
        .tabs
        .iter()
        .enumerate()
        .skip(idx.saturating_add(1))
        .filter(|(_, tab)| !left_main(tab))
        .map(|(i, _)| i)
        .collect()
}

fn tab_copy_path_text(app: &Signex, idx: usize) -> Option<String> {
    let tab = app.document_state.tabs.get(idx)?;
    crate::tab_bar::tab_file_path(tab).map(|path| path.display().to_string())
}

fn project_tree_key_of_file(
    app: &Signex,
    path: &std::path::Path,
) -> Option<signex_widgets::tree_view::TreeKey> {
    use crate::app::state::scope::path_key_with;
    let tree = app.document_view.panel_ctx.project_tree.as_slice();
    let mut pending: Vec<Vec<usize>> = (0..tree.len()).map(|i| vec![i]).collect();
    while let Some(index_path) = pending.pop() {
        let node = signex_widgets::tree_view::get_node(tree, &index_path)?;
        let same_file = |row: &std::path::Path| {
            app.document_state
                .projects
                .get(index_path[0])
                .is_some_and(|p| {
                    path_key_with(row, p.case_fold) == path_key_with(path, p.case_fold)
                })
        };
        if index_path.len() > 1
            && node.children.is_empty()
            && app
                .tree_path_to_file_path(&index_path)
                .as_deref()
                .is_some_and(same_file)
        {
            return signex_widgets::tree_view::key_of(tree, &index_path);
        }
        for child in 0..node.children.len() {
            let mut next = index_path.clone();
            next.push(child);
            pending.push(next);
        }
    }
    None
}

fn reveal_tab_in_projects(app: &mut Signex, idx: usize) -> Task<Message> {
    let Some(path) = app.document_state.tabs.get(idx).map(|tab| tab.path.clone()) else {
        return Task::none();
    };
    let Some(key) = app.project_tree_key_of_file(&path) else {
        return Task::none();
    };
    let tree = &mut app.document_view.panel_ctx.project_tree;
    if let Some(index_path) = signex_widgets::tree_view::resolve_path(tree, &key) {
        let mut siblings = tree.as_mut_slice();
        for &i in &index_path[..index_path.len().saturating_sub(1)] {
            let Some(node) = std::mem::take(&mut siblings).get_mut(i) else {
                break;
            };
            node.expanded = true;
            siblings = node.children.as_mut_slice();
        }
    }
    let select = crate::panels::PanelMsg::Tree(signex_widgets::tree_view::TreeMsg::Select(key));
    Task::batch([
        Task::done(Message::Overlay(crate::app::OverlayMsg::OpenPanel(
            crate::panels::PanelKind::Projects,
        ))),
        Task::done(Message::Dock(crate::dock::DockMessage::Panel(select))),
    ])
}
