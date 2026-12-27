//! What the board counters of a window's status bar show, and the popover
//! one of them opened (#2460). Every number is read from state `update`
//! keeps: the connection counts cached with the ratsnest, the last DRC run,
//! the window's selection and the clock the last tick stored.

use std::path::{Path, PathBuf};

use iced::Element;
use iced::widget::Widget as _;
use signex_renderer::pcb::board_layers;
use signex_types::pcb::PcbBoard;

use super::super::super::super::*;
use crate::status_bar::{
    AnchorBar, BoardPopoverKind, BoardPopoverModel, BoardReadout, ConnectionTally, DrcAge, DrcList,
    DrcTally, DrcUnchecked, GridChoice, LayerChoice, LayerDropdownGroup, LayerList, NetRow,
    SelectedRow, SelectedWhat, SelectionList, UnroutedList, group_layers,
};

/// Rows the Selection and DRC popovers list; the rest are counted.
const POPOVER_ROWS: usize = 50;

/// The keymap commands whose keys the popovers name.
const NEXT_LAYER: &str = "next_layer";
const PREV_LAYER: &str = "prev_layer";
const NEXT_GRID: &str = "next_grid";
const ROUTE: &str = "place_board_route";

impl Signex {
    /// The board `window` shows as a board tab, with its path: the main
    /// window's active board, or an undocked window's own.
    pub(crate) fn status_board_target(
        &self,
        window: iced::window::Id,
    ) -> Option<(PathBuf, &PcbBoard)> {
        status_board_target(self, window)
    }

    /// The board selection of `window`, if it is of the board at `path`.
    fn status_board_selection(
        &self,
        window: iced::window::Id,
        path: &Path,
    ) -> Option<&pcb_geom::Selection> {
        status_board_selection(self, window, path)
    }

    /// The board counters of `window`'s bar; `None` unless it shows a board.
    pub(crate) fn status_board(&self, window: iced::window::Id) -> Option<BoardReadout> {
        status_board(self, window)
    }

    /// What the open popover of `window` lists, if one is open there over a
    /// board.
    pub(crate) fn board_popover_model(
        &self,
        window: iced::window::Id,
    ) -> Option<BoardPopoverModel> {
        board_popover_model(self, window)
    }

    /// The layers the next-layer key steps through: the board's, less the
    /// hidden ones, named and coloured as the Layers panel shows them.
    fn layer_list(&self, path: &Path, board: &PcbBoard) -> LayerList {
        layer_list(self, path, board)
    }

    /// The Layer pill's dropdown: the layers the strip would list, by group.
    fn layer_dropdown(&self, path: &Path, board: &PcbBoard) -> Vec<LayerDropdownGroup> {
        layer_dropdown(self, path, board)
    }

    /// The unrouted connections of the board, most unrouted net first.
    fn unrouted_list(&self, path: &Path, board: &PcbBoard) -> UnroutedList {
        unrouted_list(self, path, board)
    }

    /// The last DRC run of the board: when, the edits since, its violations.
    fn drc_list(&self, path: &Path, board: &PcbBoard) -> DrcList {
        drc_list(self, path, board)
    }

    /// The objects selected on the board in `window`.
    fn selection_list(
        &self,
        window: iced::window::Id,
        path: &Path,
        board: &PcbBoard,
    ) -> SelectionList {
        selection_list(self, window, path, board)
    }

    /// The open board popover of `window`, placed above the segment that
    /// opened it; `None` when none is open there.
    pub(crate) fn board_popover_card(
        &self,
        window: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        board_popover_card(self, window)
    }

    /// Where a layer set card opened from the layer dropdown goes: its left
    /// edge at the dropdown's, its bottom just above the status bar.
    pub(crate) fn layer_set_card_anchor(&self, window: iced::window::Id) -> (f32, f32) {
        layer_set_card_anchor(self, window)
    }

    /// The left edge of the `kind` card, `width` wide, in `window`'s bar.
    fn status_popover_left(
        &self,
        window: iced::window::Id,
        kind: BoardPopoverKind,
        width: f32,
        board: &BoardReadout,
    ) -> f32 {
        status_popover_left(self, window, kind, width, board)
    }
}

