use iced::Task;

use super::super::super::*;

mod add;
pub(crate) mod add_io;
mod add_settled;
pub(crate) use add_settled::add_schematic;
#[cfg(test)]
mod add_library_tests;
#[cfg(test)]
mod add_listing_tests;
#[cfg(test)]
mod add_subdir_tests;
#[cfg(test)]
mod add_tests;
mod close_project;
#[cfg(test)]
mod close_project_paused_tests;
mod dialog_target;
mod exclude_dirty;
#[cfg(test)]
mod exclude_dirty_tests;
#[cfg(test)]
mod lease_tests;
#[cfg(test)]
mod library_row_tests;
#[cfg(test)]
mod listed_changes_tests;
mod missing_child;
#[cfg(test)]
mod nested_row_incomplete_tests;
#[cfg(test)]
mod nested_row_messages_tests;
#[cfg(test)]
mod nested_row_safety_tests;
#[cfg(test)]
mod nested_row_spelling_tests;
#[cfg(test)]
mod nested_row_tests;
mod open_document;
pub(crate) use open_document::{open_board_row, open_primitive_row, open_sheet_row};
#[cfg(test)]
mod path_op_guard_tests;
mod project_actions;
#[cfg(test)]
mod project_file_rename_tests;
mod project_rename;
pub(crate) use project_rename::folder_moved_away;
#[cfg(test)]
mod project_rename_failing_move_tests;
mod project_rename_fs;
#[cfg(test)]
mod project_rename_held_tests;
#[cfg(test)]
mod project_rename_inflight_tests;
#[cfg(test)]
mod project_rename_recovery_tests;
#[cfg(test)]
mod project_rename_tests;
mod remove;
mod remove_guard;
mod remove_library_scope;
#[cfg(test)]
mod remove_library_tests;
mod remove_library_usage;
use remove_library_usage::report_library_leftovers;
mod rename;
mod rename_apply;
mod rename_library;
#[cfg(all(test, unix))]
mod rename_library_link_tests;
mod rename_settled;
pub(crate) use rename_settled::submit_rename;
mod rename_start;
mod save_all;
#[cfg(test)]
mod save_all_case_variant_tests;
#[cfg(test)]
mod save_all_gate_tests;
#[cfg(test)]
mod save_all_stopped_tests;
#[cfg(test)]
mod save_all_tests;
mod sheet_references;
#[cfg(test)]
mod sheet_symbols_named_tests;
pub(crate) mod sheet_users;
#[cfg(test)]
mod subdir_entry_tests;
mod tree_history;
#[cfg(test)]
mod tree_history_tests;
#[cfg(test)]
mod tree_key_tests;
#[cfg(test)]
mod tree_open_tests;
pub(crate) mod unsaved_names;
mod version_control;

impl Signex {
    /// Returns `None` when the message isn't a project-navigation message
    /// (so the caller falls through to the next dock handler), or
    /// `Some(task)` when handled — the task carries the follow-up work
    /// from opening a project-tree document (library-browser mount /
    /// primitive-editor open) so it isn't dropped.
    pub(super) fn handle_dock_project_navigation_panel_message(
        &mut self,
        panel_msg: &crate::panels::PanelMsg,
    ) -> Option<Task<Message>> {
        handle_dock_project_navigation_panel_message(self, panel_msg)
    }

    /// Open the document of the row at `path`, or offer to create a child
    /// sheet that is missing.
    fn open_tree_row(&mut self, path: &[usize], label: String) -> Task<Message> {
        open_tree_row(self, path, label)
    }

    fn dispatch_show_project_tree_context_menu(
        &mut self,
        key: Option<signex_widgets::tree_view::TreeKey>,
    ) {
        dispatch_show_project_tree_context_menu(self, key)
    }

    /// The + in the Projects title bar (mockup row 19): the Add New menu of
    /// the active project at the pointer, or New Project with none open.
    pub(crate) fn open_project_add_new_menu(&mut self) -> Task<Message> {
        open_project_add_new_menu(self)
    }

