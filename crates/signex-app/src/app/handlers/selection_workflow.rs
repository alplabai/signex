use iced::Task;

use super::super::*;
use crate::active_bar::SelectionFilter;
use crate::library::editor::footprint::FootprintContextAction as FpAction;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// Return `true` iff the currently active filter set allows selecting the
/// given hit. When no filters are active (empty set), selection is blocked
/// entirely — that matches the Altium "unselect all categories" behaviour.
pub(crate) fn passes_filter(
    item: &signex_types::schematic::SelectedItem,
    snapshot: &crate::schematic_runtime::SchematicRenderSnapshot,
    filters: &std::collections::HashSet<SelectionFilter>,
) -> bool {
    use signex_types::schematic::SelectedKind;
    let is_power = matches!(item.kind, SelectedKind::Symbol)
        && snapshot
            .symbols
            .iter()
            .find(|s| s.uuid == item.uuid)
            .is_some_and(|s| s.is_power);
    filters.contains(&selection_filter_of(item.kind, is_power))
}

/// The Selection Filter kind of a pick: the one rule a click, a box, the
/// hover pick and the filter panels' counts share. `is_power` says whether
/// a symbol is a power port.
pub(crate) fn selection_filter_of(
    kind: signex_types::schematic::SelectedKind,
    is_power: bool,
) -> SelectionFilter {
    use signex_types::schematic::SelectedKind;
    match kind {
        SelectedKind::Symbol if is_power => SelectionFilter::PowerPorts,
        SelectedKind::Symbol => SelectionFilter::Components,
        SelectedKind::Wire => SelectionFilter::Wires,
        SelectedKind::Bus | SelectedKind::BusEntry => SelectionFilter::Buses,
        SelectedKind::ChildSheet | SelectedKind::SheetPin => SelectionFilter::SheetSymbols,
        SelectedKind::Label => SelectionFilter::NetLabels,
        SelectedKind::TextNote => SelectionFilter::Texts,
        SelectedKind::SymbolRefField
        | SelectedKind::SymbolValField
        | SelectedKind::SymbolParamField => SelectionFilter::Parameters,
        SelectedKind::Drawing => SelectionFilter::DrawingObjects,
        SelectedKind::Junction
        | SelectedKind::NoConnect
        | SelectedKind::NoErcDirective
        | SelectedKind::Directive
        | SelectedKind::HarnessConnector
        | SelectedKind::HarnessEntry
        | SelectedKind::HarnessWire => SelectionFilter::Other,
    }
}

/// How many objects of each Selection Filter kind the sheet holds: every
/// selectable item, each symbol's designator and value fields with them,
/// as a recalled selection counts them (`valid_selection_items`).
pub(crate) fn selection_filter_counts(
    snapshot: &crate::schematic_runtime::SchematicRenderSnapshot,
) -> crate::panels::KindCounts<SelectionFilter> {
    use signex_types::schematic::SelectedKind;
    let power: std::collections::HashSet<uuid::Uuid> = snapshot
        .symbols
        .iter()
        .filter(|s| s.is_power)
        .map(|s| s.uuid)
        .collect();
    let kinds = all_selectable_items(snapshot).into_iter().flat_map(|item| {
        let fields = if matches!(item.kind, SelectedKind::Symbol) {
            2
        } else {
            0
        };
        let kind = selection_filter_of(item.kind, power.contains(&item.uuid));
        std::iter::once(kind).chain(std::iter::repeat_n(SelectionFilter::Parameters, fields))
    });
    crate::panels::KindCounts::of(kinds)
}