fn status_board_target(app: &Signex, window: iced::window::Id) -> Option<(PathBuf, &PcbBoard)> {
    if app.ui_state.main_window_id == Some(window) {
        return Some((app.active_tab_path()?, app.active_pcb()?));
    }
    let path = app.undocked_pcb_path(window)?;
    let board = app.document_state.pcb_board(&path)?;
    Some((path, board))
}

fn status_board_selection<'app>(
    app: &'app Signex,
    window: iced::window::Id,
    path: &Path,
) -> Option<&'app pcb_geom::Selection> {
    let interaction = &app.interaction_state;
    let state = if app.ui_state.main_window_id == Some(window) {
        &interaction.pcb_selection
    } else {
        interaction.pcb_selections.get(&window)?
    };
    (state.document() == Some(path)).then(|| state.selection())
}

fn status_board(app: &Signex, window: iced::window::Id) -> Option<BoardReadout> {
    let (path, _) = app.status_board_target(window)?;
    let revision = app.board_revision(&path);
    let connections = app
        .interaction_state
        .pcb_ratsnest
        .counts_for(&path, revision)
        .map(|counts| ConnectionTally {
            routed: counts.routed(),
            total: counts.total,
            unrouted: counts.unrouted,
        });
    let drc = match app.document_state.pcb_drc.done_for(&path) {
        None => DrcTally::NotRun,
        Some(done) => DrcTally::Ran {
            violations: done.report.violations.len(),
            age: DrcAge::between(
                done.finished_at,
                app.ui_state.board_status.now.unwrap_or(done.finished_at),
            ),
        },
    };
    let selected = app
        .status_board_selection(window, &path)
        .map_or(0, pcb_geom::Selection::len);
    let open = app
        .ui_state
        .board_status
        .popover
        .as_ref()
        .filter(|p| p.window == window)
        .map(|p| p.kind);
    Some(BoardReadout {
        connections,
        drc,
        selected,
        open,
        grid_extra: app.status_grid(window).extra,
    })
}

fn board_popover_model(app: &Signex, window: iced::window::Id) -> Option<BoardPopoverModel> {
    let popover = app.ui_state.board_status.popover.as_ref()?;
    if popover.window != window {
        return None;
    }
    let (path, board) = app.status_board_target(window)?;
    let keymap = &app.ui_state.active_keymap;
    Some(match popover.kind {
        BoardPopoverKind::Layer if !app.shows_pcb_layer_strip() => {
            BoardPopoverModel::LayerDropdown(app.layer_dropdown(&path, board))
        }
        BoardPopoverKind::Layer | BoardPopoverKind::ActiveLayer => {
            BoardPopoverModel::Layer(app.layer_list(&path, board))
        }
        BoardPopoverKind::Grid => {
            let grid = app.status_grid(window);
            let view = app.pcb_layer_view(&path);
            BoardPopoverModel::Grid(GridChoice {
                current_mm: grid.size_mm,
                custom: popover.custom_grid.clone(),
                refused: popover.custom_refused,
                snap: app.ui_state.snap_enabled,
                cycle_key: keymap.shortcut_label_for_id(NEXT_GRID),
                visible: grid.visible,
                // The board's own layer colour, as the layer strip shows.
                track: crate::pcb_canvas::layer_style::painted_layer_colour(
                    &view.paint_of(board),
                    view.active(),
                ),
            })
        }
        BoardPopoverKind::Unrouted => BoardPopoverModel::Unrouted(app.unrouted_list(&path, board)),
        BoardPopoverKind::Drc => BoardPopoverModel::Drc(app.drc_list(&path, board)),
        BoardPopoverKind::Selection => {
            BoardPopoverModel::Selection(app.selection_list(window, &path, board))
        }
    })
}