    /// The root row of the project the + adds to: the active project, else
    /// the first one the acting window's tree lists.
    fn project_add_new_target(&self) -> Option<signex_widgets::tree_view::TreeKey> {
        project_add_new_target(self)
    }

    pub(crate) fn handle_project_tree_action(
        &mut self,
        action: crate::app::ProjectTreeAction,
    ) -> Task<Message> {
        handle_project_tree_action(self, action)
    }
}

fn handle_dock_project_navigation_panel_message(
    app: &mut Signex,
    panel_msg: &crate::panels::PanelMsg,
) -> Option<Task<Message>> {
    use signex_widgets::tree_view::{TreeMsg, get_node, resolve_path};

    let mut follow = Task::none();
    let handled = match panel_msg {
        crate::panels::PanelMsg::Tree(TreeMsg::Toggle(key)) => {
            if let Some(path) =
                resolve_path(app.document_view.panel_ctx.project_tree.as_slice(), key)
            {
                signex_widgets::tree_view::toggle(
                    &mut app.document_view.panel_ctx.project_tree,
                    &path,
                );
            }
            true
        }
        crate::panels::PanelMsg::Tree(TreeMsg::Select(key)) => {
            let path = resolve_path(app.document_view.panel_ctx.project_tree.as_slice(), key)
                .unwrap_or_default();
            let path = &path;
            // A room row selects its room on the board in one click
            // (mockup row 163); it is no document to open.
            if let Some(room) = key.last().and_then(|k| crate::panels::room_id_of_key(k))
                && let Some(&project) = path.first()
            {
                app.interaction_state.last_tree_click.clear();
                app.document_view.panel_ctx.project_tree_selected = Some(key.clone());
                return Some(app.select_room_from_tree(project, room));
            }
            let selected_node = get_node(app.document_view.panel_ctx.project_tree.as_slice(), path);
            if !row_takes_open(app, path) {
                app.interaction_state.last_tree_click.clear();
                // `follow` is still its initial `Task::none()` here —
                // nothing between the `let mut follow` above and this
                // early return assigns it. Spelled out explicitly so
                // a reader doesn't have to scan upward to confirm it.
                return Some(Task::none());
            }
            // Single-click highlight: every leaf click sets the
            // tree's "selected" path so the row gets the active
            // background tint immediately, even before the second
            // click opens it. Persists across panel refreshes via
            // `runtime.rs`.
            app.document_view.panel_ctx.project_tree_selected = Some(key.clone());
            // Double-click gate — first click memos the path; the
            // second click on the *same* path within the window
            // actually opens the file. Otherwise the memo just
            // updates so the next tick is treated as the first
            // click of a fresh sequence.
            let is_double = app
                .interaction_state
                .last_tree_click
                .register(key.clone(), std::time::Instant::now());
            if is_double && let Some(label) = selected_node.map(|node| node.label.clone()) {
                follow = app.open_tree_row(path, label);
            }
            true
        }
        crate::panels::PanelMsg::Tree(TreeMsg::ContextMenu(key)) => {
            // Routed up to the app level as a Message so the overlay
            // dispatcher can anchor the menu at `last_mouse_pos`.
            app.dispatch_show_project_tree_context_menu(Some(key.clone()));
            true
        }
        crate::panels::PanelMsg::Tree(TreeMsg::BackgroundContextMenu) => {
            app.dispatch_show_project_tree_context_menu(None);
            true
        }
        _ => false,
    };
    if handled { Some(follow) } else { None }
}