fn all_selectable_items(
    snapshot: &crate::schematic_runtime::SchematicRenderSnapshot,
) -> Vec<signex_types::schematic::SelectedItem> {
    use signex_types::schematic::{SelectedItem, SelectedKind};

    let mut items = Vec::new();
    for symbol in &snapshot.symbols {
        items.push(SelectedItem::new(symbol.uuid, SelectedKind::Symbol));
    }
    for wire in &snapshot.wires {
        items.push(SelectedItem::new(wire.uuid, SelectedKind::Wire));
    }
    for bus in &snapshot.buses {
        items.push(SelectedItem::new(bus.uuid, SelectedKind::Bus));
    }
    for label in &snapshot.labels {
        items.push(SelectedItem::new(label.uuid, SelectedKind::Label));
    }
    for junction in &snapshot.junctions {
        items.push(SelectedItem::new(junction.uuid, SelectedKind::Junction));
    }
    for no_connect in &snapshot.no_connects {
        items.push(SelectedItem::new(no_connect.uuid, SelectedKind::NoConnect));
    }
    for directive in &snapshot.no_erc_directives {
        items.push(SelectedItem::new(
            directive.uuid,
            SelectedKind::NoErcDirective,
        ));
    }
    for directive in &snapshot.directives {
        items.push(SelectedItem::new(directive.uuid(), SelectedKind::Directive));
    }
    for text_note in &snapshot.text_notes {
        items.push(SelectedItem::new(text_note.uuid, SelectedKind::TextNote));
    }
    for child_sheet in &snapshot.child_sheets {
        items.push(SelectedItem::new(
            child_sheet.uuid,
            SelectedKind::ChildSheet,
        ));
        for sheet_pin in &child_sheet.pins {
            items.push(SelectedItem::new(sheet_pin.uuid, SelectedKind::SheetPin));
        }
    }
    for bus_entry in &snapshot.bus_entries {
        items.push(SelectedItem::new(bus_entry.uuid, SelectedKind::BusEntry));
    }
    for drawing in &snapshot.drawings {
        let uuid = drawing.uuid();
        items.push(SelectedItem::new(uuid, SelectedKind::Drawing));
    }
    // #1280: harness connectors, their entries and harness wires.
    for connector in &snapshot.harness.connectors {
        items.push(SelectedItem::new(
            connector.uuid,
            SelectedKind::HarnessConnector,
        ));
        for entry in &connector.entries {
            items.push(SelectedItem::new(entry.uuid, SelectedKind::HarnessEntry));
        }
    }
    for wire in &snapshot.harness.wires {
        items.push(SelectedItem::new(wire.uuid, SelectedKind::HarnessWire));
    }

    items
}

fn valid_selection_items(
    snapshot: &crate::schematic_runtime::SchematicRenderSnapshot,
    items: &[signex_types::schematic::SelectedItem],
) -> Vec<signex_types::schematic::SelectedItem> {
    use signex_types::schematic::SelectedKind;

    // A part's parameter texts (#4070) are selected by their own ids.
    let parameter_texts = (snapshot.symbols.iter())
        .flat_map(|s| s.field_texts.iter())
        .map(|t| {
            signex_types::schematic::SelectedItem::new(t.uuid, SelectedKind::SymbolParamField)
        });
    let valid_items: std::collections::HashSet<_> = all_selectable_items(snapshot)
        .into_iter()
        .flat_map(|item| match item.kind {
            SelectedKind::Symbol => vec![
                item,
                signex_types::schematic::SelectedItem::new(item.uuid, SelectedKind::SymbolRefField),
                signex_types::schematic::SelectedItem::new(item.uuid, SelectedKind::SymbolValField),
            ],
            _ => vec![item],
        })
        .chain(parameter_texts)
        .collect();

    items
        .iter()
        .copied()
        .filter(|item| valid_items.contains(item))
        .collect()
}

impl Signex {
    /// On a footprint editor tab, Select All and Deselect All run the
    /// footprint canvas menu's row of the same name, so the key the row
    /// shows does what the row does (#3233). So does a board in sketch mode,
    /// whose hidden items no key may select (#3246). `None` on any other tab.
    fn run_footprint_selection_row(&mut self, action: FpAction) -> Option<Task<Message>> {
        run_footprint_selection_row(self, action)
    }

    pub(crate) fn handle_selection_request(
        &mut self,
        request: selection_request::SelectionRequest,
    ) -> Task<Message> {
        handle_selection_request(self, request)
    }

    fn apply_selection_request(
        &mut self,
        request: selection_request::SelectionRequest,
    ) -> Task<Message> {
        apply_selection_request(self, request)
    }

    /// Enter key: commit whichever multi-click buffer is armed (polyline
    /// drawing or lasso polygon), then fall through to opening a selected
    /// child sheet.
    fn commit_lasso_or_polyline(&mut self) -> Task<Message> {
        commit_lasso_or_polyline(self)
    }

    /// Select the connection item under the cursor alone; the Messages panel
    /// says so when the cursor is off the sheet or over nothing of that kind.
    fn select_connection_item_at_cursor(&mut self) {
        select_connection_item_at_cursor(self)
    }

    /// Cycle the rubber-band selection mode (Shift+S).
    fn cycle_selection_mode(&mut self) -> Task<Message> {
        cycle_selection_mode(self)
    }
}

fn run_footprint_selection_row(app: &mut Signex, action: FpAction) -> Option<Task<Message>> {
    let path = app.footprint_key_target()?;
    let row = LibraryMessage::PrimitiveEditorEvent {
        path,
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::ContextMenuAction(action)),
    };
    Some(app.update(Message::Library(row)))
}

fn handle_selection_request(
    app: &mut Signex,
    request: selection_request::SelectionRequest,
) -> Task<Message> {
    let task = app.apply_selection_request(request);
    // A click or a box does not end in `finish_update`, so the label's
    // Net Class picker follows the new selection here (#3395).
    app.sync_label_class_pick();
    task
}

