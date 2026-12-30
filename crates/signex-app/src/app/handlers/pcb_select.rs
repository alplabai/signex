//! PCB canvas hover and selection (#2191). Read-only: nothing here edits
//! the board; a drag or Move is handed to `pcb_placement` (#2240). The
//! index and the selection live in `InteractionState::pcb_selection`.

use iced::Task;
use pcb_geom::EdgeGaps;
use signex_i18n::{ids, t};
use signex_renderer::pcb::{PcbLayerView, PcbSnapshot};
use signex_types::pcb::PcbBoard;

use crate::app::state::PcbRatsnest;
use crate::app::{ContextMenuMsg, Message, Signex};
use crate::canvas::CanvasEvent;
use crate::pcb_canvas::{
    PcbCanvas, PcbCanvasMsg, PcbCarry, PcbSelectionState, board_after_move, board_without,
    board_without_text, carried_board, carried_text_board, followed_arcs, with_arcs_replaced,
    with_stretched_tracks,
};

impl Signex {
    pub(crate) fn dispatch_pcb_canvas_message(&mut self, msg: PcbCanvasMsg) -> Task<Message> {
        dispatch_pcb_canvas_message(self, msg)
    }

    /// The canvas captures the left press, so the app-wide listener that
    /// closes an open context menu on it never sees one over the board.
    fn close_context_menu_on_press(&mut self) -> Task<Message> {
        close_context_menu_on_press(self)
    }

    /// Esc on a board: drop the selection, the hover, a box in progress and
    /// a drag or Move in progress.
    pub(crate) fn clear_pcb_selection(&mut self) {
        clear_pcb_selection(self)
    }

    /// The board in view changed: repaint the highlight. The index itself
    /// is keyed on the board revision, so it does not depend on this call.
    pub(crate) fn note_pcb_board_changed(&mut self) {
        note_pcb_board_changed(self)
    }

    /// Run `f` on the selection state and the active board, after aligning
    /// the state with that board's document and revision. What the index
    /// build left out is reported to the Messages panel.
    pub(crate) fn with_pcb_selection<R>(
        &mut self,
        f: impl FnOnce(&mut PcbSelectionState, &PcbBoard) -> R,
    ) -> Option<R> {
        with_pcb_selection(self, f)
    }

    /// Select exactly `items` on the board in view (a DRC violation's
    /// items, #2222); those on a hidden layer are left out and counted in
    /// the Messages panel.
    pub(crate) fn select_pcb_items(&mut self, items: &[pcb_geom::ItemRef]) {
        select_pcb_items(self, items)
    }

    /// Hand the canvas the copper to paint for the current selection, the
    /// preview of a drag or Move, and what a press grabs to drag (#2240).
    pub(crate) fn refresh_pcb_highlight(&mut self) {
        refresh_pcb_highlight(self)
    }

    /// Repaint the selection of every undocked window that shows the board
    /// at `path` over its current geometry: highlight, Move preview and
    /// grab. The window acting now has its state in the main slots and is
    /// painted by [`Self::refresh_pcb_highlight`].
    pub(crate) fn refresh_undocked_pcb_highlights(&mut self, path: &std::path::Path) {
        refresh_undocked_pcb_highlights(self, path)
    }
}