fn open_tree_row(app: &mut Signex, path: &[usize], label: String) -> Task<Message> {
    if let Some(missing) = app.missing_child_sheet_at(path) {
        return app.offer_create_child_sheet(&missing);
    }
    // Mockup row 195: the notebook row opens the project's notebook tab.
    if crate::app::notebook_project::is_notebook_row(&label) {
        return app.open_design_notebook_at(path);
    }
    // mockup row 193: a Gerber, drill or package zip row opens the viewer.
    if crate::app::gerber_viewer::opens_by_name(&label) {
        return match app.tree_path_to_file_path(path) {
            Some(file) => app.open_gerber_paths(vec![file]),
            None => Task::none(),
        };
    }
    // mockup row 114: a `.snxout` row opens its Export Job tab.
    if crate::app::output_job::opens_by_name(&label) {
        return match app.tree_path_to_file_path(path) {
            Some(file) => app.open_output_job_tab(file),
            None => Task::none(),
        };
    }
    // mockup row 113: a `.snxbom` row opens the snapshot, read-only.
    if crate::app::bom_tab::opens_by_name(&label) {
        return match app.tree_path_to_file_path(path) {
            Some(file) => app.open_bom_snapshot_file(file),
            None => Task::none(),
        };
    }
    match app.open_project_tree_document(path, label) {
        Ok(task) => task,
        Err(error) => {
            crate::diagnostics::log_error("Failed to open project tree document", &error);
            Task::none()
        }
    }
}

fn dispatch_show_project_tree_context_menu(
    app: &mut Signex,
    key: Option<signex_widgets::tree_view::TreeKey>,
) {
    let (x, y) = app.interaction_state.last_mouse_pos;
    app.close_all_context_menus();
    app.interaction_state.project_tree_context_menu =
        Some(crate::app::ProjectTreeContextMenuState {
            x,
            y,
            key,
            add_new_only: false,
            window: app.interaction_state.acting_window,
        });
}

fn open_project_add_new_menu(app: &mut Signex) -> Task<Message> {
    let Some(key) = app.project_add_new_target() else {
        return app.update(Message::Menu(crate::menu_bar::MenuMessage::NewProject));
    };
    let (x, y) = app.interaction_state.last_mouse_pos;
    app.close_all_context_menus();
    app.interaction_state.project_tree_context_menu =
        Some(crate::app::ProjectTreeContextMenuState {
            x,
            y,
            key: Some(key),
            add_new_only: true,
            window: app.interaction_state.acting_window,
        });
    Task::none()
}

fn project_add_new_target(app: &Signex) -> Option<signex_widgets::tree_view::TreeKey> {
    use signex_widgets::tree_view::key_of;
    let document = &app.document_state;
    let document_view = &app.document_view;
    let tree = app
        .interaction_state
        .acting_window
        .map_or(&document_view.panel_ctx, |w| app.panel_ctx_for(w))
        .project_tree
        .as_slice();
    let active = document
        .active_project
        .and_then(|id| document.projects.iter().position(|p| p.id == id));
    key_of(tree, &[active.unwrap_or(0)]).or_else(|| key_of(tree, &[0]))
}