fn layer_list(app: &Signex, path: &Path, board: &PcbBoard) -> LayerList {
    let view = app.pcb_layer_view(path);
    let i18n = &app.ui_state.i18n;
    let order = board.copper_order();
    let rows = board_layers(&board.layers)
        .into_iter()
        .filter(|layer| !view.is_hidden(*layer))
        .map(|layer| LayerChoice {
            layer,
            name: crate::pcb_canvas::layer_style::layer_name(i18n, &order, layer),
            colour: crate::pcb_canvas::layer_style::painted_layer_colour(view.paint(), layer),
            active: view.active() == layer,
        })
        .collect();
    let keymap = &app.ui_state.active_keymap;
    LayerList {
        rows,
        next_key: keymap.shortcut_label_for_id(NEXT_LAYER),
        prev_key: keymap.shortcut_label_for_id(PREV_LAYER),
    }
}

fn layer_dropdown(app: &Signex, path: &Path, board: &PcbBoard) -> Vec<LayerDropdownGroup> {
    let view = app.pcb_layer_view(path);
    let i18n = &app.ui_state.i18n;
    let active = view.shown_active();
    let order = board.copper_order();
    let used = app.used_layers_for(path, board, &view);
    let rows = crate::app::view::pcb_strip::strip_layers_with(board, &view, used.as_deref())
        .into_iter()
        .map(|layer| LayerChoice {
            layer,
            name: crate::pcb_canvas::layer_style::layer_name(i18n, &order, layer),
            colour: crate::pcb_canvas::layer_style::painted_layer_colour(view.paint(), layer),
            active: active == Some(layer),
        })
        .collect();
    group_layers(rows)
}

fn unrouted_list(app: &Signex, path: &Path, board: &PcbBoard) -> UnroutedList {
    let route_key = app.ui_state.active_keymap.shortcut_label_for_id(ROUTE);
    let only_unrouted = app.pcb_layer_view(path).only_unrouted();
    let revision = app.board_revision(path);
    let Some(counts) = app
        .interaction_state
        .pcb_ratsnest
        .counts_for(path, revision)
    else {
        return UnroutedList {
            unrouted: 0,
            nets: Vec::new(),
            route_key,
            only_unrouted,
        };
    };
    let name_of = |net: u32| {
        board
            .nets
            .iter()
            .find(|def| def.number == net)
            .map(|def| def.name.clone())
            .unwrap_or_else(|| format!("#{net}"))
    };
    let nets = counts
        .nets_by_unrouted()
        .into_iter()
        .filter_map(|net| {
            let unrouted = counts.per_net.get(&net)?;
            Some(NetRow {
                net,
                name: name_of(net),
                pairs: unrouted.pads.clone(),
                pour_will_connect: unrouted.pour_will_connect,
            })
        })
        .collect();
    UnroutedList {
        unrouted: counts.unrouted,
        nets,
        route_key,
        only_unrouted,
    }
}

fn drc_list(app: &Signex, path: &Path, board: &PcbBoard) -> DrcList {
    let drc = &app.document_state.pcb_drc;
    let running = drc.is_running_for(path);
    let Some(run) = app.drc_run_for(path) else {
        return DrcList {
            last_run: None,
            running,
            rows: Vec::new(),
            more: 0,
            copper: board.copper_order(),
            unchecked: DrcUnchecked::default(),
            stale_stock_lands: Vec::new(),
        };
    };
    let (done, edits) = (run.done, run.edits_since);
    let time = crate::panels::messages_row::clock_time(done.finished_at.into());
    let panel = app.pcb_drc_panel_for(path, board);
    let unchecked = DrcUnchecked {
        items: panel.skipped,
        keepouts: panel.skipped_keepouts,
        edge: panel.edge_unchecked,
        rules: panel.rule_gaps(),
    };
    let mut rows = panel.rows;
    let total = done.report.violations.len();
    rows.truncate(POPOVER_ROWS);
    DrcList {
        last_run: Some((time, edits)),
        running,
        more: total.saturating_sub(rows.len()),
        rows,
        copper: board.copper_order(),
        unchecked,
        stale_stock_lands: panel.stale_stock_lands,
    }
}