fn dispatch_pcb_canvas_message(app: &mut Signex, msg: PcbCanvasMsg) -> Task<Message> {
    match msg {
        PcbCanvasMsg::PointerMoved {
            at,
            zoom_pct,
            tolerance_mm,
        } => {
            if app.with_pcb_selection(|sel, board| sel.hover_at(board, at, tolerance_mm))
                == Some(true)
            {
                app.refresh_pcb_highlight();
            }
            app.pcb_move_followed(at);
            app.pcb_paste_followed(at);
            app.pcb_place_followed(at);
            app.board_tool_followed(at);
            app.board_measure_followed(at);
            // The status readout follows the pointer as before.
            app.update(Message::CanvasEvent(CanvasEvent::CursorAt {
                x: at.x as f32,
                y: at.y as f32,
                zoom_pct,
            }))
        }
        PcbCanvasMsg::Clicked {
            at,
            tolerance_mm,
            mode,
        } => {
            if app.board_measure_clicked(at, tolerance_mm) {
                return app.close_context_menu_on_press();
            }
            if let Some(arranged) = app.pcb_arrange_box_clicked(at) {
                return Task::batch([arranged, app.close_context_menu_on_press()]);
            }
            if app.pcb_guide_place_clicked(at) {
                return app.close_context_menu_on_press();
            }
            if let Some(moved) = app.pcb_origin_place_clicked(at) {
                return Task::batch([moved, app.close_context_menu_on_press()]);
            }
            if let Some(placed) = app.board_tool_click(at) {
                return Task::batch([placed, app.close_context_menu_on_press()]);
            }
            if app.pcb_place_clicked(at)
                || app.pcb_paste_clicked(at)
                || app.pcb_move_clicked(at, tolerance_mm)
                || app.pcb_net_pick_clicked(at, tolerance_mm)
            {
                return app.close_context_menu_on_press();
            }
            // A plain click on a room handle keeps the room selected:
            // the handle is drawn over what lies under it (#2693).
            if mode == pcb_geom::ClickMode::Replace
                && app.room_handle_at(at, tolerance_mm).is_some()
            {
                return app.close_context_menu_on_press();
            }
            if app.with_pcb_selection(|sel, board| sel.click(board, at, tolerance_mm, mode))
                == Some(true)
            {
                app.refresh_pcb_highlight();
            }
            app.close_context_menu_on_press()
        }
        PcbCanvasMsg::DoubleClicked { at, tolerance_mm } => {
            // A double-click on a room's corner handle removes the
            // corner (#2693).
            if app.room_corner_double_clicked(at, tolerance_mm) {
                return app.close_context_menu_on_press();
            }
            // The second click lands as a click; a shape with three
            // corners then closes, as a right-click closes it, and a
            // baseline, datum or leader dimension is placed (#2906).
            let click = PcbCanvasMsg::Clicked {
                at,
                tolerance_mm,
                mode: pcb_geom::ClickMode::Replace,
            };
            let task = app.dispatch_pcb_canvas_message(click);
            if app.close_board_region() || app.finish_listed_dimension() {
                app.refresh_pcb_highlight();
            }
            task
        }
        PcbCanvasMsg::BoxSelected {
            from,
            to,
            mode,
            view_rotation_deg,
        } => {
            let changed = app.with_pcb_selection(|sel, board| {
                sel.box_select(board, from, to, mode, view_rotation_deg)
            });
            if changed == Some(true) {
                app.refresh_pcb_highlight();
            }
            app.close_context_menu_on_press()
        }
        PcbCanvasMsg::FootprintDragged {
            from,
            to,
            tolerance_mm,
            leaves_tracks,
        } => {
            app.pcb_footprints_dragged(from, to, tolerance_mm, leaves_tracks);
            Task::none()
        }
        PcbCanvasMsg::FootprintDropped { from, to } => {
            app.pcb_footprints_dropped(from, to);
            Task::none()
        }
        PcbCanvasMsg::FootprintDragCancelled => {
            // The press that discarded the drag also closes a menu.
            app.end_pcb_carry();
            app.close_context_menu_on_press()
        }
    }
}

fn close_context_menu_on_press(app: &mut Signex) -> Task<Message> {
    app.update(Message::ContextMenu(ContextMenuMsg::Close))
}

fn clear_pcb_selection(app: &mut Signex) {
    // A placement tool steps back first: its shape, then the tool; so
    // does Measure: its first point, then the tool (#2403).
    if app.step_back_board_tool() || app.step_back_board_measure() {
        return;
    }
    // A highlighted net goes with the selection (#2403).
    let unlit = app.clear_board_net_highlight();
    app.interaction_state.pcb_canvas.cancel_marquee();
    // Esc also ends a Properties net pick (#2355).
    app.interaction_state.pcb_primitive.net_pick = None;
    // And a guide armed by the panel's Place (#2374).
    app.interaction_state.pcb_guide_place = None;
    // And Edit ▸ Origin ▸ Set waiting for its click (2026-11-18).
    app.interaction_state.pcb_origin_place = None;
    // And Arrange in Box waiting for its corners (#2409).
    app.interaction_state.pcb_arrange_box = None;
    // And a room handle drag (#2693).
    let reshaping = app.interaction_state.pcb_room_corner_drag.take().is_some();
    let carried = app.has_own_pcb_carry();
    if carried {
        app.interaction_state.pcb_carry = None;
        app.ui_state.command_replay.drop_pending_move();
    }
    if app.interaction_state.pcb_selection.clear() || carried || unlit || reshaping {
        app.refresh_pcb_highlight();
    }
}

