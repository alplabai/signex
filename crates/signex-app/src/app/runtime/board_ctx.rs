//! The board parts of the panel context: the Layers panel and the
//! Properties panel's board summary, with the object a placement tool is
//! about to place (#2393).

use super::super::*;

impl Signex {
    /// The Layers panel: the active board's rows, hidden layers and active layer.
    pub(super) fn pcb_layers_panel_state(&self) -> crate::panels::PcbLayersPanel {
        pcb_layers_panel_state(self)
    }

    /// Rebuild the Layers panel after an edit of the active board (an undo
    /// or a redo too), so its colours follow the board and its open colour
    /// card with them.
    pub(crate) fn refresh_pcb_layers_panel(&mut self) {
        refresh_pcb_layers_panel(self)
    }

    /// The PCB panel's nets of the active board, with its differential
    /// pairs and the unrouted counts once the ratsnest holds this revision's.
    pub(crate) fn pcb_nets_summary(&self) -> Option<crate::panels::PcbNetsSummary> {
        pcb_nets_summary(self)
    }

    /// The Properties panel's board summary for the active tab. The selection
    /// counts only once it is aligned with that tab: right after a tab
    /// switch it may still hold another board's items.
    pub(super) fn pcb_board_summary(&self) -> Option<crate::panels::PcbBoardSummary> {
        pcb_board_summary(self)
    }

    /// Bring the board summary in step with a selection change, without a
    /// full rebuild. Inside an undocked window's event the window's context
    /// and selection are the ones in the main slots (`run_in_window`).
    pub(crate) fn sync_pcb_board_summary(&mut self) {
        sync_pcb_board_summary(self)
    }
}

fn pcb_layers_panel_state(app: &Signex) -> crate::panels::PcbLayersPanel {
    let Some(board) = app.active_pcb() else {
        return crate::panels::PcbLayersPanel {
            i18n: app.ui_state.i18n.clone(),
            ..Default::default()
        };
    };
    let path = app.active_tab_path();
    let view = path
        .as_ref()
        .map(|path| app.pcb_layer_view(path))
        .unwrap_or_default();
    // The more menu's Layer Stack... row runs the catalog command, live
    // exactly when the command is (mockup row 103); greyed, its tooltip
    // says why (#2480).
    let layer_stack = crate::keymap::AppCommandId::new(
        crate::app::handlers::pcb_layer_strip::LAYER_STACK_COMMAND,
    );
    let context = app.command_context(None);
    let gate = crate::app::command::CommandGate::of(app, &context);
    let layer_stack_live = layer_stack.as_ref().is_ok_and(|id| gate.allows(id));
    let layer_stack_reason = layer_stack
        .ok()
        .and_then(|id| crate::app::command::disabled_reason(app.commands.catalog(), &id, &context));
    // Without a path the view is the default one, which has Used On off.
    let used = path
        .as_deref()
        .and_then(|path| app.used_layers_for(path, board, &view));
    let i18n = app.ui_state.i18n.clone();
    crate::panels::PcbLayersPanel {
        layer_stack_live,
        layer_stack_reason,
        saved_sets: app
            .ui_state
            .layer_strip
            .saved_sets
            .iter()
            .map(|set| set.name.clone())
            .collect(),
        grid_visible: app.ui_state.grid_visible,
        board_3d: app.board_3d_in_view().is_some(),
        board: path,
        ..crate::panels::PcbLayersPanel::with_used_layers(board, &view, i18n, used)
    }
}

fn refresh_pcb_layers_panel(app: &mut Signex) {
    let panel = app.pcb_layers_panel_state();
    let ctx = &mut app.document_view.panel_ctx;
    ctx.pcb_layers_ui
        .follow_board(ctx.pcb_layers.board.as_deref(), &panel);
    ctx.pcb_layers = panel;
}

fn pcb_nets_summary(app: &Signex) -> Option<crate::panels::PcbNetsSummary> {
    let board = app.active_pcb_snapshot()?;
    let path = app.active_tab_path()?;
    let summary =
        crate::panels::PcbNetsSummary::of(board).with_pairs(board, app.board_net_classes(&path));
    let revision = app.board_revision(&path);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    Some(match ratsnest.counts_for(&path, revision) {
        Some(counts) => summary.with_unrouted(counts),
        None => summary,
    })
}

