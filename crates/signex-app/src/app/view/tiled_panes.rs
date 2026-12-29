//! View ▸ Window ▸ Tile in the main window (#2249): every docked document in a
//! pane, side by side or stacked. The focused pane is the active tab's full
//! editor; every other pane draws its document and takes a press as "focus
//! this one", so its first click never lands on the wrong document. Pane
//! sizes are the split `canvas_bounds` reports, so overlays placed on the
//! focused canvas line up. After a tab was dropped on an edge (mockup row
//! 207) the panes are the split's, each drawing one of its tabs, and a
//! second view draws its document in two panes. Each pane has its own tab
//! strip and the splitters between them drag (`pane_chrome`). State:
//! `UiState::document_tiling`, `WorkspaceLayoutsState::panes`,
//! `InteractionState::tile_panes`; see `handlers::document_tiling` and
//! `handlers::document_panes`.

use iced::widget::{Column, Space, canvas, container, mouse_area, opaque, stack};
use iced::{Element, Length, Widget as _};
use std::path::Path;

use crate::app::{Message, Signex, UiMsg, WindowMsg};

/// Width of the focused pane's ring; the other panes get a hairline.
const FOCUS_RING: f32 = 2.0 * crate::styles::HAIRLINE;
const PANE_EDGE: f32 = crate::styles::HAIRLINE;

impl Signex {
    /// The documents of `window_id`: the active one alone, or in the tiled
    /// main window one pane per docked document.
    pub(in crate::app::view) fn view_documents(
        &self,
        window_id: iced::window::Id,
    ) -> Element<'_, Message> {
        view_documents(self, window_id)
    }

    /// `content` with its pane edge: the accent ring on the focused pane, the
    /// border hairline on the others, which also take a press to focus.
    /// `pane` is its place among the panes.
    fn framed_pane<'a>(
        &'a self,
        content: Element<'a, Message>,
        focused: bool,
        pane: usize,
    ) -> Element<'a, Message> {
        framed_pane(self, content, focused, pane)
    }

    /// The document of tab `index` as the unfocused pane `pane` shows it, on
    /// that pane's own canvas. Its own messages are dropped: they would act
    /// on the active document.
    fn view_unfocused_pane(
        &self,
        index: usize,
        pane: Option<crate::document_panes::PaneId>,
        window_id: iced::window::Id,
    ) -> Element<'_, Message> {
        view_unfocused_pane(self, index, pane, window_id)
    }

    /// The sheet at `path` on its pane canvas: the CPU surface, since a
    /// shader surface keeps one pipeline slot per surface kind.
    fn pane_schematic<'a>(
        &'a self,
        slot: &'a crate::canvas::CanvasSlot,
        path: &Path,
        window_id: iced::window::Id,
    ) -> Element<'a, Message> {
        pane_schematic(self, slot, path, window_id)
    }

    /// The board on its pane canvas: background and grid, the board drawn on
    /// the CPU (the GPU board shader is the focused canvas's), its texts, and
    /// the outline of what the focused pane has selected (mockup row 207).
    fn pane_board<'a>(
        &'a self,
        board: &'a crate::pcb_canvas::PcbCanvas,
        path: &Path,
        window_id: iced::window::Id,
    ) -> Element<'a, Message> {
        pane_board(self, board, path, window_id)
    }
}

fn view_documents(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let tiled = if app.ui_state.main_window_id == Some(window_id) {
        app.tiled_pane_view()
    } else {
        None
    };
    let Some(view) = tiled else {
        return app.view_center(window_id);
    };
    let area = app.document_area_in(None);
    let size = (area.width, area.height);
    // Mockup row 207: each pane under its own tab strip, at the size a
    // splitter drag left it; a grid fills rows of two.
    let tiles = app.pane_cells(&view, size);
    let lists = app.pane_tab_lists();
    let cells: Vec<Element<'_, Message>> = view
        .tabs
        .iter()
        .enumerate()
        .map(|(n, &tab)| {
            // A second view repeats its tab: the focus is the pane's.
            let focused = n == view.focused;
            let content = if focused {
                app.view_center(window_id)
            } else {
                let id = view.ids.get(n).copied().flatten();
                app.view_unfocused_pane(tab, id, window_id)
            };
            let alone = [tab];
            let own = lists.get(n).map_or(&alone[..], Vec::as_slice);
            Column::with_children([
                app.pane_strip(n, own, tab, focused),
                app.framed_pane(content, focused, n),
            ])
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
        })
        .collect();
    stack![
        super::pane_chrome::place_cells(cells, &tiles),
        app.pane_splitters(&view, size),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

fn framed_pane<'a>(
    app: &'a Signex,
    content: Element<'a, Message>,
    focused: bool,
    pane: usize,
) -> Element<'a, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let (color, width) = if focused {
        (crate::styles::ti(tokens.accent), FOCUS_RING)
    } else {
        (crate::styles::ti(tokens.border), PANE_EDGE)
    };
    // Drawn over the content and takes no input.
    let edge = container(Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(crate::kit::prefs_faces::framed_with_width(
            None, color, width, 0.0,
        ));
    if focused {
        return stack![content, edge].boxed();
    }
    let press = opaque(
        mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::Window(WindowMsg::TilePanePressed(pane))),
    );
    stack![content, press, edge].boxed()
}