fn note_pcb_board_changed(app: &mut Signex) {
    if app.active_pcb().is_none() {
        app.interaction_state.pcb_selection.sync(None, 0);
    }
    // Build the index now: a refused pad is reported to the Messages
    // panel once per board revision, not only when the pointer moves.
    app.with_pcb_selection(|sel, board| sel.build_index(board));
    app.refresh_pcb_highlight();
}

fn with_pcb_selection<R>(
    app: &mut Signex,
    f: impl FnOnce(&mut PcbSelectionState, &PcbBoard) -> R,
) -> Option<R> {
    let docs = &app.document_state;
    let tab = docs.tabs.get(docs.active_tab)?;
    let board = docs.tab_board_engine(docs.active_tab)?.board();
    let revision = docs.pcb_revisions.get(&tab.path).copied().unwrap_or(0);
    let selection = &mut app.interaction_state.pcb_selection;
    selection.sync(Some(tab.path.as_path()), revision);
    selection.set_view(
        app.ui_state
            .pcb_layer_views
            .get(&tab.path)
            .unwrap_or(&Default::default()),
    );
    selection.set_filter(&app.ui_state.pcb_pick_filter);
    let out = f(selection, board);
    for line in selection.take_report() {
        crate::diagnostics::log_warning(line);
    }
    Some(out)
}

fn select_pcb_items(app: &mut Signex, items: &[pcb_geom::ItemRef]) {
    let Some(done) = app.with_pcb_selection(|sel, board| sel.select_items(board, items)) else {
        return;
    };
    if done.hidden > 0 {
        crate::diagnostics::log_warning(
            t!(app.ui_state.i18n, ids::DRC_PICK_HIDDEN, "count" => done.hidden).into_string(),
        );
    }
    if done.changed {
        app.refresh_pcb_highlight();
    }
}

fn refresh_pcb_highlight(app: &mut Signex) {
    // A highlight, route, drag or placement that starts or ends changes
    // the nets the board keeps bright (#2514): the board is drawn again,
    // and that comes back here with the scene in step.
    if app.sync_board_net_focus() {
        return;
    }
    // The leg on the pointer is routed here, once per change, not per
    // repaint (#2389).
    app.update_router_preview();
    let carry = app
        .interaction_state
        .pcb_carry
        .clone()
        .filter(|_| app.has_own_pcb_carry());
    let painted = app.with_pcb_selection(|sel, board| sel.paint(board, carry.as_ref()));
    let (mut highlight, grab) = painted.unwrap_or_default();
    // The highlighted net and the Measure ruler (#2403).
    highlight.net = app.board_net_shapes();
    highlight.measure = app.board_measure_line();
    highlight.blocked = app.router_blocked_shapes();
    // The routing page's clearance boundary and length gauge (#3497).
    highlight.clearance = app.router_clearance_shapes();
    highlight.gauge = app.router_length_gauge();
    let part = app.pcb_part_ghost(carry.as_ref());
    // A route or track run being drawn is drawn whole, never dimmed.
    let whole = part.is_none() && app.is_routing_board_track();
    let ghost = part.or_else(|| app.board_tool_ghost());
    // A tool, or a Move, paste or part waiting on the cursor, takes
    // every press as a click: never a drag or a box (#2396).
    let tool_armed = app.own_board_tool().is_some() || app.own_board_measure().is_some();
    let clicks_only = tool_armed || carry.as_ref().is_some_and(PcbCarry::waits_for_clicks);
    // #2457: the selected rooms, and the one Place ▸ Room is drawing,
    // stand out on the backdrop.
    let rooms = app.rooms_overlay();
    app.interaction_state.pcb_canvas.set_rooms_overlay(rooms);
    let path = app.active_tab_path().unwrap_or_default();
    let view = app.pcb_layer_view(&path);
    let standard = app.document_state.designator_standard_for(&path);
    let docs = &app.document_state;
    let board = docs
        .tab_board_engine(docs.active_tab)
        .map(|engine| engine.board());
    let interaction = &mut app.interaction_state;
    let canvas = &mut interaction.pcb_canvas;
    canvas.set_highlight(highlight);
    canvas.set_grab(if tool_armed { Vec::new().into() } else { grab });
    canvas.set_clicks_only(clicks_only);
    if whole {
        canvas.set_route_ghost(ghost.as_ref());
    } else {
        canvas.set_part_ghost(ghost.as_ref());
    }
    let ratsnest = view
        .ratsnest_drawn()
        .then_some((&interaction.pcb_ratsnest, path.as_path()));
    let gaps = interaction.pcb_ratsnest.edge_gaps_of(&path);
    match board {
        Some(board) => {
            let carry = carry.as_ref();
            sync_drag_preview(canvas, board, &view, standard, ratsnest, &gaps, carry);
        }
        None => canvas.end_drag_preview(),
    }
    // The Properties panel switches between the board and the selection.
    app.sync_pcb_board_summary();
}