fn handle_project_tree_action(
    app: &mut Signex,
    action: crate::app::ProjectTreeAction,
) -> Task<Message> {
    use crate::app::ProjectTreeAction;

    // Dismiss the menu first — every action either takes effect
    // instantly or triggers a follow-up error, and a lingering
    // menu is always wrong after a pick.
    app.interaction_state.project_tree_context_menu = None;

    // Resolve the row the action names against the tree as it is now,
    // so a rebuild or reorder since the menu opened cannot retarget it.
    // A row that no longer exists drops the action.
    let tree_path = match action.row_key() {
        Some(key) => match app.resolve_tree_row(key) {
            Some(path) => path,
            None => {
                crate::diagnostics::log_warning(
                    "Project tree action dropped: its row is gone or moved under another sheet since the menu opened. Open the menu again on the row.",
                );
                return Task::none();
            }
        },
        None => Vec::new(),
    };

    match action {
        ProjectTreeAction::OpenNode(_) => {
            // One pick opens: the double-click gate is the row's.
            use signex_widgets::tree_view::{get_node, key_of};
            let tree = app.document_view.panel_ctx.project_tree.as_slice();
            let label = get_node(tree, &tree_path)
                .filter(|_| row_takes_open(app, &tree_path))
                .map(|node| node.label.clone());
            let key = key_of(tree, &tree_path);
            app.interaction_state.last_tree_click.clear();
            if let Some(label) = label {
                app.document_view.panel_ctx.project_tree_selected = key;
                return app.open_tree_row(&tree_path, label);
            }
        }
        ProjectTreeAction::ToggleNode(_) => {
            let path = tree_path;
            signex_widgets::tree_view::toggle(&mut app.document_view.panel_ctx.project_tree, &path);
        }
        ProjectTreeAction::ExpandAll => {
            let panel = &mut app.document_view.panel_ctx;
            set_expanded_recursive(&mut panel.project_tree, true);
            panel
                .projects_view
                .set_groups_collapsed(&panel.project_tree, false);
        }
        ProjectTreeAction::CollapseAll => {
            let panel = &mut app.document_view.panel_ctx;
            set_expanded_recursive(&mut panel.project_tree, false);
            panel
                .projects_view
                .set_groups_collapsed(&panel.project_tree, true);
        }
        ProjectTreeAction::Refresh => {
            app.document_view.panel_ctx.project_tree =
                crate::panels::build_project_tree(&app.document_view.panel_ctx);
        }
        ProjectTreeAction::CloseAllDocuments => {
            // Reverse order so index-based close doesn't shift the
            // items we haven't touched yet. Collects close tasks
            // into a single batch so orphan-window close commands
            // from every tab fire concurrently.
            let all: Vec<usize> = (0..app.document_state.tabs.len()).collect();
            if app.ask_before_closing_tabs(&all, true) {
                return Task::none();
            }
            app.cancel_in_flight_reads();
            let mut tasks = Vec::new();
            for idx in (0..app.document_state.tabs.len()).rev() {
                tasks.push(app.close_tab_parking_dirty(idx));
            }
            return Task::batch(tasks);
        }
        ProjectTreeAction::RevealInExplorer(_) => {
            // The tree_path's first index picks the owning project,
            // so right-clicking project B's leaf reveals in B's dir
            // even when project A is active. Single-element path =
            // project root → reveal the project directory itself.
            let target = if tree_path.len() <= 1 {
                tree_path
                    .first()
                    .and_then(|idx| app.document_state.projects.get(*idx))
                    .and_then(|p| p.path.parent().map(|d| d.to_path_buf()))
            } else {
                app.tree_path_to_file_path(&tree_path)
            };
            if let Some(path) = target
                && let Err(err) = app.ui_state.io.opener.reveal(&path)
            {
                crate::diagnostics::log_error(
                    "Failed to reveal in file manager",
                    &anyhow::anyhow!("{err}"),
                );
            }
        }
        ProjectTreeAction::PrintActive => {
            return Task::perform(async {}, |_| {
                Message::PrintPreview(PrintPreviewMsg::Requested)
            });
        }
        ProjectTreeAction::OpenRenameDialog(_) => {
            return app.open_rename_dialog(tree_path);
        }
        ProjectTreeAction::OpenRemoveDialog(_) => {
            app.open_remove_dialog(tree_path);
        }
        ProjectTreeAction::ShowHistory(_) => {
            return app.show_tree_row_history(&tree_path);
        }
        ProjectTreeAction::CloseProject(_) => {
            return app.close_project_at_tree_path(&tree_path);
        }
        ProjectTreeAction::ValidateProject(_) => {
            return app.run_validate_project(tree_path);
        }
        ProjectTreeAction::OpenProjectRenameDialog(_) => {
            return app.open_project_rename_dialog(tree_path);
        }
        ProjectTreeAction::OpenProjectOptions(_) => {
            if let Some(&project_idx) = tree_path.first() {
                app.open_project_tab(project_idx);
            }
        }
        ProjectTreeAction::OpenVariantManager(_) => {
            if let Some(&project_idx) = tree_path.first() {
                return app.open_variant_manager(project_idx);
            }
        }
        ProjectTreeAction::OpenDesignChecklist(_) => {
            if let Some(&project_idx) = tree_path.first() {
                return app.open_design_checklist_at(project_idx);
            }
        }
        ProjectTreeAction::AddExistingToProject(_) => {
            return app.add_existing_to_project(tree_path);
        }
        ProjectTreeAction::AddNewSchematic(_) => {
            return app.add_new_schematic(tree_path);
        }
        ProjectTreeAction::AddNewSchematicFromTemplate(_) => {
            return app.add_new_schematic_from_template(tree_path);
        }
        ProjectTreeAction::AddNewPcb(_) => {
            return app.pcb_sync_from_tree(&tree_path, true);
        }
        ProjectTreeAction::AddNewPcbWithDifferentSetup(_) => {
            return app.new_pcb_dialog_from_tree(&tree_path);
        }
        ProjectTreeAction::AddNewDesignNotebook(_) => {
            return app.open_design_notebook_at(&tree_path);
        }
        ProjectTreeAction::AddNewBlockDiagram(_) => {
            let project = tree_path
                .first()
                .and_then(|idx| app.document_state.projects.get(*idx))
                .map(|loaded| loaded.id);
            if let Some(project) = project {
                return app.new_filled_block_diagram(project);
            }
        }
        ProjectTreeAction::UpdatePcb(_) => {
            return app.pcb_sync_from_tree(&tree_path, false);
        }
        ProjectTreeAction::AddProjectSymbolLibrary(_) => {
            return app.add_project_symbol_library(tree_path);
        }
        ProjectTreeAction::AddProjectFootprintLibrary(_) => {
            return app.add_project_footprint_library(tree_path);
        }
        ProjectTreeAction::OpenEnableVersionControl(_) => {
            return app.open_enable_version_control_dialog(tree_path);
        }
        ProjectTreeAction::OpenLibraryEnableVersionControl(row) => {
            return app.open_library_enable_version_control_dialog(row);
        }
        ProjectTreeAction::RemoveLibrary(row) => {
            app.open_library_remove_dialog(row);
        }
        ProjectTreeAction::RefreshLibraryPricing(row) => {
            if app
                .resolve_library_row(&row, "Refresh All Pricing")
                .is_none()
            {
                return Task::none();
            }
            return app.start_pricing_refresh(row);
        }
    }
    Task::none()
}