fn view_unfocused_pane(
    app: &Signex,
    index: usize,
    pane: Option<crate::document_panes::PaneId>,
    window_id: iced::window::Id,
) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let panes = &app.interaction_state.tile_panes;
    let tab = app.document_state.tabs.get(index);
    let content = tab.and_then(|tab| {
        app.view_tab_body(tab)
            .or_else(|| app.view_library_tab(tab, window_id, true))
            .or_else(|| {
                let slot = panes.schematic.of(&tab.path, pane)?;
                Some(app.pane_schematic(slot, &tab.path, window_id))
            })
            .or_else(|| {
                let board = panes.board.of(&tab.path, pane)?;
                Some(app.pane_board(board, &tab.path, window_id))
            })
    });
    content
        .unwrap_or_else(|| {
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(crate::styles::panel_region(tokens))
                .boxed()
        })
        .map(|_| Message::Ui(UiMsg::Noop))
        .boxed()
}

fn pane_schematic<'a>(
    app: &'a Signex,
    slot: &'a crate::canvas::CanvasSlot,
    path: &Path,
    window_id: iced::window::Id,
) -> Element<'a, Message> {
    // The main window's prefs are the active sheet's; the per-sheet ones
    // are this pane's.
    let prefs = app.canvas_view_prefs(window_id);
    let shown = app.shown_placement(path);
    let class_styles = &app.ui_state.net_class_styles;
    let prefs = crate::canvas::CanvasViewPrefs {
        schematic_defaults: app.document_state.schematic_defaults_for(path),
        designator_standard: app.document_state.designator_standard_for(path),
        wire_color_overrides: app
            .document_state
            .engines
            .get(path)
            .map_or(prefs.wire_color_overrides, |engine| {
                &engine.document().net_colors
            }),
        wire_class_styles: class_styles.styles_in(shown.as_ref()),
        wire_class_revision: class_styles.revision_in(shown.as_ref()),
        wire_tool_active: false,
        placement: None,
        off_sheet: app.off_sheet_view(Some(path)),
        unions: app.union_view(Some(path)),
        notebook_badges: app.notebook_badge_view(Some(path)),
        // This pane's sheet: a copy holds the same diagram ids (#3522).
        timing: (app.document_state.engines.get_key_value(path))
            .map(|(sheet, _)| app.ui_state.timing.renders.of_sheet(sheet)),
        ..prefs
    };
    let marks = app.canvas_mark_layer(Some(path));
    let overlays = app.canvas_overlay_layer(Some(path));
    let surface = crate::canvas::SchematicSurface::new(
        crate::canvas::SchematicCanvas::new(slot, prefs)
            .with_marks(marks)
            .with_overlays(overlays),
    )
    .boxed();
    // An extension's legend in the pane's bottom-left corner (#4150).
    stack![surface, app.canvas_legend(Some(path))].boxed()
}

fn pane_board<'a>(
    app: &'a Signex,
    board: &'a crate::pcb_canvas::PcbCanvas,
    path: &Path,
    window_id: iced::window::Id,
) -> Element<'a, Message> {
    let base = canvas(board).width(Length::Fill).height(Length::Fill);
    let content = crate::pcb_canvas::BoardContentLayer::new(
        board,
        app.ui_state.device_px_per_logical_px(window_id),
    );
    let texts = crate::pcb_canvas::BoardTextLayer::new(
        board,
        app.ui_state.device_px_per_logical_px(window_id),
    );
    // Extension marks above the board and its texts (#3068).
    let marks = canvas(crate::pcb_canvas::BoardMarksLayer::new(
        board,
        app.document_state.pcb_board(path),
        app.canvas_mark_layer(Some(path)),
    ))
    .width(Length::Fill)
    .height(Length::Fill);
    // Their group washes under the board (#4189).
    let washes = crate::pcb_canvas::BoardMarksLayer::washes(
        board,
        app.document_state.pcb_board(path),
        app.canvas_mark_layer(Some(path)),
    );
    let overlays = canvas(crate::pcb_canvas::BoardOverlaysLayer::new(
        board,
        app.document_state.pcb_board(path),
        app.canvas_overlay_layer(Some(path)),
    ))
    .width(Length::Fill)
    .height(Length::Fill);
    let outline = canvas(board.highlight_layer())
        .width(Length::Fill)
        .height(Length::Fill);
    let legend = app.canvas_legend(Some(path));
    let under =
        crate::pcb_canvas::BoardMarksLayer::under_content(base.boxed(), washes, content.into());
    stack![under, texts, marks, overlays, outline, legend].boxed()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::app::state::ProjectId;
    use crate::app::{Signex, TabInfo, TabKind};

    /// An unfocused pane holding a notebook drew a blank panel (#3739).
    #[test]
    fn an_unfocused_notebook_pane_draws_its_tab() {
        let (mut app, _boot) = Signex::new();
        let main = iced::window::Id::unique();
        for (title, kind) in [
            ("a", TabKind::Schematic),
            ("n", TabKind::Notebook(ProjectId::test_id(1))),
        ] {
            app.document_state.tabs.push(TabInfo {
                title: title.to_string(),
                path: PathBuf::from(format!("{title}.snxsch")),
                project_id: None,
                kind,
            });
        }
        app.document_state.active_tab = 0;
        let texts = crate::layout_probe::lay_out_texts(
            app.view_unfocused_pane(1, None, main),
            iced::Size::new(600.0, 400.0),
        );
        assert!(!texts.is_empty(), "the pane is blank");
    }
}