fn refresh_undocked_pcb_highlights(app: &mut Signex, path: &std::path::Path) {
    use crate::app::state::WindowKind;
    let windows: Vec<iced::window::Id> = app
        .interaction_state
        .pcb_selections
        .keys()
        .copied()
        .filter(|id| {
            matches!(
                app.ui_state.windows.get(id),
                Some(WindowKind::UndockedTab { path: shown, .. }) if shown == path
            )
        })
        .collect();
    let Some(board) = app.document_state.pcb_board(path) else {
        return;
    };
    let revision = app
        .document_state
        .pcb_revisions
        .get(path)
        .copied()
        .unwrap_or(0);
    let view = app.pcb_layer_view(path);
    let standard = app.document_state.designator_standard_for(path);
    let ghost = app
        .interaction_state
        .pcb_carry
        .as_ref()
        .filter(|c| c.path.as_path() == path && c.window.is_some_and(|w| windows.contains(&w)))
        .and_then(|c| Some((c.window?, app.pcb_part_ghost(Some(c))?)));
    let interaction = &mut app.interaction_state;
    let gaps = interaction.pcb_ratsnest.edge_gaps_of(path);
    for id in windows {
        let carry = interaction
            .pcb_carry
            .as_ref()
            .filter(|c| c.is_for(Some(path), Some(id)));
        let Some(selection) = interaction.pcb_selections.get_mut(&id) else {
            continue;
        };
        selection.sync(Some(path), revision);
        selection.set_view(&view);
        let (highlight, grab) = selection.paint(board, carry);
        let tool_armed = interaction
            .pcb_tool
            .as_ref()
            .is_some_and(|tool| tool.is_for(Some(path), Some(id)));
        let clicks_only = tool_armed || carry.is_some_and(PcbCarry::waits_for_clicks);
        if let Some(canvas) = interaction.pcb_canvases.get_mut(&id) {
            canvas.set_highlight(highlight);
            canvas.set_grab(if tool_armed { Vec::new().into() } else { grab });
            canvas.set_clicks_only(clicks_only);
            let own = ghost.as_ref().filter(|(owner, _)| *owner == id);
            canvas.set_part_ghost(own.map(|(_, snapshot)| snapshot));
            let ratsnest = view
                .ratsnest_drawn()
                .then_some((&interaction.pcb_ratsnest, path));
            sync_drag_preview(canvas, board, &view, standard, ratsnest, &gaps, carry);
        }
    }
}

