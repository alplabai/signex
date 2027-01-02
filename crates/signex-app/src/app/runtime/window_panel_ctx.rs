//! The dock panels of an undocked document window show and edit that
//! window's sheet: each such window keeps a [`PanelContext`] of its own
//! (#1966). `run_in_window` swaps it in beside the window's canvas, so the
//! same builders and handlers that serve the main window fill it.

use super::super::*;
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::app::state::WindowKind;
use crate::panels::PanelContext;

impl PanelContext {
    /// Copy what is the app's rather than a document's: theme, units, grid,
    /// fonts, filters, diagnostics and the ERC results. The scalars are copied
    /// every time; a list is compared by value (or by its newest id) and
    /// cloned only when it differs, so a steady state costs no allocation.
    /// The Navigator and `erc_ran`, which depend on the window's project, are
    /// not copied here: see `sync_window_panel_ctx_shared`.
    fn adopt_shared_from(&mut self, main: &PanelContext) {
        self.tokens = main.tokens;
        self.canvas_colors = main.canvas_colors;
        self.device_px_per_logical_px = main.device_px_per_logical_px;
        self.theme_id = main.theme_id;
        self.i18n = std::sync::Arc::clone(&main.i18n);
        self.unit = main.unit;
        self.grid_visible = main.grid_visible;
        self.snap_enabled = main.snap_enabled;
        self.grid_size_mm = main.grid_size_mm;
        self.visible_grid_mm = main.visible_grid_mm;
        self.symbol_grid_style = main.symbol_grid_style;
        self.snap_hotspots = main.snap_hotspots;
        self.text_scale = main.text_scale;
        self.active_custom_filter_tab = main.active_custom_filter_tab;
        self.erc_running = main.erc_running;
        self.erc_results_stale = main.erc_results_stale;
        self.erc_focus_index = main.erc_focus_index;
        if self.validation != main.validation {
            self.validation.clone_from(&main.validation);
        }
        if self.erc_waive_draft != main.erc_waive_draft {
            self.erc_waive_draft.clone_from(&main.erc_waive_draft);
        }
        self.project_tree_selected
            .clone_from(&main.project_tree_selected);
        if self.ui_font_name != main.ui_font_name {
            self.ui_font_name.clone_from(&main.ui_font_name);
        }
        if self.diagnostics_level != main.diagnostics_level {
            self.diagnostics_level.clone_from(&main.diagnostics_level);
        }
        if self.diagnostics.last().map(|e| e.id) != main.diagnostics.last().map(|e| e.id) {
            self.diagnostics.clone_from(&main.diagnostics);
        }
        if self.pcb_drc != main.pcb_drc {
            self.pcb_drc.clone_from(&main.pcb_drc);
        }
        if self.net_inspector != main.net_inspector {
            self.net_inspector.clone_from(&main.net_inspector);
        }
        if self.variants != main.variants {
            self.variants.clone_from(&main.variants);
        }
        if !std::sync::Arc::ptr_eq(&self.annotations, &main.annotations) {
            self.annotations = std::sync::Arc::clone(&main.annotations);
        }
        if self.component_classes != main.component_classes {
            self.component_classes.clone_from(&main.component_classes);
        }
        if self.selection_filters != main.selection_filters {
            self.selection_filters.clone_from(&main.selection_filters);
        }
        if self.custom_filter_presets != main.custom_filter_presets {
            self.custom_filter_presets
                .clone_from(&main.custom_filter_presets);
        }
        if self.footprint_filter_presets != main.footprint_filter_presets {
            self.footprint_filter_presets
                .clone_from(&main.footprint_filter_presets);
        }
        if self.erc_diagnostics != main.erc_diagnostics {
            self.erc_diagnostics.clone_from(&main.erc_diagnostics);
        }
        self.adopt_net_classes_from(main);
        if self.erc_waivers != main.erc_waivers {
            self.erc_waivers.clone_from(&main.erc_waivers);
        }
        if self.erc_violation_waivers != main.erc_violation_waivers {
            self.erc_violation_waivers
                .clone_from(&main.erc_violation_waivers);
        }
    }