fn pcb_board_summary(app: &Signex) -> Option<crate::panels::PcbBoardSummary> {
    let board = app.active_pcb_snapshot()?;
    let tab = app.document_state.tabs.get(app.document_state.active_tab)?;
    let selection = &app.interaction_state.pcb_selection;
    let selected = if selection.document() == Some(tab.path.as_path()) {
        selection.selection().len()
    } else {
        0
    };
    let footprint = app.pcb_footprint_facts(&tab.path, board);
    // The totals are counted once per board revision (#2353).
    let revision = app
        .document_state
        .pcb_revisions
        .get(&tab.path)
        .copied()
        .unwrap_or(0);
    let key = (tab.path.clone(), revision);
    let stats = app
        .document_view
        .panel_ctx
        .pcb_board
        .as_ref()
        .filter(|s| s.stats_key.as_ref() == Some(&key))
        .map_or_else(|| pcb_geom::BoardStats::of(board), |s| s.stats.clone());
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    // What was typed on another board is not this board's to show
    // (#3477 the step, #3519 the other fields).
    let mut view = app.ui_state.pcb_board_panel.clone();
    if view.grid_draft_board.as_ref() != Some(&tab.path) {
        view.grid_draft = None;
    }
    if view.drafts_board.as_ref() != Some(&tab.path) {
        view.drafts.clear();
    }
    let summary = crate::panels::PcbBoardSummary {
        // The status bar's Unrouted count, one per ratsnest line.
        unrouted_connections: ratsnest
            .counts_for(&tab.path, revision)
            .map(|counts| counts.unrouted),
        hidden_nets: ratsnest.hidden_net_count(&tab.path),
        filter: app.ui_state.pcb_pick_filter.clone(),
        presets: app.ui_state.pcb_filter_presets.clone(),
        preset_editing: app.ui_state.pcb_filter_preset_editing,
        snap: app.ui_state.pcb_snap.clone(),
        fast_grids_mm: app.ui_state.fast_grids_mm,
        view,
        stats_key: Some(key),
        ..crate::panels::PcbBoardSummary::with_stats(board, tab.title.clone(), selected, stats)
    };
    // An armed placement tool shows what it places next (#2393).
    let placing = app.pcb_placement_facts(&tab.path, board);
    let component = app
        .pcb_component_facts(&tab.path, board)
        .filter(|_| placing.is_none());
    let primitive = placing.or_else(|| app.pcb_primitive_facts(&tab.path, board));
    // #3497: an armed route tool's page replaces the Track form.
    let route = app.route_page_facts(&tab.path, board).map(Box::new);
    Some(crate::panels::PcbBoardSummary {
        route,
        ..summary
            .with_footprint(footprint)
            .with_component(component)
            .with_primitive(primitive)
            // #2457: one room selected shows Room Properties.
            .with_room(app.room_facts(&tab.path, board))
    })
}

fn sync_pcb_board_summary(app: &mut Signex) {
    let summary = app.pcb_board_summary();
    // A draft belongs to the footprint Properties shows on its board; once
    // another selection on THAT board replaces it, the unapplied text is
    // dropped. A selection on another board (another window) leaves it.
    let in_view = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .map(|tab| tab.path.clone());
    let shown = summary
        .as_ref()
        .and_then(|s| s.footprint.as_ref())
        .map(|f| f.uuid);
    let draft = app.interaction_state.pcb_footprint_draft.as_ref();
    if draft.is_some_and(|d| {
        in_view.as_deref() == Some(d.board.as_path()) && shown != Some(d.footprint)
    }) {
        app.interaction_state.pcb_footprint_draft = None;
    }
    app.drop_moved_pcb_component_draft(summary.as_ref().and_then(|s| s.component.as_ref()));
    if let Some(board) = in_view.as_deref() {
        let shown = summary.as_ref().and_then(|s| s.primitive.as_ref());
        let target = shown.map(|p| &p.common().target);
        app.interaction_state.pcb_primitive.keep_only(board, target);
    }
    app.document_view.panel_ctx.pcb_board = summary.map(Box::new);
    app.sync_pcb_frame_text();
}