/// Bring `canvas`'s drag preview in line with `carry` on `board` (#2358):
/// while a carry of objects on the board is anchored, the board is drawn
/// without them (footprints, vias or one text) and the tracks that follow
/// them, and those are drawn at its offset; otherwise the whole board.
/// `ratsnest` is the cache and the board path when the view shows it: during
/// the carry the ratsnest is drawn with the carried footprints, read off the
/// board as the drop would leave it, so its lines stay on the carried pads
/// (#2379). It is computed only when the offset changes. The pours keep the
/// board-edge clearance `gaps` gives them (#4299), as the board job fills.
fn sync_drag_preview(
    canvas: &mut PcbCanvas,
    board: &PcbBoard,
    view: &PcbLayerView,
    standard: Option<signex_types::designator::DesignatorStandard>,
    ratsnest: Option<(&PcbRatsnest, &std::path::Path)>,
    gaps: &EdgeGaps,
    carry: Option<&PcbCarry>,
) {
    let live = carry.filter(|c| c.anchor.is_some() && c.previews_on_board());
    let Some(carry) = live else {
        canvas.end_drag_preview();
        return;
    };
    if let Some(text) = carry.text {
        sync_text_drag_preview(canvas, board, view, standard, text, carry.delta);
        return;
    }
    let carried = carry.carried();
    if !canvas.previews_drag_of(&carried, carry.leaves_tracks) {
        // Once per carry and per Ctrl switch: the tracks that follow what
        // is carried (none with Ctrl), and the board without what it
        // carries, with its pour fills.
        let following = carry.following(board);
        let mut rest = board_without(board, &carried, &following);
        let arcs = carry.following_arcs(board);
        rest.free
            .arcs
            .retain(|arc| !arcs.iter().any(|ends| ends.arc == arc.uuid));
        let fills = pcb_geom::zone_fills_keeping_edges(&rest, gaps);
        let mut base = PcbSnapshot::from_board_with_view(&rest, view)
            .with_designator_standard(standard)
            .with_zone_fills(&fills);
        // The board under the carry keeps the nets in focus (#2514).
        if let Some(shown) = canvas.active_renderer_snapshot() {
            base.paint = base.paint.with_focus_of(&shown.paint);
        }
        canvas.begin_drag_preview(carried.clone(), carry.leaves_tracks, following, base);
        canvas.keep_drag_pour_base(rest, fills, gaps.clone());
    }
    let following = canvas.drag_preview_following().to_vec();
    // A step refills only the pours the carried copper can change (#3957).
    let pours = canvas.drag_pour_base();
    canvas.move_drag_preview(carry.delta, || {
        let arcs = followed_arcs(board, &carry.following_arcs(board), carry.delta);
        // A stretched track bends at its corner as the drop bends it (#2513).
        let moved = carried_board(board, &carried, &following, carry.delta);
        let mut ids = crate::app::engine_ids::app_ids();
        let mut moved = with_stretched_tracks(moved, board, carry, &following, &mut ids);
        moved.free.arcs = arcs.clone();
        let snapshot = carried_snapshot(&moved, view, standard);
        match ratsnest {
            Some((cache, path)) => {
                let after = board_after_move(board, &carried, &following, carry.delta);
                let after = with_stretched_tracks(after, board, carry, &following, &mut ids);
                let after = with_arcs_replaced(after, &arcs);
                let fills = match &pours {
                    Some(pours) => pours.fills_of(&after),
                    None => pcb_geom::zone_fills_keeping_edges(&after, gaps),
                };
                cache.apply_uncached(path, &after, &fills, snapshot)
            }
            None => snapshot,
        }
    });
}

/// The preview of one footprint text on the move. A text changes no copper,
/// so the board drawn keeps its pour fills and ratsnest: only its texts are
/// read again, once, and no fill or ratsnest is computed.
fn sync_text_drag_preview(
    canvas: &mut PcbCanvas,
    board: &PcbBoard,
    view: &PcbLayerView,
    standard: Option<signex_types::designator::DesignatorStandard>,
    text: (uuid::Uuid, pcb_geom::BoardTextField),
    delta: signex_types::pcb::Point,
) {
    if !canvas.previews_text_drag_of(text) {
        canvas.end_drag_preview();
        let without = PcbSnapshot::from_board_with_view(&board_without_text(board, text), view)
            .with_designator_standard(standard);
        let base = match canvas.active_renderer_snapshot() {
            Some(shown) => PcbSnapshot {
                texts: without.texts,
                ..shown.clone()
            },
            None => without,
        };
        canvas.begin_text_drag_preview(text, base);
    }
    canvas.move_drag_preview(delta, || {
        carried_snapshot(&carried_text_board(board, text, delta), view, standard)
    });
}

/// What is carried, as `view` shows it: like a ghost, it is never faded by
/// Show only unrouted, while the board under it stays dimmed.
fn carried_snapshot(
    carried: &PcbBoard,
    view: &PcbLayerView,
    standard: Option<signex_types::designator::DesignatorStandard>,
) -> PcbSnapshot {
    let mut snapshot =
        PcbSnapshot::from_board_with_view(carried, view).with_designator_standard(standard);
    snapshot.paint = snapshot.paint.with_board_dimmed(false);
    snapshot
}