    /// Net classes are project-wide, and `PanelMsg::NetClass` runs on the
    /// main window against the main window's panel state, so a window shows
    /// that state (selection, draft, table) and never keeps its own. Only
    /// the net label's class picker follows the window's own selection.
    fn adopt_net_classes_from(&mut self, main: &PanelContext) {
        let (own, shared) = (&mut self.net_classes, &main.net_classes);
        own.available = shared.available;
        own.project = shared.project;
        own.selected = shared.selected;
        own.can_undo = shared.can_undo;
        own.can_redo = shared.can_redo;
        if own.classes != shared.classes {
            own.classes.clone_from(&shared.classes);
        }
        if own.draft != shared.draft {
            own.draft.clone_from(&shared.draft);
        }
        if own.notice != shared.notice {
            own.notice.clone_from(&shared.notice);
        }
    }
}

/// What a window's context was built from; unchanged means it is current.
///
/// The window's sheet or board revision; a stamp of what its panels read from the
/// app (the open tabs, the projects' names, sheets, parameters and net
/// classes, which documents are dirty); the library data version; whether
/// ERC is running; and the ERC result revision, which a live check moves too
/// (#4198). Not the global edit epochs: an edit to another sheet changes
/// none of these.
pub(crate) type WindowCtxKey = (Option<u64>, u64, u64, bool, u64);

impl Signex {
    /// The context the panels of `window` render: that window's own when it
    /// shows a document of its own, the main window's otherwise. A document
    /// window without a context yet would draw main's History rows; a click on
    /// one is refused (`history_lists_target`), never restored.
    pub(crate) fn panel_ctx_for(&self, window: iced::window::Id) -> &PanelContext {
        panel_ctx_for(self, window)
    }

    /// A context for a window that has none yet: the main window's, as the
    /// starting point for `init_window_panel_ctx`.
    pub(crate) fn new_window_panel_ctx(&mut self, window: iced::window::Id) -> PanelContext {
        new_window_panel_ctx(self, window)
    }

    /// Fill a new window context from the window's own sheet and selection.
    /// Runs with the window swapped in (see `run_in_window`).
    pub(crate) fn init_window_panel_ctx(&mut self) {
        init_window_panel_ctx(self)
    }

    /// Whether the dock shows any panel, so a window's context is worth
    /// building.
    pub(super) fn dock_has_panels(&self) -> bool {
        dock_has_panels(self)
    }

    /// What the context of `window` is built from, for a cheap "has anything
    /// changed" test.
    fn window_ctx_key(&self, window: iced::window::Id) -> WindowCtxKey {
        window_ctx_key(self, window)
    }

    /// A hash of what a window's panels read from the app besides its sheet.
    pub(crate) fn window_panel_inputs_stamp(&self) -> u64 {
        window_panel_inputs_stamp(self)
    }

    /// Bring the contexts of the undocked document windows up to date with
    /// the main window's refresh: the app-wide fields are copied across, then
    /// the same document-scoped builder that fills the main context runs
    /// against each window's sheet. A window whose inputs are unchanged since
    /// its last build is left alone. `skip` is the window that has just
    /// refreshed its own.
    pub(crate) fn refresh_window_panel_ctxs(&mut self, skip: Option<iced::window::Id>) {
        refresh_window_panel_ctxs(self, skip)
    }

    /// Drop the context of `window`, which has closed or been reattached.
    /// Its typed note boxes are owed to their sheets first (#2649), and its
    /// typed zone count is written to its sheet (#2637).
    pub(crate) fn retire_window_panel_ctx(&mut self, window: iced::window::Id) {
        retire_window_panel_ctx(self, window)
    }

    /// Move the typed note boxes of a context that is going away into the
    /// main Properties' owed set, which the update loop applies to their
    /// sheets (`settle_owed_note_drafts`). Its typed timing sources go the
    /// same way (`settle_timing_drafts`, #3522).
    pub(crate) fn owe_note_drafts_of(&mut self, ctx: PanelContext) {
        owe_note_drafts_of(self, ctx)
    }

    /// The project the main window's Navigator is built for.
    fn main_navigator_project(&self) -> Option<crate::app::state::ProjectId> {
        main_navigator_project(self)
    }

    /// Whether the sheet `window` shows belongs to the project the main
    /// window's Navigator describes. A window of another project must not
    /// read that hierarchy: it would take a sheet placed twice for placed
    /// once and rewrite a shared designator.
    fn window_shares_main_navigator(&self, window: iced::window::Id) -> bool {
        window_shares_main_navigator(self, window)
    }