fn apply_selection_request(
    app: &mut Signex,
    request: selection_request::SelectionRequest,
) -> Task<Message> {
    match request {
        selection_request::SelectionRequest::SelectAll => {
            if let Some(task) = app.run_footprint_selection_row(FpAction::SelectAllPads) {
                return task;
            }
            // A board selects its own items (#2361).
            if !app.select_all_on_pcb()
                && let Some(snapshot) = app.active_render_snapshot()
            {
                let items = all_selectable_items(snapshot);
                app.replace_selection(items);
            }
        }
        selection_request::SelectionRequest::ClearAll => {
            if let Some(task) = app.run_footprint_selection_row(FpAction::DeselectAll) {
                return task;
            }
            app.replace_selection(Vec::new());
        }
        selection_request::SelectionRequest::StoreSlot { slot } => {
            let selected = app.interaction_state.canvas.selected.clone();
            if let Some(selection_slot) = app.interaction_state.selection_slots.get_mut(slot) {
                *selection_slot = selected;
            }
        }
        selection_request::SelectionRequest::RecallSlot { slot } => {
            if let Some(snapshot) = app.active_render_snapshot() {
                let recalled = app
                    .interaction_state
                    .selection_slots
                    .get(slot)
                    .map(|items| valid_selection_items(snapshot, items))
                    .unwrap_or_default();
                app.interaction_state.clicked_pin = None;
                app.replace_selection(recalled);
            }
        }
        selection_request::SelectionRequest::HitAt { world_x, world_y } => {
            // A union's name tab selects the union (mockup row 158).
            if app.select_union_at_tab(world_x, world_y) {
                return Task::none();
            }
            if let Some(snapshot) = app.active_render_snapshot() {
                // The hover hit index: a click reuses it (#3744).
                let hit = app.interaction_state.active_canvas().hit_item_at(
                    world_x,
                    world_y,
                    app.active_wire_widths(),
                    app.active_class_revision(),
                );
                let filters = &app.interaction_state.selection_filters;
                let hit = hit.filter(|h| passes_filter(h, snapshot, filters));
                let at = signex_types::schematic::Point::new(world_x, world_y);
                let clicked_pin = hit.and_then(|h| {
                    let sheet = app.document_state.active_path.as_deref()?;
                    app.pin_under(sheet, &h, at)
                        .map(|pin| crate::app::state::ClickedPin {
                            sheet: sheet.to_path_buf(),
                            placement: app.shown_placement(sheet),
                            symbol: h.uuid,
                            pin,
                        })
                });
                if clicked_pin.is_some() {
                    // A pin click opens the Pins section; the user can
                    // collapse it again and that stands until the next
                    // pin click.
                    app.document_view
                        .panel_ctx
                        .collapsed_sections
                        .remove(crate::panels::PINS_SECTION_KEY);
                }
                app.interaction_state.clicked_pin = clicked_pin;
                app.interaction_state.active_canvas_mut().selected = hit.into_iter().collect();
                // A member brings its whole union along (mockup row 158).
                app.expand_selection_to_unions();
                app.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
                app.update_selection_info();
                // The Pins rows and a wire's Net Name read the project net
                // index. A cold index is built now, and the rows refresh
                // when it lands (`refresh_pin_rows`).
                use signex_types::schematic::SelectedKind as K;
                if hit.is_some_and(|h| matches!(h.kind, K::Symbol | K::Wire | K::Bus)) {
                    return app.warm_net_index_for_pin_rows();
                }
            }
        }
        selection_request::SelectionRequest::BoxSelect {
            x1,
            y1,
            x2,
            y2,
            direction,
        } => {
            if let Some(snapshot) = app.active_render_snapshot() {
                let rect = signex_types::schematic::Aabb::new(x1, y1, x2, y2);
                let filters = app.interaction_state.selection_filters.clone();
                let mode = crate::schematic_runtime::hit_test::SelectionMode::for_box_drag(
                    direction,
                    app.ui_state.drag_direction_select,
                    app.ui_state.selection_mode,
                );
                app.interaction_state.active_canvas_mut().selected =
                    crate::schematic_runtime::hit_test::hit_test_rect_mode(
                        snapshot,
                        &app.interaction_state.active_canvas().designators,
                        &rect,
                        mode,
                        app.active_wire_widths(),
                    )
                    .into_iter()
                    .filter(|h| passes_filter(h, snapshot, &filters))
                    .collect();
                app.interaction_state.clicked_pin = None;
                // A boxed member brings its whole union along (#2745).
                app.expand_selection_to_unions();
                app.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
                app.update_selection_info();
            }
        }
        selection_request::SelectionRequest::SelectConnected { seed } => {
            if let Some(snapshot) = app.active_render_snapshot() {
                let connected = signex_net::connected_net_items(snapshot, seed);
                app.interaction_state.active_canvas_mut().selected = connected;
                app.expand_selection_to_unions();
                app.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
                app.update_selection_info();
            }
        }
        selection_request::SelectionRequest::ConnectionItemAtCursorRequested => {
            app.select_connection_item_at_cursor();
        }
        selection_request::SelectionRequest::FindSimilar(msg) => {
            return app.handle_find_similar_message(msg);
        }
        selection_request::SelectionRequest::DragKeepingConnections => {
            app.arm_drag_keeping_connections();
        }
        selection_request::SelectionRequest::CycleMode => return app.cycle_selection_mode(),
        selection_request::SelectionRequest::LassoCommit => {
            return app.commit_lasso_or_polyline();
        }
        selection_request::SelectionRequest::ArmDrag => {
            // Placeholder — full immediate-drag requires shared state
            // across CanvasSlot and CanvasState (which are updated
            // in different phases). Deferred; for now the user can still
            // drag by clicking a selected item in the standard way.
            crate::diagnostics::log_info(
                "Active Bar 'Drag' is deferred — click a selected item to drag",
            );
        }
    }

    Task::none()
}