/// Whether the row at `path` takes an open: it names a document the tree can
/// open, or the project lists its file, so an open that is refused says why.
fn row_takes_open(app: &Signex, path: &[usize]) -> bool {
    let tree = app.document_view.panel_ctx.project_tree.as_slice();
    signex_widgets::tree_view::get_node(tree, path).is_some_and(|node| {
        tree_row_opens(node) || listed_name_rule(app, path, &node.key).is_some()
    })
}

/// Whether a file may be read, by its name; the error is the reason.
type NameRule = fn(&std::path::Path) -> Result<(), String>;

/// The rule for the file of the row at `path`, keyed `key`, when the project
/// lists it as a sheet or as its board. `None` for a file it does not list.
fn listed_name_rule(app: &Signex, path: &[usize], key: &str) -> Option<NameRule> {
    use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};
    if app
        .sheet_info_at(path)
        .is_some_and(|sheet| sheet.in_project_list)
    {
        return Some(may_read_as_sheet);
    }
    // The board's row is under Source Documents, beside the sheets.
    let &[project, branch, _] = path else {
        return None;
    };
    let panel = &app.document_view.panel_ctx;
    let is_board = signex_widgets::tree_view::get_node(&panel.project_tree, &[project, branch])
        .is_some_and(|branch| branch.label == "Source Documents")
        && (panel.projects.get(project)).is_some_and(|p| p.pcb_file.as_deref() == Some(key));
    is_board.then_some(may_read_as_board as NameRule)
}