    /// Keep the app-wide fields of every window context current; cheap
    /// enough for every update. A window of the main window's project
    /// follows main's Navigator; a window of another project has none, so
    /// nothing there is "known placed once" and its designator edits take
    /// the placement-entry path.
    pub(in crate::app) fn sync_window_panel_ctx_shared(&mut self) {
        sync_window_panel_ctx_shared(self)
    }

    /// Point every panel context, main's and each undocked window's, at
    /// `UiState::text_scale` (#4084). The one way the panels' copy of the
    /// live text scale is written after boot.
    pub(in crate::app) fn sync_text_scale_mirrors(&mut self) {
        sync_text_scale_mirrors(self)
    }
}

fn sync_text_scale_mirrors(app: &mut Signex) {
    // App-wide, so every slot takes it, whichever context a window swap has
    // put in the main slot.
    let scale = app.ui_state.text_scale;
    app.document_view.panel_ctx.text_scale = scale;
    for ctx in app.document_view.window_panel_ctx.values_mut() {
        ctx.text_scale = scale;
    }
}

fn panel_ctx_for(app: &Signex, window: iced::window::Id) -> &PanelContext {
    app.document_view
        .window_panel_ctx
        .get(&window)
        .filter(|_| app.is_document_window(window))
        .unwrap_or(&app.document_view.panel_ctx)
}

fn new_window_panel_ctx(app: &mut Signex, window: iced::window::Id) -> PanelContext {
    let mut ctx = app.document_view.panel_ctx.clone();
    // Main's History rows belong to main's file; the window lists its own
    // once its first load lands (see `refresh_window_histories`).
    ctx.history = Default::default();
    // Main's typed boxes stay main's: a copy would apply them twice.
    ctx.placed = Default::default();
    ctx.annotation.timing = Default::default();
    ctx.pcb_frame_text = None;
    // A zone count has one owner (#2637): main's count for the sheet the
    // window shows moves to the window, where it is seen and saved; any
    // other stays main's.
    let shown = match app.ui_state.windows.get(&window) {
        Some(WindowKind::UndockedTab { path, .. }) => Some(path.as_path()),
        _ => None,
    };
    let main_options = &mut app.document_view.panel_ctx.document_options;
    ctx.document_options.zone_draft = main_options
        .zone_draft
        .take_if(|draft| shown.is_some() && draft.sheet.as_deref() == shown);
    if !app.window_shares_main_navigator(window) {
        ctx.navigator = Default::default();
    }
    ctx
}

fn init_window_panel_ctx(app: &mut Signex) {
    app.sync_panel_ctx_from_visible_document();
    app.update_selection_info();
}

fn dock_has_panels(app: &Signex) -> bool {
    use crate::dock::PanelPosition::{Bottom, Left, Right};
    let dock = &app.document_view.dock;
    [Left, Right, Bottom]
        .into_iter()
        .any(|p| dock.has_panels(p))
        || !dock.floating.is_empty()
}

fn window_ctx_key(app: &Signex, window: iced::window::Id) -> WindowCtxKey {
    let revision = match app.ui_state.windows.get(&window) {
        Some(WindowKind::UndockedTab { path, .. }) => app
            .document_state
            .engines
            .get(path)
            .map(signex_engine::Engine::revision)
            .or_else(|| app.document_state.pcb_revisions.get(path).copied()),
        _ => None,
    };
    (
        revision,
        app.window_panel_inputs_stamp(),
        app.library.data_version,
        app.document_state.erc.running,
        app.document_state.erc.result_revision,
    )
}

fn window_panel_inputs_stamp(app: &Signex) -> u64 {
    use std::hash::{Hash, Hasher};
    let document = &app.document_state;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for tab in &document.tabs {
        tab.path.hash(&mut hasher);
    }
    for project in &document.projects {
        let data = &project.data;
        (project.id, &data.name, &data.dir).hash(&mut hasher);
        for sheet in &data.sheets {
            (&sheet.name, &sheet.filename).hash(&mut hasher);
        }
        for class in &data.net_classes {
            (&class.name, &class.nets, &class.patterns).hash(&mut hasher);
            (class.style.color, class.style.line).hash(&mut hasher);
            class
                .style
                .wire_width_mm
                .map(f64::to_bits)
                .hash(&mut hasher);
            for rule in [
                class.clearance,
                class.trace_width,
                class.via_diameter,
                class.via_drill,
                class.diff_pair_gap,
                class.diff_pair_width,
            ] {
                rule.to_bits().hash(&mut hasher);
            }
        }
        data.parameters.hash(&mut hasher);
    }
    // Order-independent: the set of dirty documents.
    let dirty = document
        .dirty_document_paths()
        .iter()
        .map(|path| {
            let mut one = std::collections::hash_map::DefaultHasher::new();
            path.hash(&mut one);
            one.finish()
        })
        .fold(0u64, u64::wrapping_add);
    dirty.hash(&mut hasher);
    hasher.finish()
}