fn selection_list(
    app: &Signex,
    window: iced::window::Id,
    path: &Path,
    board: &PcbBoard,
) -> SelectionList {
    let selection = app.status_board_selection(window, path);
    let count = selection.map_or(0, pcb_geom::Selection::len);
    let rows = selection
        .into_iter()
        .flat_map(pcb_geom::Selection::items)
        .take(POPOVER_ROWS)
        .map(|item| SelectedRow {
            item,
            what: selected_what(board, item),
        })
        .collect();
    SelectionList {
        count,
        rows,
        linked: app.document_state.board_project(path, None).is_some(),
    }
}

fn board_popover_card(app: &Signex, window: iced::window::Id) -> Option<Element<'_, Message>> {
    let model = app.board_popover_model(window)?;
    let board = app.status_board(window)?;
    let ui = &app.ui_state;
    let tokens = &app.document_view.panel_ctx.tokens;
    let left = app.status_popover_left(window, model.kind(), model.card_width(), &board);
    let card = crate::status_bar::board_popover_view(&model, tokens, &ui.i18n)
        .map(|event| Message::Ui(UiMsg::StatusBar(StatusBarRequest::BoardPopover(event))))
        .boxed();
    // The strip and its set button are hidden under Dropdown, so the
    // layer list carries the layer sets, in one card (mockup row 6).
    let card: Element<'_, Message> = if matches!(model, BoardPopoverModel::LayerDropdown(_)) {
        crate::status_bar::layer_dropdown_card(card, app.layer_dropdown_sets(window), tokens)
    } else {
        card
    };
    // The card claims the pointer over itself, so a press on its padding
    // does not reach the click-outside layer.
    let card = iced::widget::mouse_area(card).interaction(iced::mouse::Interaction::Idle);
    let status_h = crate::status_bar::status_bar_height(tokens);
    Some(
        iced::widget::container(card)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: status_h + crate::status_bar::POPUP_GAP,
                left,
            })
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Bottom)
            .boxed(),
    )
}

fn layer_set_card_anchor(app: &Signex, window: iced::window::Id) -> (f32, f32) {
    let left = app.status_board(window).map_or(0.0, |board| {
        app.status_popover_left(
            window,
            BoardPopoverKind::Layer,
            crate::status_bar::LAYER_DROPDOWN_WIDTH,
            &board,
        )
    });
    let status_h = crate::status_bar::status_bar_height(&app.document_view.panel_ctx.tokens);
    let (_, height) = app.ui_state.size_of_window(window);
    (left, height - status_h - crate::status_bar::POPUP_GAP)
}

fn status_popover_left(
    app: &Signex,
    window: iced::window::Id,
    kind: BoardPopoverKind,
    width: f32,
    board: &BoardReadout,
) -> f32 {
    let ui = &app.ui_state;
    let grid = app.status_grid(window);
    let angle = app.status_view_angle(window);
    let window_width = if ui.main_window_id == Some(window) {
        ui.window_size.0
    } else {
        ui.undocked_window_sizes
            .get(&window)
            .map_or(ui.window_size.0, |size| size.0)
    };
    let bar = AnchorBar {
        grid_value: crate::status_bar::board_grid_value(
            &ui.i18n,
            grid.visible,
            grid.size_mm,
            grid.unit,
            grid.extra,
        ),
        snap_enabled: ui.snap_enabled,
        zoom: app.status_zoom(window),
        view_angle: angle.as_ref(),
        board,
        window_width,
    };
    crate::status_bar::board_popover_left(kind, width, &bar, &ui.i18n)
}

/// What a selected object is: a part by its designator, value and
/// footprint, anything else by its kind.
fn selected_what(board: &PcbBoard, item: pcb_geom::ItemRef) -> SelectedWhat {
    if let pcb_geom::ItemRef::Footprint(id) = item
        && let Some(part) = board.footprints.iter().find(|fp| fp.uuid == id)
    {
        return SelectedWhat::Part {
            designator: part.reference.clone(),
            value: part.value.clone(),
            footprint: part.footprint_id.clone(),
        };
    }
    SelectedWhat::Kind(pcb_geom::PickKind::of(item))
}