fn commit_lasso_or_polyline(app: &mut Signex) -> Task<Message> {
    // One terminator for every buffer — Enter commits
    // whichever multi-click buffer is currently armed:
    //   - Lasso: selects inside the polygon.
    //   - Polyline (Tool::Polyline): writes a SchDrawing.
    //   - Arc (Tool::Arc): arms need 3 clicks regardless.
    if app.interaction_state.current_tool == Tool::Polyline
        && app.interaction_state.polyline_points.len() >= 2
    {
        app.commit_polyline();
        let canvas = app.interaction_state.active_canvas_mut();
        canvas.polyline_points.clear();
        canvas.clear_overlay_cache();
        return Task::none();
    }
    if let Some(pts) = app.ui_state.lasso_polygon.take()
        && pts.len() >= 3
        && let Some(snapshot) = app.active_render_snapshot()
    {
        let poly: Vec<(f64, f64)> = pts.iter().map(|p| (p.x, p.y)).collect();
        let filters = app.interaction_state.selection_filters.clone();
        app.interaction_state.active_canvas_mut().selected =
            crate::schematic_runtime::hit_test::hit_test_polygon(snapshot, &poly)
                .into_iter()
                .filter(|h| passes_filter(h, snapshot, &filters))
                .collect();
        app.expand_selection_to_unions();
        app.update_selection_info();
    }
    app.sync_lasso_polygon_to_canvas();
    app.open_selected_child_sheet().unwrap_or_else(Task::none)
}

fn select_connection_item_at_cursor(app: &mut Signex) {
    const LABEL: &str = "Select node / connection item";
    let Some((x, y)) = app.cursor_world_now() else {
        crate::diagnostics::log_info(format!("{LABEL}: the cursor is not on this sheet"));
        return;
    };
    let Some(snapshot) = app.active_render_snapshot() else {
        crate::diagnostics::log_info(format!("{LABEL}: no schematic sheet is shown"));
        return;
    };
    // Topmost first, so a drawing or a filtered-out item over a wire does
    // not hide it. A sheet pin is left out: it joins nets across sheets
    // and `connected_net_items` does not expand it.
    let hit = crate::schematic_runtime::hit_test::hit_test_all_styled(
        snapshot,
        &app.interaction_state.active_canvas().designators,
        x,
        y,
        app.active_wire_widths(),
    )
    .into_iter()
    .find(|h| {
        signex_net::is_connection_kind(h.kind)
            && passes_filter(h, snapshot, &app.interaction_state.selection_filters)
    });
    match hit {
        Some(item) => {
            app.interaction_state.clicked_pin = None;
            app.replace_selection(vec![item]);
        }
        None => crate::diagnostics::log_info(format!(
            "{LABEL}: no wire, bus, junction or label under the cursor"
        )),
    }
}

fn cycle_selection_mode(app: &mut Signex) -> Task<Message> {
    use crate::schematic_runtime::hit_test::SelectionMode;
    app.ui_state.selection_mode = match app.ui_state.selection_mode {
        SelectionMode::Inside => SelectionMode::Touching,
        SelectionMode::Touching => SelectionMode::Inside,
        SelectionMode::Single => SelectionMode::Inside,
    };
    crate::diagnostics::log_info(format!("Selection mode: {:?}", app.ui_state.selection_mode));
    if app.ui_state.drag_direction_select {
        crate::diagnostics::log_info(
            "Select by drag direction is on: the drag direction decides box selection \
                 (Preferences > Editing turns it off)",
        );
    }
    Task::none()
}
