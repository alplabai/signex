//! PCB canvas hover and selection (#2191). Read-only: nothing here edits
//! the board; a drag or Move is handed to `pcb_placement` (#2240). The
//! index and the selection live in `InteractionState::pcb_selection`.

use iced::Task;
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
        match msg {
            PcbCanvasMsg::PointerMoved {
                at,
                zoom_pct,
                tolerance_mm,
            } => {
                if self.with_pcb_selection(|sel, board| sel.hover_at(board, at, tolerance_mm))
                    == Some(true)
                {
                    self.refresh_pcb_highlight();
                }
                self.pcb_move_followed(at);
                self.pcb_paste_followed(at);
                self.pcb_place_followed(at);
                self.board_tool_followed(at);
                self.board_measure_followed(at);
                // The status readout follows the pointer as before.
                self.update(Message::CanvasEvent(CanvasEvent::CursorAt {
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
                if self.board_measure_clicked(at, tolerance_mm) {
                    return self.close_context_menu_on_press();
                }
                if let Some(arranged) = self.pcb_arrange_box_clicked(at) {
                    return Task::batch([arranged, self.close_context_menu_on_press()]);
                }
                if self.pcb_guide_place_clicked(at) || self.pcb_origin_place_clicked(at) {
                    return self.close_context_menu_on_press();
                }
                if let Some(placed) = self.board_tool_click(at) {
                    return Task::batch([placed, self.close_context_menu_on_press()]);
                }
                if self.pcb_place_clicked(at)
                    || self.pcb_paste_clicked(at)
                    || self.pcb_move_clicked(at, tolerance_mm)
                    || self.pcb_net_pick_clicked(at, tolerance_mm)
                {
                    return self.close_context_menu_on_press();
                }
                // A plain click on a room handle keeps the room selected:
                // the handle is drawn over what lies under it (#2693).
                if mode == pcb_geom::ClickMode::Replace
                    && self.room_handle_at(at, tolerance_mm).is_some()
                {
                    return self.close_context_menu_on_press();
                }
                if self.with_pcb_selection(|sel, board| sel.click(board, at, tolerance_mm, mode))
                    == Some(true)
                {
                    self.refresh_pcb_highlight();
                }
                self.close_context_menu_on_press()
            }
            PcbCanvasMsg::DoubleClicked { at, tolerance_mm } => {
                // A double-click on a room's corner handle removes the
                // corner (#2693).
                if self.room_corner_double_clicked(at, tolerance_mm) {
                    return self.close_context_menu_on_press();
                }
                // The second click lands as a click; a shape with three
                // corners then closes, as a right-click closes it, and a
                // baseline, datum or leader dimension is placed (#2906).
                let click = PcbCanvasMsg::Clicked {
                    at,
                    tolerance_mm,
                    mode: pcb_geom::ClickMode::Replace,
                };
                let task = self.dispatch_pcb_canvas_message(click);
                if self.close_board_region() || self.finish_listed_dimension() {
                    self.refresh_pcb_highlight();
                }
                task
            }
            PcbCanvasMsg::BoxSelected {
                from,
                to,
                mode,
                view_rotation_deg,
            } => {
                let changed = self.with_pcb_selection(|sel, board| {
                    sel.box_select(board, from, to, mode, view_rotation_deg)
                });
                if changed == Some(true) {
                    self.refresh_pcb_highlight();
                }
                self.close_context_menu_on_press()
            }
            PcbCanvasMsg::FootprintDragged {
                from,
                to,
                tolerance_mm,
                leaves_tracks,
            } => {
                self.pcb_footprints_dragged(from, to, tolerance_mm, leaves_tracks);
                Task::none()
            }
            PcbCanvasMsg::FootprintDropped { from, to } => {
                self.pcb_footprints_dropped(from, to);
                Task::none()
            }
            PcbCanvasMsg::FootprintDragCancelled => {
                // The press that discarded the drag also closes a menu.
                self.end_pcb_carry();
                self.close_context_menu_on_press()
            }
        }
    }

    /// The canvas captures the left press, so the app-wide listener that
    /// closes an open context menu on it never sees one over the board.
    fn close_context_menu_on_press(&mut self) -> Task<Message> {
        self.update(Message::ContextMenu(ContextMenuMsg::Close))
    }

    /// Esc on a board: drop the selection, the hover, a box in progress and
    /// a drag or Move in progress.
    pub(crate) fn clear_pcb_selection(&mut self) {
        // A placement tool steps back first: its shape, then the tool; so
        // does Measure: its first point, then the tool (#2403).
        if self.step_back_board_tool() || self.step_back_board_measure() {
            return;
        }
        // A highlighted net goes with the selection (#2403).
        let unlit = self.clear_board_net_highlight();
        self.interaction_state.pcb_canvas.cancel_marquee();
        // Esc also ends a Properties net pick (#2355).
        self.interaction_state.pcb_primitive.net_pick = None;
        // And a guide armed by the panel's Place (#2374).
        self.interaction_state.pcb_guide_place = None;
        // And Edit ▸ Origin ▸ Set waiting for its click (2026-11-18).
        self.interaction_state.pcb_origin_place = None;
        // And Arrange in Box waiting for its corners (#2409).
        self.interaction_state.pcb_arrange_box = None;
        // And a room handle drag (#2693).
        let reshaping = self.interaction_state.pcb_room_corner_drag.take().is_some();
        let carried = self.has_own_pcb_carry();
        if carried {
            self.interaction_state.pcb_carry = None;
            self.ui_state.command_replay.drop_pending_move();
        }
        if self.interaction_state.pcb_selection.clear() || carried || unlit || reshaping {
            self.refresh_pcb_highlight();
        }
    }

    /// The board in view changed: repaint the highlight. The index itself
    /// is keyed on the board revision, so it does not depend on this call.
    pub(crate) fn note_pcb_board_changed(&mut self) {
        if self.active_pcb().is_none() {
            self.interaction_state.pcb_selection.sync(None, 0);
        }
        // Build the index now: a refused pad is reported to the Messages
        // panel once per board revision, not only when the pointer moves.
        self.with_pcb_selection(|sel, board| sel.build_index(board));
        self.refresh_pcb_highlight();
    }

    /// Run `f` on the selection state and the active board, after aligning
    /// the state with that board's document and revision. What the index
    /// build left out is reported to the Messages panel.
    pub(crate) fn with_pcb_selection<R>(
        &mut self,
        f: impl FnOnce(&mut PcbSelectionState, &PcbBoard) -> R,
    ) -> Option<R> {
        let docs = &self.document_state;
        let tab = docs.tabs.get(docs.active_tab)?;
        let board = docs.tab_board_engine(docs.active_tab)?.board();
        let revision = docs.pcb_revisions.get(&tab.path).copied().unwrap_or(0);
        let selection = &mut self.interaction_state.pcb_selection;
        selection.sync(Some(tab.path.as_path()), revision);
        selection.set_view(
            self.ui_state
                .pcb_layer_views
                .get(&tab.path)
                .unwrap_or(&Default::default()),
        );
        selection.set_filter(&self.ui_state.pcb_pick_filter);
        let out = f(selection, board);
        for line in selection.take_report() {
            crate::diagnostics::log_warning(line);
        }
        Some(out)
    }

    /// Select exactly `items` on the board in view (a DRC violation's
    /// items, #2222); those on a hidden layer are left out and counted in
    /// the Messages panel.
    pub(crate) fn select_pcb_items(&mut self, items: &[pcb_geom::ItemRef]) {
        let Some(done) = self.with_pcb_selection(|sel, board| sel.select_items(board, items))
        else {
            return;
        };
        if done.hidden > 0 {
            crate::diagnostics::log_warning(
                t!(self.ui_state.i18n, ids::DRC_PICK_HIDDEN, "count" => done.hidden).into_string(),
            );
        }
        if done.changed {
            self.refresh_pcb_highlight();
        }
    }

    /// Hand the canvas the copper to paint for the current selection, the
    /// preview of a drag or Move, and what a press grabs to drag (#2240).
    pub(crate) fn refresh_pcb_highlight(&mut self) {
        // A highlight, route, drag or placement that starts or ends changes
        // the nets the board keeps bright (#2514): the board is drawn again,
        // and that comes back here with the scene in step.
        if self.sync_board_net_focus() {
            return;
        }
        // The leg on the pointer is routed here, once per change, not per
        // repaint (#2389).
        self.update_router_preview();
        let carry = self
            .interaction_state
            .pcb_carry
            .clone()
            .filter(|_| self.has_own_pcb_carry());
        let painted = self.with_pcb_selection(|sel, board| sel.paint(board, carry.as_ref()));
        let (mut highlight, grab) = painted.unwrap_or_default();
        // The highlighted net and the Measure ruler (#2403).
        highlight.net = self.board_net_shapes();
        highlight.measure = self.board_measure_line();
        highlight.blocked = self.router_blocked_shapes();
        // The routing page's clearance boundary and length gauge (#3497).
        highlight.clearance = self.router_clearance_shapes();
        highlight.gauge = self.router_length_gauge();
        let part = self.pcb_part_ghost(carry.as_ref());
        // A route or track run being drawn is drawn whole, never dimmed.
        let whole = part.is_none() && self.is_routing_board_track();
        let ghost = part.or_else(|| self.board_tool_ghost());
        // A tool, or a Move, paste or part waiting on the cursor, takes
        // every press as a click: never a drag or a box (#2396).
        let tool_armed = self.own_board_tool().is_some() || self.own_board_measure().is_some();
        let clicks_only = tool_armed || carry.as_ref().is_some_and(PcbCarry::waits_for_clicks);
        // #2457: the selected rooms, and the one Place ▸ Room is drawing,
        // stand out on the backdrop.
        let rooms = self.rooms_overlay();
        self.interaction_state.pcb_canvas.set_rooms_overlay(rooms);
        let path = self.active_tab_path().unwrap_or_default();
        let view = self.pcb_layer_view(&path);
        let standard = self.document_state.designator_standard_for(&path);
        let docs = &self.document_state;
        let board = docs
            .tab_board_engine(docs.active_tab)
            .map(|engine| engine.board());
        let interaction = &mut self.interaction_state;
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
        match board {
            Some(board) => {
                sync_drag_preview(canvas, board, &view, standard, ratsnest, carry.as_ref())
            }
            None => canvas.end_drag_preview(),
        }
        // The Properties panel switches between the board and the selection.
        self.sync_pcb_board_summary();
    }

    /// Repaint the selection of every undocked window that shows the board
    /// at `path` over its current geometry: highlight, Move preview and
    /// grab. The window acting now has its state in the main slots and is
    /// painted by [`Self::refresh_pcb_highlight`].
    pub(crate) fn refresh_undocked_pcb_highlights(&mut self, path: &std::path::Path) {
        use crate::app::state::WindowKind;
        let windows: Vec<iced::window::Id> = self
            .interaction_state
            .pcb_selections
            .keys()
            .copied()
            .filter(|id| {
                matches!(
                    self.ui_state.windows.get(id),
                    Some(WindowKind::UndockedTab { path: shown, .. }) if shown == path
                )
            })
            .collect();
        let Some(board) = self.document_state.pcb_board(path) else {
            return;
        };
        let revision = self
            .document_state
            .pcb_revisions
            .get(path)
            .copied()
            .unwrap_or(0);
        let view = self.pcb_layer_view(path);
        let standard = self.document_state.designator_standard_for(path);
        let ghost = self
            .interaction_state
            .pcb_carry
            .as_ref()
            .filter(|c| c.path.as_path() == path && c.window.is_some_and(|w| windows.contains(&w)))
            .and_then(|c| Some((c.window?, self.pcb_part_ghost(Some(c))?)));
        let interaction = &mut self.interaction_state;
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
                sync_drag_preview(canvas, board, &view, standard, ratsnest, carry);
            }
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
/// (#2379). It is computed only when the offset changes.
fn sync_drag_preview(
    canvas: &mut PcbCanvas,
    board: &PcbBoard,
    view: &PcbLayerView,
    standard: Option<signex_types::designator::DesignatorStandard>,
    ratsnest: Option<(&PcbRatsnest, &std::path::Path)>,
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
        let fills = pcb_geom::zone_fills(&rest);
        let mut base = PcbSnapshot::from_board_with_view(&rest, view)
            .with_designator_standard(standard)
            .with_zone_fills(&fills);
        // The board under the carry keeps the nets in focus (#2514).
        if let Some(shown) = canvas.active_renderer_snapshot() {
            base.paint = base.paint.with_focus_of(&shown.paint);
        }
        canvas.begin_drag_preview(carried.clone(), carry.leaves_tracks, following, base);
        canvas.keep_drag_pour_base(rest, fills);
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
                    None => pcb_geom::zone_fills(&after),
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
