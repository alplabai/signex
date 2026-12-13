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
        SelectedKind::SymbolRefField | SelectedKind::SymbolValField => SelectionFilter::Parameters,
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
        let path = self.footprint_key_target()?;
        let row = LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::ContextMenuAction(action)),
        };
        Some(self.update(Message::Library(row)))
    }

    pub(crate) fn handle_selection_request(
        &mut self,
        request: selection_request::SelectionRequest,
    ) -> Task<Message> {
        let task = self.apply_selection_request(request);
        // A click or a box does not end in `finish_update`, so the label's
        // Net Class picker follows the new selection here (#3395).
        self.sync_label_class_pick();
        task
    }

    fn apply_selection_request(
        &mut self,
        request: selection_request::SelectionRequest,
    ) -> Task<Message> {
        match request {
            selection_request::SelectionRequest::SelectAll => {
                if let Some(task) = self.run_footprint_selection_row(FpAction::SelectAllPads) {
                    return task;
                }
                // A board selects its own items (#2361).
                if !self.select_all_on_pcb()
                    && let Some(snapshot) = self.active_render_snapshot()
                {
                    let items = all_selectable_items(snapshot);
                    self.replace_selection(items);
                }
            }
            selection_request::SelectionRequest::ClearAll => {
                if let Some(task) = self.run_footprint_selection_row(FpAction::DeselectAll) {
                    return task;
                }
                self.replace_selection(Vec::new());
            }
            selection_request::SelectionRequest::StoreSlot { slot } => {
                let selected = self.interaction_state.canvas.selected.clone();
                if let Some(selection_slot) = self.interaction_state.selection_slots.get_mut(slot) {
                    *selection_slot = selected;
                }
            }
            selection_request::SelectionRequest::RecallSlot { slot } => {
                if let Some(snapshot) = self.active_render_snapshot() {
                    let recalled = self
                        .interaction_state
                        .selection_slots
                        .get(slot)
                        .map(|items| valid_selection_items(snapshot, items))
                        .unwrap_or_default();
                    self.interaction_state.clicked_pin = None;
                    self.replace_selection(recalled);
                }
            }
            selection_request::SelectionRequest::HitAt { world_x, world_y } => {
                // A union's name tab selects the union (mockup row 158).
                if self.select_union_at_tab(world_x, world_y) {
                    return Task::none();
                }
                if let Some(snapshot) = self.active_render_snapshot() {
                    // The hover hit index: a click reuses it (#3744).
                    let hit = self.interaction_state.active_canvas().hit_item_at(
                        world_x,
                        world_y,
                        self.active_wire_widths(),
                        self.active_class_revision(),
                    );
                    let filters = &self.interaction_state.selection_filters;
                    let hit = hit.filter(|h| passes_filter(h, snapshot, filters));
                    let at = signex_types::schematic::Point::new(world_x, world_y);
                    let clicked_pin = hit.and_then(|h| {
                        let sheet = self.document_state.active_path.as_deref()?;
                        self.pin_under(sheet, &h, at)
                            .map(|pin| crate::app::state::ClickedPin {
                                sheet: sheet.to_path_buf(),
                                placement: self.shown_placement(sheet),
                                symbol: h.uuid,
                                pin,
                            })
                    });
                    if clicked_pin.is_some() {
                        // A pin click opens the Pins section; the user can
                        // collapse it again and that stands until the next
                        // pin click.
                        self.document_view
                            .panel_ctx
                            .collapsed_sections
                            .remove(crate::panels::PINS_SECTION_KEY);
                    }
                    self.interaction_state.clicked_pin = clicked_pin;
                    self.interaction_state.active_canvas_mut().selected = hit.into_iter().collect();
                    // A member brings its whole union along (mockup row 158).
                    self.expand_selection_to_unions();
                    self.interaction_state
                        .active_canvas_mut()
                        .clear_overlay_cache();
                    self.update_selection_info();
                    // The Pins rows and a wire's Net Name read the project net
                    // index. A cold index is built now, and the rows refresh
                    // when it lands (`refresh_pin_rows`).
                    use signex_types::schematic::SelectedKind as K;
                    if hit.is_some_and(|h| matches!(h.kind, K::Symbol | K::Wire | K::Bus)) {
                        return self.warm_net_index_for_pin_rows();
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
                if let Some(snapshot) = self.active_render_snapshot() {
                    let rect = signex_types::schematic::Aabb::new(x1, y1, x2, y2);
                    let filters = self.interaction_state.selection_filters.clone();
                    let mode = crate::schematic_runtime::hit_test::SelectionMode::for_box_drag(
                        direction,
                        self.ui_state.drag_direction_select,
                        self.ui_state.selection_mode,
                    );
                    self.interaction_state.active_canvas_mut().selected =
                        crate::schematic_runtime::hit_test::hit_test_rect_mode(
                            snapshot,
                            &self.interaction_state.active_canvas().designators,
                            &rect,
                            mode,
                            self.active_wire_widths(),
                        )
                        .into_iter()
                        .filter(|h| passes_filter(h, snapshot, &filters))
                        .collect();
                    self.interaction_state.clicked_pin = None;
                    // A boxed member brings its whole union along (#2745).
                    self.expand_selection_to_unions();
                    self.interaction_state
                        .active_canvas_mut()
                        .clear_overlay_cache();
                    self.update_selection_info();
                }
            }
            selection_request::SelectionRequest::SelectConnected { seed } => {
                if let Some(snapshot) = self.active_render_snapshot() {
                    let connected = signex_net::connected_net_items(snapshot, seed);
                    self.interaction_state.active_canvas_mut().selected = connected;
                    self.expand_selection_to_unions();
                    self.interaction_state
                        .active_canvas_mut()
                        .clear_overlay_cache();
                    self.update_selection_info();
                }
            }
            selection_request::SelectionRequest::ConnectionItemAtCursorRequested => {
                self.select_connection_item_at_cursor();
            }
            selection_request::SelectionRequest::FindSimilar(msg) => {
                return self.handle_find_similar_message(msg);
            }
            selection_request::SelectionRequest::DragKeepingConnections => {
                self.arm_drag_keeping_connections();
            }
            selection_request::SelectionRequest::CycleMode => return self.cycle_selection_mode(),
            selection_request::SelectionRequest::LassoCommit => {
                return self.commit_lasso_or_polyline();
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

    /// Enter key: commit whichever multi-click buffer is armed (polyline
    /// drawing or lasso polygon), then fall through to opening a selected
    /// child sheet.
    fn commit_lasso_or_polyline(&mut self) -> Task<Message> {
        // Altium-style single terminator — Enter commits
        // whichever multi-click buffer is currently armed:
        //   - Lasso: selects inside the polygon.
        //   - Polyline (Tool::Polyline): writes a SchDrawing.
        //   - Arc (Tool::Arc): arms need 3 clicks regardless.
        if self.interaction_state.current_tool == Tool::Polyline
            && self.interaction_state.polyline_points.len() >= 2
        {
            self.commit_polyline();
            let canvas = self.interaction_state.active_canvas_mut();
            canvas.polyline_points.clear();
            canvas.clear_overlay_cache();
            return Task::none();
        }
        if let Some(pts) = self.ui_state.lasso_polygon.take()
            && pts.len() >= 3
            && let Some(snapshot) = self.active_render_snapshot()
        {
            let poly: Vec<(f64, f64)> = pts.iter().map(|p| (p.x, p.y)).collect();
            let filters = self.interaction_state.selection_filters.clone();
            self.interaction_state.active_canvas_mut().selected =
                crate::schematic_runtime::hit_test::hit_test_polygon(snapshot, &poly)
                    .into_iter()
                    .filter(|h| passes_filter(h, snapshot, &filters))
                    .collect();
            self.expand_selection_to_unions();
            self.update_selection_info();
        }
        self.sync_lasso_polygon_to_canvas();
        self.open_selected_child_sheet().unwrap_or_else(Task::none)
    }

    /// Select the connection item under the cursor alone; the Messages panel
    /// says so when the cursor is off the sheet or over nothing of that kind.
    fn select_connection_item_at_cursor(&mut self) {
        const LABEL: &str = "Select node / connection item";
        let Some((x, y)) = self.cursor_world_now() else {
            crate::diagnostics::log_info(format!("{LABEL}: the cursor is not on this sheet"));
            return;
        };
        let Some(snapshot) = self.active_render_snapshot() else {
            crate::diagnostics::log_info(format!("{LABEL}: no schematic sheet is shown"));
            return;
        };
        // Topmost first, so a drawing or a filtered-out item over a wire does
        // not hide it. A sheet pin is left out: it joins nets across sheets
        // and `connected_net_items` does not expand it.
        let hit = crate::schematic_runtime::hit_test::hit_test_all_styled(
            snapshot,
            &self.interaction_state.active_canvas().designators,
            x,
            y,
            self.active_wire_widths(),
        )
        .into_iter()
        .find(|h| {
            signex_net::is_connection_kind(h.kind)
                && passes_filter(h, snapshot, &self.interaction_state.selection_filters)
        });
        match hit {
            Some(item) => {
                self.interaction_state.clicked_pin = None;
                self.replace_selection(vec![item]);
            }
            None => crate::diagnostics::log_info(format!(
                "{LABEL}: no wire, bus, junction or label under the cursor"
            )),
        }
    }

    /// Cycle the rubber-band selection mode (Shift+S).
    fn cycle_selection_mode(&mut self) -> Task<Message> {
        use crate::schematic_runtime::hit_test::SelectionMode;
        self.ui_state.selection_mode = match self.ui_state.selection_mode {
            SelectionMode::Inside => SelectionMode::Touching,
            SelectionMode::Touching => SelectionMode::Inside,
            SelectionMode::Single => SelectionMode::Inside,
        };
        crate::diagnostics::log_info(format!(
            "Selection mode: {:?}",
            self.ui_state.selection_mode
        ));
        if self.ui_state.drag_direction_select {
            crate::diagnostics::log_info(
                "Select by drag direction is on: the drag direction decides box selection \
                 (Preferences > Editing turns it off)",
            );
        }
        Task::none()
    }
}