fn refresh_window_panel_ctxs(app: &mut Signex, skip: Option<iced::window::Id>) {
    if app.interaction_state.acting_window.is_some() || !app.dock_has_panels() {
        return;
    }
    let windows: Vec<iced::window::Id> = app
        .ui_state
        .windows
        .keys()
        .copied()
        .filter(|w| Some(*w) != skip && app.is_document_window(*w))
        .collect();
    app.sync_window_panel_ctx_shared();
    for window in windows {
        let key = app.window_ctx_key(window);
        let previous = app
            .document_view
            .window_panel_ctx_keys
            .get(&window)
            .copied();
        if previous == Some(key) && app.document_view.window_panel_ctx.contains_key(&window) {
            continue;
        }
        let revision_changed = previous.is_some_and(|p| p.0 != key.0);
        let findings_changed = previous.is_some_and(|p| p.4 != key.4);
        // The run's own edits move the revision; the key is read again
        // after it so they do not look like a change next time.
        drop(app.run_in_window(window, true, |app| {
            app.refresh_main_panel_ctx();
            if revision_changed {
                app.refill_selection_after_edit();
            } else if findings_changed {
                // The window's Harness panel reads its sheet's findings.
                app.refresh_harness_panel();
            }
            Task::none()
        }));
        let key = app.window_ctx_key(window);
        app.document_view.window_panel_ctx_keys.insert(window, key);
    }
}

fn retire_window_panel_ctx(app: &mut Signex, window: iced::window::Id) {
    // Written while the context is still the window's, so the refresh
    // that follows the edit updates it rather than building a new one.
    app.commit_zone_draft_of_window(window);
    app.document_view.window_panel_ctx_keys.remove(&window);
    app.document_view.window_history.remove(&window);
    if let Some(ctx) = app.document_view.window_panel_ctx.remove(&window) {
        app.owe_note_drafts_of(ctx);
    }
}

fn owe_note_drafts_of(app: &mut Signex, mut ctx: PanelContext) {
    let typed = ctx.placed.take_typed_notes(&|_| true);
    let owed = &mut app.document_view.panel_ctx.placed.notes_owed;
    owed.extend(typed);
    app.owe_timing_drafts_of(&mut ctx.annotation.timing);
}

fn main_navigator_project(app: &Signex) -> Option<crate::app::state::ProjectId> {
    project_of_sheet_in_view(app)
        .or_else(|| app.document_state.active_loaded_project())
        .map(|p| p.id)
}

fn window_shares_main_navigator(app: &Signex, window: iced::window::Id) -> bool {
    let Some(WindowKind::UndockedTab { path, .. }) = app.ui_state.windows.get(&window) else {
        return false;
    };
    let window_project = app.document_state.document_project(path).map(|p| p.id);
    window_project.is_some() && window_project == app.main_navigator_project()
}

fn sync_window_panel_ctx_shared(app: &mut Signex) {
    // Inside a window's swap the main slot holds that window's context.
    if app.interaction_state.acting_window.is_some() {
        return;
    }
    app.sync_paused_tool_forms();
    let shares: Vec<(iced::window::Id, bool)> = app
        .document_view
        .window_panel_ctx
        .keys()
        .map(|w| (*w, app.window_shares_main_navigator(*w)))
        .collect();
    let rename = app.filter_preset_rename();
    let editing = app.edited_custom_filter();
    let document = &mut app.document_view;
    for (window, shares_navigator) in shares {
        let Some(ctx) = document.window_panel_ctx.get_mut(&window) else {
            continue;
        };
        ctx.adopt_shared_from(&document.panel_ctx);
        ctx.selection_filter.rename = rename.clone();
        ctx.selection_filter.editing = editing;
        if !shares_navigator {
            if ctx.navigator.hierarchy.is_some() {
                ctx.navigator = Default::default();
            }
        } else if ctx.navigator.fingerprint != document.panel_ctx.navigator.fingerprint {
            ctx.navigator.adopt_from(&document.panel_ctx.navigator);
        }
    }
}