/// Whether a row names a document the tree can open.
fn tree_row_opens(node: &signex_widgets::tree_view::TreeNode) -> bool {
    use signex_widgets::tree_view::TreeIcon;
    matches!(
        node.icon,
        TreeIcon::Schematic
            | TreeIcon::Pcb
            | TreeIcon::SnxSchematic
            | TreeIcon::SnxPcb
            | TreeIcon::SnxProject
            | TreeIcon::SnxFootprint
            | TreeIcon::SnxSimulation
            | TreeIcon::SnxLibrary
            | TreeIcon::SnxSymbol
            | TreeIcon::SnxBlockDiagram
    ) || crate::app::gerber_viewer::opens_by_name(&node.label)
        || crate::app::output_job::opens_by_name(&node.label)
        || crate::app::bom_tab::opens_by_name(&node.label)
        || crate::app::notebook_project::is_notebook_row(&node.label)
}

/// Recursively set every node's `expanded` state — used by
/// Expand all / Collapse all menu items.
fn set_expanded_recursive(nodes: &mut [signex_widgets::tree_view::TreeNode], expanded: bool) {
    for node in nodes {
        node.expanded = expanded;
        set_expanded_recursive(&mut node.children, expanded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_widgets::tree_view::TreeMsg;

    /// Regression (#99 part 1): `handle_dock_project_navigation_panel_message`
    /// used to return `bool` and its `TreeMsg::Select` double-click arm
    /// discarded `open_project_tree_document`'s `Task` via `let _ = ...`.
    /// The explicit `Option<Task<Message>>` annotation is a compile-time
    /// tripwire — this test stops compiling if the signature regresses
    /// back to `bool`.
    #[test]
    fn handled_tree_message_returns_some_task() {
        let (mut app, _bootstrap_task) = Signex::new();
        let msg = crate::panels::PanelMsg::Tree(TreeMsg::Toggle(vec![]));

        let result: Option<Task<Message>> = app.handle_dock_project_navigation_panel_message(&msg);

        assert!(
            result.is_some(),
            "a Tree message must be reported as handled"
        );
    }

    fn two_sheet_tree() -> Vec<signex_widgets::tree_view::TreeNode> {
        use signex_widgets::tree_view::{TreeIcon, TreeNode};
        vec![TreeNode::branch(
            "proj",
            TreeIcon::Folder,
            vec![TreeNode::branch(
                "Source Documents",
                TreeIcon::Folder,
                vec![
                    TreeNode::leaf("a.snxsch", TreeIcon::SnxSchematic),
                    TreeNode::leaf("b.snxsch", TreeIcon::SnxSchematic),
                ],
            )],
        )]
    }

    fn label_at_key(app: &Signex, key: &[String]) -> Option<String> {
        use signex_widgets::tree_view::{get_node, resolve_path};
        let tree = app.document_view.panel_ctx.project_tree.as_slice();
        let path = resolve_path(tree, key)?;
        get_node(tree, &path).map(|n| n.label.clone())
    }

    /// #686: the highlight and the right-click target were index paths, so a
    /// sheet inserted before the selected one (Add New Schematic, Refresh)
    /// moved both onto a different file. They are keys now.
    #[test]
    fn selection_and_menu_target_follow_their_row_when_a_sibling_is_inserted() {
        use signex_widgets::tree_view::{TreeIcon, TreeNode, key_of};

        let (mut app, _bootstrap_task) = Signex::new();
        app.document_view.panel_ctx.project_tree = two_sheet_tree();
        let b_key = key_of(&app.document_view.panel_ctx.project_tree, &[0, 0, 1]).expect("row b");

        let _ = app.handle_dock_project_navigation_panel_message(&crate::panels::PanelMsg::Tree(
            TreeMsg::Select(b_key.clone()),
        ));
        let _ = app.handle_dock_project_navigation_panel_message(&crate::panels::PanelMsg::Tree(
            TreeMsg::ContextMenu(b_key.clone()),
        ));

        app.document_view.panel_ctx.project_tree[0].children[0]
            .children
            .insert(0, TreeNode::leaf("new.snxsch", TreeIcon::SnxSchematic));

        let selected = app
            .document_view
            .panel_ctx
            .project_tree_selected
            .clone()
            .expect("selection stored");
        assert_eq!(label_at_key(&app, &selected).as_deref(), Some("b.snxsch"));
        let menu_key = app
            .interaction_state
            .project_tree_context_menu
            .as_ref()
            .and_then(|m| m.key.clone())
            .expect("menu open on a row");
        assert_eq!(label_at_key(&app, &menu_key).as_deref(), Some("b.snxsch"));
    }

    /// A key whose row was removed must resolve to nothing, never to the
    /// neighbour that slid into its index.
    #[test]
    fn toggle_of_a_removed_row_changes_nothing() {
        use signex_widgets::tree_view::key_of;

        let (mut app, _bootstrap_task) = Signex::new();
        app.document_view.panel_ctx.project_tree = two_sheet_tree();
        let tree = &app.document_view.panel_ctx.project_tree;
        let docs_key = key_of(tree, &[0, 0]).expect("row");
        app.document_view.panel_ctx.project_tree[0].children.clear();

        let _ = app.handle_dock_project_navigation_panel_message(&crate::panels::PanelMsg::Tree(
            TreeMsg::Toggle(docs_key),
        ));

        assert!(app.document_view.panel_ctx.project_tree[0].expanded);
    }

    /// A message this handler doesn't own must fall through as `None`
    /// so the dock dispatcher tries the next handler in the chain
    /// (`handlers/dock/mod.rs`), rather than swallowing it.
    #[test]
    fn unrelated_panel_message_falls_through_as_none() {
        let (mut app, _bootstrap_task) = Signex::new();
        let msg = crate::panels::PanelMsg::SetUnit(signex_types::coord::Unit::Mm);

        let result = app.handle_dock_project_navigation_panel_message(&msg);

        assert!(result.is_none(), "non-tree messages must fall through");
    }

    /// Regression (#110): Close All Documents discarded dirty symbol and
    /// footprint drafts; it must park them like the tab-menu Close All.
    #[test]
    fn close_all_documents_parks_dirty_primitive_drafts() {
        use crate::app::{FootprintDocument, SymbolDocument, TabInfo, TabKind};

        let (mut app, _task) = Signex::new();
        let sym = std::path::PathBuf::from("/w/lib.snxlib/symbols/s.snxsym");
        let fp = std::path::PathBuf::from("/w/lib.snxlib/footprints/g.snxfpt");
        let mut sym_ed = SymbolDocument::new(
            sym.clone(),
            signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s")),
        );
        sym_ed.mark_dirty();
        let mut fp_ed = FootprintDocument::new(
            fp.clone(),
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("g")),
        );
        fp_ed.mark_dirty();
        app.document_state
            .symbol_editors
            .insert(sym.clone(), sym_ed);
        app.document_state
            .footprint_editors
            .insert(fp.clone(), fp_ed);
        for (path, kind) in [
            (sym.clone(), TabKind::SymbolEditor(sym.clone())),
            (fp.clone(), TabKind::FootprintEditor(fp.clone())),
        ] {
            app.document_state.tabs.push(TabInfo {
                title: "t".into(),
                path,
                project_id: None,
                kind,
            });
        }

        let _ = app.handle_project_tree_action(crate::app::ProjectTreeAction::CloseAllDocuments);

        assert!(app.document_state.tabs.is_empty());
        assert!(app.document_state.symbol_editors.contains_key(&sym));
        assert!(app.document_state.footprint_editors.contains_key(&fp));
        assert!(app.document_state.is_document_dirty(&sym));
        assert!(app.document_state.is_document_dirty(&fp));
    }
}
